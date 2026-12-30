//! Native functions stage requests. They do not enter a host service from JS.
//! Only this module translates those functions to the native host protocol.
use crate::{model::Host, wakeup::WakeupHub};
use anyhow::{Result, anyhow};
use lim_rquickjs::{
    EnginePhase, LimJsRuntime,
    rquickjs::{self, CatchResultExt, Function, Object},
};
use miaobb_native_host::{host::HostError, source::SourceError};
use serde::Serialize;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use tokio::{runtime::Handle, sync::mpsc, task::AbortHandle};

const LIMIT: usize = 32;
const BATCH: usize = 8;
enum Call {
    Suggest(String),
    Unread,
    ReadSystem { cursor: String, user: String },
    Cancel,
}

#[derive(Default, Clone)]
pub(crate) struct Port(Rc<RefCell<Vec<(u32, Call)>>>);
impl Port {
    fn submit(&self, id: u32, call: Call) -> bool {
        let mut staged = self.0.borrow_mut();
        if staged.len() >= LIMIT || id == 0 {
            return false;
        }
        staged.push((id, call));
        true
    }
}

pub(crate) fn install(vm: &LimJsRuntime) -> Result<Port> {
    let port = Port::default();
    let _phase = vm.engine().enter_phase(EnginePhase::Script)?;
    vm.with_ctx(|ctx| {
        let bind = || -> rquickjs::Result<()> {
            let table = Object::new(ctx.clone())?;
            let p = port.clone();
            table.set(
                "suggest",
                Function::new(ctx.clone(), move |id: u32, term: String| {
                    p.submit(id, Call::Suggest(term))
                })?,
            )?;
            let p = port.clone();
            table.set(
                "unread",
                Function::new(ctx.clone(), move |id: u32| p.submit(id, Call::Unread))?,
            )?;
            let p = port.clone();
            table.set(
                "readSystem",
                Function::new(ctx.clone(), move |id: u32, cursor: String, user: String| {
                    p.submit(id, Call::ReadSystem { cursor, user })
                })?,
            )?;
            let p = port.clone();
            table.set(
                "cancel",
                Function::new(ctx.clone(), move |id: u32| p.submit(id, Call::Cancel))?,
            )?;
            ctx.globals().set("__miaobili", table)
        };
        bind()
            .catch(&ctx)
            .map_err(|e| anyhow!("install application bindings: {e}"))
    })?;
    Ok(port)
}

#[derive(Serialize, Debug)]
pub(crate) struct Failure {
    code: &'static str,
    category: &'static str,
    retryable: bool,
    message: &'static str,
}
impl Failure {
    fn from_error(e: HostError) -> Self {
        let (code, category, retryable, message) = match e {
            HostError::Source(SourceError::NotAuthenticated) => {
                ("session", "account", false, "请先登录")
            }
            HostError::Source(SourceError::Cancelled) => {
                ("cancelled", "cancelled", false, "已取消")
            }
            HostError::Source(SourceError::Download(ref e)) if e.is_timeout() => {
                ("timeout", "network", true, "请求超时")
            }
            HostError::Source(_) => ("source", "network", false, "请求失败"),
            HostError::TaskRunning => ("busy", "busy", true, "请稍后重试"),
            _ => ("request", "invalid", false, "请求无效"),
        };
        Self {
            code,
            category,
            retryable,
            message,
        }
    }
}

#[derive(Serialize, Debug)]
pub(crate) struct Completion {
    pub id: u32,
    #[serde(flatten)]
    pub result: Result<Value, Failure>,
}

