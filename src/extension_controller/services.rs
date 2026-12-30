//! Versioned plugin services. Delivery always goes through a later controller
//! dispatch. Replacing either endpoint invalidates replies, even for the same ID.
use super::*;

#[derive(Default)]
pub(super) struct Bus {
    next: u64,
    pending: BTreeMap<u64, Pending>,
    pub(super) catalogue: Value,
}
struct Pending {
    caller: Key,
    provider: Key,
    ticket: u64,
    until: Option<Instant>,
}

struct Call {
    serial: u64,
    method: String,
    input: Value,
}
pub(super) struct Native {
    tx: mpsc::Sender<Call>,
    rx: mpsc::Receiver<(u64, Result<Value>)>,
    pub(super) ready: bool,
}
impl Native {
    pub(super) fn start(
        metadata: &Value,
        cache: PathBuf,
        key: Key,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self> {
        let files = rows(&metadata["libraries"])
            .iter()
            .map(|p| PathBuf::from(text(p)))
            .collect::<Vec<_>>();
        let assets = PathBuf::from(text(&metadata["assets"]));
        let (tx, calls) = mpsc::channel::<Call>();
        let (out, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name(format!("service-{}", key.id))
            .spawn(move || {
                // SAFETY: The package is explicitly enabled by the user. Paths
                // originate from the local installer, never a script or a caller.
                let mut service =
                    match unsafe { mbx_runtime::Service::open(&files, &assets, &cache) } {
                        Ok(service) => service,
                        Err(err) => {
                            let _ = out.send((0, Err(err)));
                            wake();
                            return;
                        }
                    };
                let _ = out.send((0, Ok(Value::Null)));
                wake();
                for call in calls {
                    if key.cancelled.load(Ordering::Relaxed) {
                        break;
                    }
                    let result = serde_json::to_vec(&call.input)
                        .map_err(Into::into)
                        .and_then(|data| service.call(&call.method, &data))
                        .and_then(|data| Ok(serde_json::from_slice(&data)?));
                    if out.send((call.serial, result)).is_err() {
                        break;
                    }
                    wake();
                }
            })?;
        Ok(Self {
            tx,
            rx,
            ready: false,
        })
    }
}

impl Controllers {
    fn live(&self, key: &Key) -> bool {
        self.entries
            .get(&key.id)
            .is_some_and(|e| e.key.token == key.token && e.error.is_none())
            && !key.cancelled.load(Ordering::Relaxed)
    }
    fn deliver(&mut self, key: &Key, event: &str, data: Value) {
        if self.live(key) {
            let e = self.entries.get_mut(&key.id).unwrap();
            e.events.push(json!({"type":event,"data":data}));
        }
    }
    fn reply(&mut self, key: &Key, ticket: u64, result: Result<Value>) {
        let data = match result {
            Ok(value) if !exact_integers(&value) => {
                json!({"ticket":ticket,"ok":false,"error":"unsafe integer in service result"})
            }
            Ok(value) if value.to_string().len() <= MAX_MESSAGE * 4 => {
                json!({"ticket":ticket,"ok":true,"value":value})
            }
            Ok(_) => json!({"ticket":ticket,"ok":false,"error":"result too large"}),
            Err(error) => {
                json!({"ticket":ticket,"ok":false,"error":error.to_string().chars().take(512).collect::<String>()})
            }
        };
        self.deliver(key, "$reply", data)
    }
    fn finish_call(&mut self, source: &Key, serial: u64, result: Result<Value>) {
        if self
            .bus
            .pending
            .get(&serial)
            .is_some_and(|p| p.provider.token == source.token)
            && let Some(p) = self.bus.pending.remove(&serial)
        {
            self.reply(&p.caller, p.ticket, result)
        }
    }
    pub(super) fn poll_services(&mut self) -> bool {
        let mut responses = Vec::new();
        let mut changed = false;
        for entry in self.entries.values_mut() {
            if let Some(native) = &mut entry.native {
                for (serial, result) in native.rx.try_iter() {
                    if serial != 0 {
                        responses.push((entry.key.clone(), serial, result));
                    } else if let Err(e) = result {
                        if std::mem::take(&mut entry.check_activation) {
                            self.activation_results.push((entry.key.clone(), false));
                        }
                        entry.fail(format!("原生服务启动失败 · {e}"));
                        changed = true;
                        break;
                    } else {
                        native.ready = true;
                        changed = true;
                    }
                }
            }
        }
        for (key, serial, result) in responses {
            self.finish_call(&key, serial, result);
        }
        let now = Instant::now();
        let obsolete: Vec<_> = self
            .bus
            .pending
            .iter()
            .filter_map(|(&serial, p)| {
                let code = if !self.live(&p.caller) || !self.live(&p.provider) {
                    "service disconnected"
                } else if p.until.is_some_and(|t| t <= now) {
                    "request expired"
                } else {
                    return None;
                };
                Some((serial, code))
            })
            .collect();
        for (serial, code) in obsolete {
            let p = self.bus.pending.remove(&serial).unwrap();
            self.reply(&p.caller, p.ticket, Err(anyhow!(code)));
        }
        let mut names = vec![];
        for entry in self.entries.values().filter(|e| e.error.is_none()) {
            for name in rows(&entry.exports) {
                names.push(json!({"provider":entry.key.id,"name":name[0],"version":name[1]}));
            }
            if entry.native.as_ref().is_some_and(|n| n.ready) {
                names.push(json!({"provider":entry.key.id,"name":"mbx.service","version":mbx_runtime::NATIVE_ABI}));
            }
        }
        let catalogue = Value::Array(names);
        if self.bus.catalogue.is_null() && rows(&catalogue).is_empty() {
            self.bus.catalogue = catalogue;
        } else if self.bus.catalogue != catalogue {
            self.bus.catalogue = catalogue.clone();
            for entry in self.entries.values_mut() {
                entry.directory = catalogue.clone();
                entry.updated = true;
            }
            changed = true;
        }
        changed
    }

    pub(super) fn route_service(&mut self, r: &Request) -> bool {
        let d = &r.data;
        match text(&d["command"]) {
            "$emit" if self.live(&r.key) => {
                for entry in self
                    .entries
                    .values_mut()
                    .filter(|e| e.subscriptions.contains("broadcast") && e.error.is_none())
                {
                    if entry.events.len() < 32 {
                        entry.events.push(json!({"type":"broadcast","data":{"sender":r.id(),"topic":d["topic"],"value":d["value"]}}));
                    }
                }
            }
            "$return" => {
                let result = if d["ok"] == true {
                    Ok(d["value"].clone())
                } else {
                    Err(anyhow!("{}", text(&d["error"])))
                };
                self.finish_call(&r.key, text(&d["serial"]).parse().unwrap_or(0), result);
            }
            "$call" => {
                let ticket = d["ticket"].as_u64().unwrap_or(0);
                if let Err(e) = self.start_call(r, ticket) {
                    self.reply(&r.key, ticket, Err(e));
                }
            }
            _ => return false,
        }
        true
    }
    fn start_call(&mut self, r: &Request, ticket: u64) -> Result<()> {
        let d = &r.data;
        ensure!(self.live(&r.key), "caller stopped");
        let e = self
            .entries
            .get(text(&d["provider"]))
            .context("provider disabled")?;
        ensure!(self.live(&e.key), "provider stopped");
        ensure!(
            self.bus
                .pending
                .values()
                .filter(|p| p.caller.token == r.key.token)
                .count()
                < 32,
            "too many pending calls"
        );
        let provider = e.key.clone();
        self.bus.next = self
            .bus
            .next
            .checked_add(1)
            .context("service serial exhausted")?;
        let serial = self.bus.next;
        if d["name"] == "mbx.service" && d["version"] == mbx_runtime::NATIVE_ABI {
            let native = e.native.as_ref().context("native service unavailable")?;
            native
                .tx
                .send(Call {
                    serial,
                    method: text(&d["method"]).into(),
                    input: d["value"].clone(),
                })
                .map_err(|_| anyhow!("native service stopped"))?;
        } else {
            ensure!(
                rows(&e.exports)
                    .iter()
                    .any(|x| x[0] == d["name"] && x[1] == d["version"]),
                "service version unavailable"
            );
            ensure!(e.events.len() < 8, "provider busy");
            self.deliver(
                &provider,
                "$call",
                json!({"serial":serial.to_string(),"caller":r.id(),"name":d["name"],
                "version":d["version"],"method":d["method"],"value":d["value"]}),
            );
        }
        let until = d["timeoutMs"]
            .as_u64()
            .and_then(|ms| Instant::now().checked_add(Duration::from_millis(ms)));
        self.bus.pending.insert(
            serial,
            Pending {
                caller: r.key.clone(),
                provider,
                ticket,
                until,
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{item, player, wait};
    use super::*;

    #[test]
    fn dispatch_versioned_calls_broadcasts_and_revoke_pending_calls() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        let client = item("client", "1");
        let server = item("server", "1");
        let load = |target: &Value| {
            Ok(if target["id"]=="server" {
            r#"globalThis.__mbxActivate=c=>{
                c.services.provide('twice',3,(m,x,caller)=>{
                    if (caller!=='client') throw Error('wrong caller');
                    c.services.broadcast('called',x);
                    return x*2;
                });
            }"#
        }else{
            r#"globalThis.__mbxActivate=c=>{
                let calls=0, sender='';
                c.on('broadcast',e=>{ sender=e.sender; });
                c.player.action('go','go',()=>{
                    c.services.call('server','twice',3,'run',21,r=>c.publish({calls:++calls,sender,reply:r}));
                });
                c.player.action('wrong','wrong',()=>{
                    c.services.call('server','twice',4,'run',1,r=>c.publish({reply:r}));
                });
            }"#
        }.into())
        };
        c.sync(dir.path(), &[client.clone(), server], || {}, load);
        let step = |c: &mut Controllers| {
            c.update(Instant::now(), &player());
            assert!(wait(c).is_empty());
        };
        step(&mut c);
        step(&mut c);
        let call = |c: &mut Controllers, id: &str| {
            c.invoke(
                &json!({"id":"client","revision":"1","action":id}),
                &player(),
            )
            .unwrap();
            assert!(wait(c).is_empty());
        };
        c.bus.next = 9_007_199_254_740_992;
        call(&mut c, "go");
        step(&mut c);
        step(&mut c);
        assert_eq!(c.state("client")["reply"]["value"], 42);
        assert_eq!(c.state("client")["sender"], "server");
        call(&mut c, "wrong");
        step(&mut c);
        assert_eq!(c.state("client")["reply"]["ok"], false);
        call(&mut c, "go");
        c.sync(dir.path(), &[client], || {}, load);
        c.drain();
        step(&mut c);
        assert_eq!(c.state("client")["reply"]["error"], "service disconnected");
        assert!(c.bus.pending.is_empty());
    }
}