pub(crate) struct Tasks {
    pending: HashMap<u32, (AbortHandle, bool)>,
    sender: mpsc::Sender<Completion>,
    receiver: mpsc::Receiver<Completion>,
}
impl Default for Tasks {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel(LIMIT);
        Self {
            sender,
            receiver,
            pending: HashMap::new(),
        }
    }
}
impl Tasks {
    pub fn flush(&mut self, port: &Port, host: &Host, handle: &Handle, wake: &WakeupHub) {
        for (id, cmd) in port.0.take() {
            let write = matches!(cmd, Call::ReadSystem { .. });
            if let Call::Cancel = cmd {
                if self.pending.get(&id).is_some_and(|(_, write)| !*write)
                    && let Some((task, _)) = self.pending.remove(&id)
                {
                    task.abort();
                }
                continue;
            }
            if self.pending.contains_key(&id) {
                continue;
            }
            let (method, payload) = match cmd {
                Call::Suggest(term) => ("search.suggest", json!({"term":term})),
                Call::Unread => ("messages.unread", json!({})),
                Call::ReadSystem { cursor, user } => (
                    "messages.readSystem",
                    json!({"cursor":cursor,"userId":user}),
                ),
                Call::Cancel => unreachable!(),
            };
            let (host, tx, wake) = (host.clone(), self.sender.clone(), wake.clone());
            let task = handle.spawn(async move {
                let result = host
                    .dispatch(method, payload)
                    .await
                    .map_err(Failure::from_error);
                if tx.send(Completion { id, result }).await.is_ok() {
                    wake.wake();
                }
            });
            self.pending.insert(id, (task.abort_handle(), write));
        }
    }
    pub fn drain(&mut self) -> Vec<Completion> {
        let mut batch = Vec::new();
        for _ in 0..BATCH {
            let Ok(result) = self.receiver.try_recv() else {
                break;
            };
            if self.pending.remove(&result.id).is_some() {
                batch.push(result)
            }
        }
        batch
    }
    pub fn ready(&self) -> bool {
        !self.receiver.is_empty()
    }
    pub fn close(&mut self) {
        self.receiver.close();
        for (_, (task, write)) in self.pending.drain() {
            if !write {
                task.abort()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::Script;

    #[test]
    fn vm_keeps_the_capability_table_private_and_cancels_superseded_reads() {
        let script = Script::new().unwrap();
        let vm = script.program();
        let exposed: bool =
            vm.0.eval("Object.hasOwnProperty.call(globalThis,'__miaobili')")
                .unwrap();
        assert!(!exposed);
        let send = |input: Value| {
            vm.dispatch_batch::<()>(&input).unwrap();
            vm.take_effects::<Value>(&()).unwrap()
        };
        let input = json!({"type":"edit","page":1,"text":"a","direct":false,"composing":false});
        assert_eq!(send(input.clone())["delayMs"], 200);
        let due = json!({"type":"due","focused":true,"page":1,"text":"a"});
        send(due.clone());
        send(input);
        send(due);
        assert!(matches!(
            script.port.0.borrow().as_slice(),
            [
                (1, Call::Suggest(_)),
                (1, Call::Cancel),
                (2, Call::Suggest(_))
            ]
        ));
        let stale = Completion {
            id: 1,
            result: Ok(json!({"term":"a","items":["stale"]})),
        };
        let fresh = Completion {
            id: 2,
            result: Ok(json!({"term":"a","items":["fresh"]})),
        };
        let effects = send(json!({"type":"complete","results":[stale,fresh]}));
        assert_eq!(
            effects["suggestions"],
            json!({"page":1,"term":"a","items":["fresh"]})
        );
        assert_eq!(vm.take_effects::<Value>(&()).unwrap(), json!({}));
        send(json!({"type":"close"}));
        let previous = script.port.0.borrow().len();
        send(json!({"type":"poll"}));
        assert_eq!(script.port.0.borrow().len(), previous);
    }

    #[test]
    fn owner_limits_admission_and_delivery_even_for_cancelled_items() {
        let port = Port::default();
        assert!(!port.submit(0, Call::Unread));
        for id in 1..=LIMIT {
            assert!(port.submit(id as u32, Call::Unread));
        }
        assert!(!port.submit(100, Call::Unread));
        let mut tasks = Tasks::default();
        for id in 1..=LIMIT {
            tasks
                .sender
                .try_send(Completion {
                    id: id as u32,
                    result: Ok(Value::Null),
                })
                .unwrap();
        }
        assert!(tasks.ready());
        assert!(tasks.drain().is_empty());
        assert_eq!(tasks.receiver.len(), LIMIT - BATCH);
        tasks.close();
        assert!(tasks.sender.is_closed());
    }

    #[test]
    fn error_projection_does_not_leak_untrusted_detail() {
        let result = Completion {
            id: 3,
            result: Err(Failure::from_error(HostError::Source(
                SourceError::NotAuthenticated,
            ))),
        };
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            json!({
                "id":3,"Err":{"code":"session","category":"account","retryable":false,"message":"请先登录"}
            })
        );
    }
}
