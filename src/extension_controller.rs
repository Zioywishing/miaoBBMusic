//! MBX controller host. QuickJS and private storage stay on one background
//! thread. Each activation owns a fresh bounded runtime. Only small JSON
//! snapshots and declarative commands cross into the Android event loop.
use anyhow::{Context as _, Result, anyhow, ensure};
use lim_rquickjs::rquickjs::{Context, Function, Persistent, Runtime};
use serde_json::{Value, json};
#[path = "app/controller_files.rs"]
mod files;
#[path = "app/controller_network.rs"]
mod network;
mod services;
pub(crate) use files::Dialog;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const MAX_SCRIPT: usize = 256 * 1024;
const MAX_STORE: usize = 32 * 1024;
const MAX_STATE: usize = 8 * 1024;
const MAX_MESSAGE: usize = 4 * 1024;
const MAX_INPUT: usize = 256 * 1024;
const MAX_OUTPUT: usize = 128 * 1024;
const MAX_COMMANDS: usize = 12;
const MAX_PENDING: usize = 8;
const LOAD_TIME: Duration = Duration::from_millis(200);
const EVENT_TIME: Duration = Duration::from_millis(40);
const SAMPLE_PERIOD: Duration = Duration::from_millis(250);

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn rows(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// MBX 3 uses JS numbers. Refuse unrepresentable integer inputs before
/// parsing JS so a private setting or identifier can never be rounded and saved.
pub(crate) fn exact_integers(value: &Value) -> bool {
    match value {
        Value::Array(a) => a.iter().all(exact_integers),
        Value::Object(m) => m.values().all(exact_integers),
        Value::Number(n) => n
            .as_f64()
            .is_some_and(|v| v.abs() <= 9_007_199_254_740_991.0 || v.fract() != 0.0),
        _ => true,
    }
}

fn identifier(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

// No plugin receives an App, a native callback, a URL, or a handle to another
// runtime. The driver closure is saved in Rust before author code is loaded.
const DRIVER: &str = r#"
(() => {
  'use strict';
  // A native Atomics.wait can outlive QuickJS's instruction interrupt.
  // Controllers have no shared memory or blocking primitives.
  for (const name of ['SharedArrayBuffer', 'Atomics']) {
    Object.defineProperty(globalThis, name, {value:undefined, writable:false, configurable:false});
  }
  const parse = JSON.parse, encode = JSON.stringify, freeze = Object.freeze;
  const own = (o,k) => Object.prototype.hasOwnProperty.call(o,k);
  const events = new Map(['player','position','media','queue','parameters','task','message','result','tracks','file','network','device','stats','services','broadcast'].map(k => [k, new Set()]));
  const actions = new Map(), exports = new Map(), calls = new Map();
  let nextTicket = 0;
  function route(event) {
    const d = event.data;
    if (event.type === '$reply') {
      const done = calls.get(d.ticket);
      calls.delete(d.ticket);
      if (done) synchronous(done(d));
    } else if (event.type === '$call') {
      const handler = exports.get(d.name+'@'+d.version)?.handler;
      let reply;
      try {
        if (!handler) throw Error('service removed');
        const value = handler(d.method,d.value,d.caller);
        synchronous(value);
        reply = {ok:true,value:clone(value ?? null)};
      } catch(e) {reply={ok:false,error:String(e).slice(0,256)};}
      if (!enqueue({command:'$return',serial:d.serial,...reply})) throw Error('service reply overflow');
    } else dispatch(event.type,d);
  }
  let current, store, state, changedStore, changedState, commands, subscribed = 0;
  const jobs = new Map(), now = Date.now;
  let job, task, artifact, taskChanged, gesture = false;
  function immutable(v, depth = 0) {
    if (depth > 24) throw Error('JSON depth');
    if (v && typeof v === 'object') {
      for (const child of Object.values(v)) immutable(child, depth + 1);
      freeze(v);
    }
    return v;
  }
  function clone(v) { return immutable(parse(encode(v))); }
  function synchronous(value) {
    if (value && typeof value.then === 'function') throw Error('Synchronous callbacks only');
  }
  function dispatch(name, value) {
    for (const listener of Array.from(events.get(name))) synchronous(listener(value));
  }
  function changed(name, oldValue, next) {
    if (events.get(name).size && encode(oldValue) !== encode(next)) dispatch(name,next);
  }
  function enqueue(command) {
    if (commands.length >= 12) return false;
    commands.push(command);
    return true;
  }
  function player(command, epoch, value) {
    const p = current.player;
    if (epoch !== p.epoch || !Number.isSafeInteger(epoch)) return false;
    if (!p.media && !['play','select','previous','next'].includes(command)) return false;
    return enqueue({command,epoch,value});
  }
  function validKey(key) {
    if (typeof key !== 'string' || key.length === 0 || key.length > 128) throw Error('Invalid key');
  }
  function report(patch) {
    task = immutable({...task, ...patch});
    taskChanged = true;
  }
  function startTask(id,input=null) {
    if (current.task.running || job) return false;
    const run = jobs.get(id);
    if (!run) return current.task.ids.includes(id) && enqueue({command:'run',id});
    const steps = run(clone(input));
    if (!steps || typeof steps.next !== 'function') throw Error('Task must be a generator');
    job = {steps,until:now()+60_000};
    artifact = null;
    task = null;
    report({id,running:true,progress:0,message:'',result:{},cancelled:false,failed:false});
    return true;
  }
  function cancelJob() {
    if (!job) return current.task.running && enqueue({command:'cancel'});
    job = null; artifact = null;
    report({running:false,cancelled:true,message:'任务已取消'});
    return true;
  }
  function advance() {
    const active = job;
    try {
      if (now() > active.until) throw Error('timeout');
      const step = active.steps.next();
      synchronous(step);
      if (active !== job) return;
      const v = step.value || {};
      if (step.done) {
        const file = v.artifact;
        if (file && (typeof file.name !== 'string' || typeof file.text !== 'string' ||
            file.text.length > 32768)) throw Error('artifact too large');
        const bytes = file ? encodeURIComponent(file.text).replace(/%[0-9A-F]{2}/g,'_').length : 0;
        if (bytes > 32768) throw Error('artifact too large');
        const ready = file ? {name:file.name,bytes} : null;
        artifact = file ? clone({name:file.name,text:file.text}) : null;
        report({running:false,progress:1,message:'',result:clone(v.result || {}),artifact:ready});
        job = null;
      } else {
        const progress = Number(v.progress);
        if (!Number.isFinite(progress) || progress < 0 || progress > 1) throw Error('bad progress');
        report({progress,message:String(v.message || '').slice(0,128)});
      }
    } catch {
      job = null; artifact = null;
      report({running:false,failed:true,message:'任务失败或超时'});
    }
  }
  function exportText(name,text) {
    return gesture && typeof name === 'string' && typeof text === 'string' && text.length <= 32768 &&
      enqueue({command:'save',name,text});
  }
  const api = immutable({
    player: {
      snapshot: () => current.player,
      queue: () => current.player.queue,
      action(id,label,callback) {
        if (typeof id !== 'string' || !/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}$/.test(id) ||
            typeof label !== 'string' || !label.trim() || label.length > 64 ||
            typeof callback !== 'function' || actions.has(id)) throw Error('Invalid action');
        actions.set(id,{label:label.trim(),callback});
        return () => { if (actions.get(id)?.callback === callback) actions.delete(id); };
      },
      play: epoch => player('play',epoch),
      pause: epoch => player('pause',epoch),
      seek: (ms,epoch) => current.player.canSeek && Number.isSafeInteger(ms) && ms >= 0 && player('seek',epoch,ms),
      setSpeed: (speed,epoch) => !current.player.live && Number.isFinite(speed) && speed >= 0.25 && speed <= 4 && player('speed',epoch,speed),
      setVolume: (volume,epoch) => Number.isFinite(volume) && volume >= 0 && volume <= 1 && player('volume',epoch,volume),
      setQuality: (id,epoch) => Number.isSafeInteger(id) && !current.player.offline &&
        current.player.qualities.includes(id) && player('quality',epoch,id),
      setAudioQuality: (id,epoch) => Number.isSafeInteger(id) && !current.player.offline && !current.player.live &&
        current.player.audioQualities.includes(id) && player('audioQuality',epoch,id),
      next: epoch => current.player.queue.canNext && player('next',epoch),
      previous: epoch => current.player.queue.canPrevious && player('previous',epoch),
      select(index,epoch,revision) {
        const queue = current.player.queue;
        if (!Number.isSafeInteger(index) || index < 0 || typeof revision !== 'string' ||
            !queue || revision !== queue.revision || !/^(0|[1-9][0-9]*)$/.test(revision) ||
            index >= queue.items.length) return false;
        const row = queue.items[index];
        return !!row && player('select',epoch,{index,revision,videoId:row.videoId,partId:row.partId});
      }
    },
    services: {
      list: () => current.services || freeze([]),
      provide(name,version,handler) {
        validKey(name);
        const key=name+'@'+version;
        if (!Number.isSafeInteger(version) || version<1 || typeof handler!=='function' ||
            name==='mbx.service' || exports.has(key)) throw Error('Invalid or duplicate service');
        exports.set(key,{name,version,handler});
        return () => { if (exports.get(key)?.handler===handler) exports.delete(key); };
      },
      call(provider,name,version,method,value,done,timeoutMs) {
        validKey(provider);validKey(name);validKey(method);
        if (!Number.isSafeInteger(version) || version<1 || typeof done!=='function' ||
            (timeoutMs!==undefined && (!Number.isSafeInteger(timeoutMs)||timeoutMs<=0))) return false;
        const ticket=++nextTicket;
        if (!enqueue({command:'$call',provider,name,version,method,value:clone(value),ticket,timeoutMs})) return false;
        calls.set(ticket,done);
        return true;
      },
      broadcast(topic,value) {
        validKey(topic);
        return enqueue({command:'$emit',topic,value:clone(value)});
      }
    },
    media:{ snapshot: () => current.player.media },
    device:{ snapshot: () => current.device },
    host:{
      api: () => current.device.hostApi,
      supports: name => current.device.features.includes(name),
      stats: () => current.stats
    },
    tracks:{snapshot: () => current.player.tracks},
    overlay:{
      set: (cues,epoch) => Array.isArray(cues) && cues.length <= 128 && player('overlay',epoch,cues),
      clear: epoch => player('overlay',epoch,[])
    },
    file:{
      open: () => gesture && enqueue({command:'open'}),
      save: exportText
    },
    network:{
      get: url => typeof url === 'string' && enqueue({command:'get',url}),
      connect: url => typeof url === 'string' && enqueue({command:'connect',url}),
      send: text => typeof text === 'string' && text.length <= 4096 && enqueue({command:'send',text}),
      close: () => enqueue({command:'close'})
    },
    parameters:{
      snapshot: () => current.parameters,
      setMany(values) {
        if (!values || typeof values !== 'object' || Array.isArray(values)) return false;
        const patch = Object.entries(values);
        return patch.length > 0 &&
          patch.every(([key,v]) => own(current.parameters,key) && Number.isFinite(v) && v >= 0 && v <= 1) &&
          enqueue({command:'setMany',value:Object.fromEntries(patch)});
      },
      reset: () => enqueue({command:'resetParameters'}),
      get: id => own(current.parameters,id) ? current.parameters[id] : undefined,
      set: (id,value) => typeof id === 'string' && own(current.parameters,id) && Number.isFinite(value) &&
        value >= 0 && value <= 1 && enqueue({command:'set',id,value})
    },
    task:{
      snapshot: () => immutable({...current.task,...(current.task.running ? null : task),ids:[...current.task.ids,...jobs.keys()]}),
      define(id,handler) {
        validKey(id);
        if (jobs.has(id) || current.task.ids.includes(id) || typeof handler !== 'function')
          throw Error('Invalid task registration');
        jobs.set(id,handler);
      },
      start: startTask,
      cancel: cancelJob,
      saveArtifact: () => !!artifact && exportText(artifact.name,artifact.text)
    },
    store:{
      get(key) {validKey(key); return store[key];},
      set(key,value) {validKey(key); store[key] = clone(value); changedStore = true;},
      delete(key) {validKey(key); delete store[key]; changedStore = true;}
    },
    publish(value) {
      if (!value || typeof value !== 'object' || Array.isArray(value)) throw Error('Invalid state');
      state = clone(value); changedState = true;
    },
    on(name,handler) {
      const set = events.get(name);
      if (!set || typeof handler !== 'function' || subscribed >= 32) throw Error('Invalid subscription');
      if (!set.has(handler)) {set.add(handler); subscribed++;}
      return () => {if (set.delete(handler)) subscribed--;};
    }
  });
  return function(input) {
    const packet = immutable(parse(input));
    const prior = current;
    current = packet.snapshot;
    commands = []; changedState = changedStore = taskChanged = false;
    if (!prior) {
      store = Object.assign(Object.create(null), packet.store);
      if (typeof globalThis.__mbxActivate !== 'function') throw Error('Missing default export');
      synchronous(globalThis.__mbxActivate(api));
    } else {
      const p = current.player, old = prior.player;
      if (p.epoch !== old.epoch) dispatch('media', p.media);
      else changed('media',old.media,p.media);
      changed('queue',old.queue,p.queue);
      changed('tracks',old.tracks,p.tracks);
      changed('parameters',prior.parameters,current.parameters);
      changed('device',prior.device,current.device);
      changed('stats',prior.stats,current.stats);
      changed('services',prior.services,current.services);
      changed('task',prior.task,current.task);
      changed('position',old.positionMs,p.positionMs);
      changed('player',old,p);
      for (const result of packet.results) dispatch('result',result);
      for (const event of packet.events || []) route(event);
      const active = job;
      gesture = true;
      if (own(packet,'message')) dispatch('message',packet.message);
      if (packet.cancelTask) {
        if (job) cancelJob();
        else if (task) {
          // Completion may already be in the worker's outgoing queue while
          // the UI still offers Cancel. Discard that unpublished artifact.
          artifact = null;
          report({running:false,cancelled:true,failed:false,artifact:null,result:{},message:'任务已取消'});
        }
      }
      if (packet.saveArtifact) api.task.saveArtifact();
      if (packet.action) {
        const action = actions.get(packet.action);
        if (action) synchronous(action.callback());
      }
      gesture = false;
      if (active && job === active && packet.step) advance();
    }
    if (taskChanged) dispatch('task',api.task.snapshot());
    return encode({
      services:Array.from(exports.values(),s=>[s.name,s.version]),
      actions:Array.from(actions,([id,a]) => [id,a.label]),
      subscriptions:Array.from(events).filter(([_,v]) => v.size > 0).map(([k]) => k),
      state:changedState ? state : undefined,
      store:changedStore ? store : undefined,
      task:taskChanged ? task : undefined,
      commands
    });
  };
})()
"#;

struct Session {
    // Drop persistent functions and context before releasing their JS runtime.
    driver: Persistent<Function<'static>>,
    context: Context,
    runtime: Runtime,
    deadline: Rc<Cell<Instant>>,
}

impl Session {
    fn new(script: &str, cancelled: Arc<AtomicBool>) -> Result<Self> {
        ensure!(
            !script.is_empty() && script.len() <= MAX_SCRIPT,
            "控制器文件大小不正确"
        );
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(8 * 1024 * 1024);
        runtime.set_max_stack_size(256 * 1024);
        let deadline = Rc::new(Cell::new(Instant::now() + LOAD_TIME));
        let clock = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            cancelled.load(Ordering::Relaxed) || Instant::now() >= clock.get()
        })));
        let context = Context::full(&runtime)?;
        let driver = context.with(|ctx| -> Result<_> {
            let driver: Function = ctx.eval(DRIVER)?;
            ctx.eval::<(), _>(script).context("执行控制器脚本失败")?;
            Ok(Persistent::save(&ctx, driver))
        })?;
        ensure!(Instant::now() < deadline.get(), "控制器加载超时");
        Ok(Self {
            driver,
            context,
            runtime,
            deadline,
        })
    }

    fn run(&self, input: &Value) -> Result<Output> {
        ensure!(
            input["snapshot"]["device"]["hostApi"] == mbx_runtime::API,
            "控制器宿主 API 版本不匹配"
        );
        ensure!(exact_integers(input), "控制器输入包含超出安全范围的整数");
        let encoded = serde_json::to_string(input)?;
        ensure!(encoded.len() <= MAX_INPUT, "控制器输入过大");
        self.deadline.set(Instant::now() + EVENT_TIME);
        let result = self.context.with(|ctx| -> Result<String> {
            let driver = self.driver.clone().restore(&ctx)?;
            Ok(driver.call((encoded,))?)
        });
        ensure!(Instant::now() < self.deadline.get(), "控制器运行超时");
        ensure!(
            !self.runtime.is_job_pending(),
            "控制器不支持异步脚本，请提交后台任务"
        );
        let response = result.context("控制器回调失败")?;
        ensure!(response.len() <= MAX_OUTPUT, "控制器输出过大");
        Output::read(serde_json::from_str(&response)?)
    }
}

#[derive(Default, Debug)]
struct Output {
    exports: Value,
    actions: Vec<(String, String)>,
    state: Option<Value>,
    store: Option<Vec<u8>>,
    task: Option<Value>,
    commands: Vec<Value>,
    subscriptions: BTreeSet<String>,
}
impl Output {
    fn read(mut raw: Value) -> Result<Self> {
        // Reject rounded identifiers before they can reach a panel, another
        // service, or the controller's private persistent store.
        ensure!(exact_integers(&raw), "控制器输出包含超出安全范围的整数");
        ensure!(
            raw["actions"].is_array() && raw["commands"].is_array(),
            "控制器返回格式错误"
        );
        let mut out = Self::default();
        for action in rows(&raw["actions"]) {
            let id = text(&action[0]);
            let label = text(&action[1]).trim();
            ensure!(
                identifier(id)
                    && id.len() <= 64
                    && !label.is_empty()
                    && label.chars().count() <= 64
                    && !label.chars().any(char::is_control)
                    && !out.actions.iter().any(|(key, _)| key == id),
                "控制器操作名称无效"
            );
            out.actions.push((id.to_owned(), label.to_owned()));
        }
        if let Some(state) = raw.get_mut("state") {
            ensure!(
                state.is_object() && serde_json::to_vec(&state)?.len() <= MAX_STATE,
                "控制器面板状态超过 8 KiB"
            );
            out.state = Some(state.take());
        }
        if let Some(store) = raw.get("store") {
            let bytes = serde_json::to_vec(store)?;
            ensure!(
                store.is_object() && bytes.len() <= MAX_STORE,
                "控制器设置超过 32 KiB"
            );
            out.store = Some(bytes);
        }
        if let Some(task) = raw.get_mut("task") {
            ensure!(
                task.is_object() && serde_json::to_vec(&task)?.len() <= 16 * 1024,
                "控制器任务状态过大"
            );
            out.task = Some(task.take());
        }
        ensure!(
            rows(&raw["commands"]).len() <= MAX_COMMANDS,
            "控制器一次提交的命令过多"
        );
        out.subscriptions = rows(&raw["subscriptions"])
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        out.exports = raw["services"].take();
        out.commands = rows(&raw["commands"]).to_vec();
        Ok(out)
    }
}

fn read_store(path: &Path) -> Result<Value> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(json!({})),
        Err(e) => return Err(e.into()),
    };
    let mut bytes = Vec::new();
    file.take((MAX_STORE + 1) as u64).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_STORE, "设置文件过大");
    let value: Value = serde_json::from_slice(&bytes)?;
    ensure!(value.is_object(), "设置文件损坏");
    Ok(value)
}

fn save_store(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().context("无效的插件目录")?;
    fs::create_dir_all(folder)?;
    let temp = path.with_extension("pending");
    let _ = fs::remove_file(&temp);
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(temp);
    }
    written.context("保存控制器设置失败")
}

#[derive(Clone)]
struct Key {
    id: String,
    revision: String,
    // A same-version disable/re-enable is still a different controller.
    token: u64,
    cancelled: Arc<AtomicBool>,
}

enum Work {
    Io(Box<dyn FnOnce() + Send>),
    Dispatch {
        key: Key,
        script: Option<String>,
        packet: Value,
    },
    Stop(u64),
    Purge(String),
}
struct Reply {
    key: Key,
    output: Result<Output>,
    gesture: bool,
    cancel_task: bool,
}

struct Worker {
    tx: mpsc::Sender<Work>,
    rx: mpsc::Receiver<Reply>,
}
impl Worker {
    fn spawn(root: PathBuf, wake: impl Fn() + Send + 'static) -> Result<Self> {
        let (tx, inbox) = mpsc::channel();
        let (outbox, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("mbx-control".into())
            .spawn(move || {
                let mut sessions = BTreeMap::<u64, Session>::new();
                for job in inbox {
                    let (key, script, mut packet) = match job {
                        Work::Io(f) => {
                            f();
                            wake();
                            continue;
                        }
                        Work::Stop(token) => {
                            sessions.remove(&token);
                            continue;
                        }
                        Work::Purge(id) => {
                            let _ = fs::remove_file(root.join(format!("{id}.json")));
                            let _ = fs::remove_file(root.join(format!("{id}.pending")));
                            continue;
                        }
                        Work::Dispatch {
                            key,
                            script,
                            packet,
                        } => (key, script, packet),
                    };
                    if key.cancelled.load(Ordering::Relaxed) {
                        continue;
                    }
                    let path = root.join(format!("{}.json", key.id));
                    let result = catch_unwind(AssertUnwindSafe(|| -> Result<Output> {
                        if let Some(script) = script {
                            packet["store"] = read_store(&path).context("读取控制器设置失败")?;
                            sessions
                                .insert(key.token, Session::new(&script, key.cancelled.clone())?);
                        }
                        let session = sessions.get(&key.token).context("控制器已停用")?;
                        let mut output = session.run(&packet)?;
                        if let Some(bytes) = output.store.take()
                            && !key.cancelled.load(Ordering::Relaxed)
                        {
                            save_store(&path, &bytes)?;
                        }
                        Ok(output)
                    }))
                    .unwrap_or_else(|_| Err(anyhow!("控制器运行失败")));
                    if result.is_err() {
                        sessions.remove(&key.token);
                    }
                    if key.cancelled.load(Ordering::Relaxed) {
                        continue;
                    }
                    if outbox
                        .send(Reply {
                            key,
                            output: result,
                            cancel_task: packet["cancelTask"] == true,
                            gesture: packet.get("message").is_some()
                                || packet["action"].is_string()
                                || packet["saveArtifact"] == true,
                        })
                        .is_err()
                    {
                        break;
                    }
                    wake();
                }
            })?;
        Ok(Self { tx, rx })
    }
}

// Project only this plugin's declared values and its own task result. Never
// forward the Android manifest, paths, native error strings or another entry.
fn plugin_state(item: &Value) -> Value {
    let mut parameters = serde_json::Map::new();
    for (i, p) in rows(&item["parameters"]).iter().enumerate() {
        let value = item["values"][i]
            .as_f64()
            .or_else(|| p["default"].as_f64())
            .unwrap_or_default();
        parameters.insert(text(&p["id"]).to_owned(), json!(value.clamp(0., 1.)));
    }
    // Only publish bounded, numeric counters from the current revision.
    let mut stats = serde_json::Map::new();
    for key in [
        "frames",
        "changed",
        "errors",
        "processedFrames",
        "changedFrames",
        "windowsReady",
        "submitted",
        "completed",
        "bypassed",
        "late",
        "inserted",
        "presented",
        "lastUs",
        "width",
        "height",
        "targetFps",
        "effectiveFps",
        "coalesced",
        "epoch",
    ] {
        stats.insert(
            key.into(),
            item["stats"][key]
                .as_number()
                .cloned()
                .map(Value::Number)
                .unwrap_or(json!(0)),
        );
    }
    stats.insert("ready".into(), json!(item["stats"]["ready"] == true));
    stats.insert("connected".into(), json!(item["connected"] == true));
    let ids: Vec<_> = rows(&item["tasks"])
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    json!({
        "parameters":parameters, "stats":stats,
        "task":{"ids":ids,"running":item["running"]==true,
            "result":item["task"].as_object().cloned().unwrap_or_default(),
            "failed":!text(&item["error"]).is_empty()}
    })
}

struct Entry {
    compatible: bool,
    exports: Value,
    directory: Value,
    native: Option<services::Native>,
    network: network::Network,
    key: Key,
    script: Option<String>,
    check_activation: bool,
    cancelling: bool,
    plugin: Value,
    device: Value,
    state: Value,
    error: Option<String>,
    actions: Vec<(String, String)>,
    subscriptions: BTreeSet<String>,
    pending: usize,
    updated: bool,
    results: Vec<Value>,
    task: Value,
    events: Vec<Value>,
    overlays: Vec<Value>,
    overlay_epoch: u64,
}
impl Entry {
    fn fail(&mut self, reason: String) {
        self.native = None;
        self.network = Default::default();
        self.key.cancelled.store(true, Ordering::Relaxed);
        self.error = Some(reason);
        self.actions.clear();
        self.state = Value::Null;
        self.script = None;
        self.subscriptions.clear();
        self.results.clear();
        self.task = Value::Null;
        self.events.clear();
        self.overlays.clear();
    }
    fn due(&self, sample: bool) -> bool {
        if self.error.is_some()
            || self.pending != 0
            || self.native.as_ref().is_some_and(|n| !n.ready)
        {
            return false;
        }
        self.script.is_some()
            || self.updated
            || !self.events.is_empty()
            || (sample
                && (!self.results.is_empty()
                    || self.task["running"] == true
                    || ["position", "player", "media", "queue", "tracks"]
                        .iter()
                        .any(|k| self.subscriptions.contains(*k))))
    }
    fn send(&mut self, worker: &Worker, player: &Value, mut packet: Value) -> bool {
        let mut frame = self.plugin.clone();
        frame["services"] = self.directory.clone();
        frame["player"] = player.clone();
        frame["device"] = self.device.clone();
        packet["snapshot"] = frame;
        packet["results"] = Value::Array(std::mem::take(&mut self.results));
        packet["events"] = Value::Array(std::mem::take(&mut self.events));
        self.updated = false;
        self.pending += 1;
        let job = Work::Dispatch {
            key: self.key.clone(),
            script: self.script.take(),
            packet,
        };
        if worker.tx.send(job).is_err() {
            self.fail("控制器线程已停止，请重新启用".into());
            return false;
        }
        true
    }
}

pub(crate) struct Request {
    key: Key,
    pub(crate) data: Value,
    pub(crate) gesture: bool,
}
impl Request {
    pub(crate) fn target(&self) -> Value {
        json!({"id":self.key.id,"revision":self.key.revision})
    }
    pub(crate) fn id(&self) -> &str {
        &self.key.id
    }
    pub(crate) fn current(&self) -> bool {
        !self.key.cancelled.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
pub(crate) struct Controllers {
    bus: services::Bus,
    device: Value,
    activation_results: Vec<(Key, bool)>,
    overlay_window: Option<(u64, u64, u64)>,
    overlay_dirty: bool,
    document: Option<files::Pending>,
    entries: BTreeMap<String, Entry>,
    installed: BTreeSet<String>,
    serial: u64,
    worker: Option<Worker>,
    sample_at: Option<Instant>,
}
impl Drop for Controllers {
    fn drop(&mut self) {
        self.clear_document();
        for entry in self.entries.values() {
            entry.key.cancelled.store(true, Ordering::Relaxed);
        }
    }
}
impl Controllers {
    pub(crate) fn compatible(&self, item: &Value) -> bool {
        self.device["hostApi"] == mbx_runtime::API && item["api"] == mbx_runtime::API
    }

    pub(crate) fn has_instance(&self, id: &str, revision: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.compatible && entry.key.revision == revision)
    }

    /// A manual retry may drop only a failed VM. Healthy instances keep
    /// their tasks and subscriptions, even when the panel is reloaded.
    pub(crate) fn retry_failed(&mut self, id: &str) {
        if self
            .entries
            .get(id)
            .is_some_and(|entry| entry.error.is_some())
            && let Some(entry) = self.entries.remove(id)
        {
            entry.key.cancelled.store(true, Ordering::Relaxed);
            if let Some(w) = &self.worker {
                let _ = w.tx.send(Work::Stop(entry.key.token));
            }
        }
    }

    pub(crate) fn watches_stats(&self) -> bool {
        self.entries
            .values()
            .any(|entry| entry.error.is_none() && entry.subscriptions.contains("stats"))
    }
    /// A host-provided capability list describes available interfaces.
    /// It is not evidence that a specific accelerator accepted a model.
    pub(crate) fn set_device(&mut self, source: &Value) {
        let strings = |key: &str| -> Vec<&str> {
            rows(&source[key])
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty() && s.len() <= 64 && !s.contains(char::is_control))
                .take(32)
                .collect()
        };
        let device = json!({
            "platform":mbx_runtime::target(), "abis":strings("abis"), "sdk":source["sdk"].as_u64().unwrap_or_default(),
            "lowRam":source["lowRam"] == true,
            "memoryClassMiB":source["memoryClassMiB"].as_u64().unwrap_or_default(),
            "availableMiB":source["availableMiB"].as_u64().unwrap_or_default(),
            "pressure":source["pressure"] == true,
            "glesVersion":text(&source["glesVersion"]).chars().take(32).collect::<String>(),
            "hardwareBuffer":source["hardwareBuffer"] == true,
            "pcm16":source["pcm16"] == true, "windowF32":source["windowF32"] == true,
            "videoMatrix":source["videoMatrix"] == true, "providers":strings("providers"),
            "hostApi":source["hostApi"].as_u64(),
            "features":strings("features"), "frameProcessing":source["frameProcessing"] == true
        });
        if device == self.device {
            return;
        }
        for entry in self.entries.values_mut() {
            entry.device = device.clone();
            entry.updated |= entry.subscriptions.contains("device") || entry.pending > 0;
        }
        self.device = device;
    }

    fn emit(&mut self, key: &Key, event: &str, data: Value) {
        if let Some(entry) = self.entries.get_mut(&key.id)
            && entry.key.token == key.token
            && !key.cancelled.load(Ordering::Relaxed)
            && entry.subscriptions.contains(event)
            && entry.events.len() < 8
        {
            entry.events.push(json!({"type":event,"data":data}));
        }
    }
    pub(crate) fn set_overlays(&mut self, request: &Request, epoch: u64) -> Result<()> {
        ensure!(
            request.current() && request.data["epoch"].as_u64() == Some(epoch),
            "播放代号已变更"
        );
        let entry = self
            .entries
            .get_mut(request.id())
            .filter(|e| e.key.token == request.key.token)
            .context("控制器已停用")?;
        let list = request.data["value"].as_array().context("标注格式无效")?;
        ensure!(list.len() <= 128, "标注超过 128 条");
        let mut cues = Vec::with_capacity(list.len());
        for cue in list {
            let kind = text(&cue["kind"]);
            let label = text(&cue["text"]).trim();
            let start = cue["fromMs"].as_u64().context("缺少起始时间")?;
            let end = cue["toMs"].as_u64().context("缺少结束时间")?;
            ensure!(
                matches!(kind, "subtitle" | "lyrics" | "label" | "danmaku")
                    && end > start
                    && !label.is_empty()
                    && label.chars().count() <= 256
                    && !label.contains('\0'),
                "标注内容无效"
            );
            let x = cue["x"].as_f64().unwrap_or(0.5);
            let y = cue["y"].as_f64().unwrap_or(match kind {
                "subtitle" => 0.82,
                "lyrics" => 0.9,
                _ => 0.2,
            });
            ensure!(
                (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y),
                "标注坐标无效"
            );
            let color = cue["color"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0xffff_ffff);
            cues.push(
                json!({"kind":kind,"text":label,"fromMs":start,"toMs":end,"x":x,"y":y,
                "color":color,"pluginId":request.id()}),
            );
        }
        entry.overlays = cues;
        entry.overlay_epoch = epoch;
        self.overlay_window = None;
        Ok(())
    }

    /// Android can stop repainting after the player controls fade out. Only
    /// wake the renderer when a timed cue edge is crossed, including seeks.
    pub(crate) fn overlay_changed(&mut self, epoch: u64, ms: u64) -> bool {
        if let Some((scene, from, to)) = self.overlay_window
            && scene == epoch
            && (from..to).contains(&ms)
        {
            return false;
        }
        let (mut from, mut to) = (0, u64::MAX);
        for entry in self.entries.values().filter(|e| e.overlay_epoch == epoch) {
            for cue in &entry.overlays {
                for key in ["fromMs", "toMs"] {
                    let edge = cue[key].as_u64().unwrap_or_default();
                    if edge <= ms {
                        from = from.max(edge);
                    } else {
                        to = to.min(edge);
                    }
                }
            }
        }
        let prior = self.overlay_window.replace((epoch, from, to));
        std::mem::take(&mut self.overlay_dirty)
            || prior.is_some_and(|(scene, start, end)| scene == epoch && (start, end) != (from, to))
    }
    pub(crate) fn actions(&self, id: &str) -> Vec<(String, String)> {
        self.entries
            .get(id)
            .map(|v| v.actions.clone())
            .unwrap_or_default()
    }
    pub(crate) fn state(&self, id: &str) -> &Value {
        self.entries.get(id).map_or(&Value::Null, |v| &v.state)
    }
    pub(crate) fn error(&self, id: &str) -> Option<&str> {
        self.entries.get(id).and_then(|v| v.error.as_deref())
    }
    pub(crate) fn task(&self, id: &str) -> &Value {
        self.entries.get(id).map_or(&Value::Null, |e| &e.task)
    }
    pub(crate) fn overlays(&self, epoch: u64, ms: u64) -> Vec<Value> {
        self.entries
            .values()
            .filter(|entry| entry.overlay_epoch == epoch)
            .flat_map(|entry| entry.overlays.iter())
            .filter(|v| {
                v["fromMs"].as_u64().is_some_and(|t| ms >= t)
                    && v["toMs"].as_u64().is_some_and(|t| ms < t)
            })
            .take(12)
            .cloned()
            .collect()
    }
    /// A successful, complete inventory is required. Do not call on a partial
    /// scan, loading marker or platform error: absence means uninstalled.
    pub(crate) fn sync(
        &mut self,
        directory: &Path,
        items: &[Value],
        wake: impl Fn() + Send + Sync + 'static,
        mut load: impl FnMut(&Value) -> std::result::Result<String, String>,
    ) -> bool {
        let wake = Arc::new(wake);
        let installed: BTreeSet<_> = items
            .iter()
            .map(|v| text(&v["id"]))
            .filter(|id| identifier(id))
            .map(str::to_owned)
            .collect();
        let enabled: Vec<_> = items
            .iter()
            .filter(|item| {
                item["controller"] == true
                    && item["enabled"] == true
                    && identifier(text(&item["id"]))
                    && !text(&item["revision"]).is_empty()
            })
            .map(|item| (item, self.compatible(item)))
            .collect();
        let removed: Vec<_> = self.installed.difference(&installed).cloned().collect();
        self.installed = installed;
        if self.worker.is_none() && (!enabled.is_empty() || !removed.is_empty()) {
            let wake = wake.clone();
            self.worker = Worker::spawn(directory.join("mbx3/controllers"), move || wake()).ok();
        }
        let mut changed = false;
        self.entries.retain(|id, entry| {
            let keep = enabled.iter().any(|(v, compatible)| {
                v["id"] == *id
                    && v["revision"] == entry.key.revision
                    && entry.compatible == *compatible
            });
            if !keep {
                entry.key.cancelled.store(true, Ordering::Relaxed);
                if let Some(w) = &self.worker {
                    let _ = w.tx.send(Work::Stop(entry.key.token));
                }
                changed = true;
            }
            keep
        });
        if let Some(w) = &self.worker {
            for id in removed {
                let _ = w.tx.send(Work::Purge(id));
            }
        }
        for (item, compatible) in enabled {
            let id = text(&item["id"]);
            let plugin = if compatible {
                plugin_state(item)
            } else {
                Value::Null
            };
            if let Some(current) = self.entries.get_mut(id) {
                if current.plugin != plugin {
                    current.plugin = plugin;
                    current.updated = true;
                }
                continue;
            }
            self.serial = self.serial.wrapping_add(1);
            let key = Key {
                id: id.into(),
                revision: text(&item["revision"]).into(),
                token: self.serial,
                cancelled: Arc::default(),
            };
            let loaded = if !compatible {
                Err(format!(
                    "插件或宿主版本不兼容，需要 MBX {}",
                    mbx_runtime::API
                ))
            } else if self.worker.is_none() {
                Err("无法启动控制器线程".to_owned())
            } else {
                load(&json!({"id":key.id,"revision":key.revision})).and_then(|script| {
                    if script.is_empty() || script.len() > MAX_SCRIPT {
                        Err("控制器脚本大小不正确".into())
                    } else {
                        Ok(script)
                    }
                })
            };
            let (script, mut error) = match loaded {
                Ok(script) => (Some(script), None),
                Err(e) => (None, Some(e)),
            };
            let native = if error.is_none() && item["nativeService"].is_object() {
                match services::Native::start(
                    &item["nativeService"],
                    directory.join("mbx3/services").join(id),
                    key.clone(),
                    wake.clone(),
                ) {
                    Ok(service) => Some(service),
                    Err(e) => {
                        error = Some(format!("原生服务启动失败 · {e}"));
                        None
                    }
                }
            } else {
                None
            };
            // A new version is probationary only when the platform says so.
            // Waiting for a free slot is not an activation failure.
            let check_activation = item["pendingController"] == true;
            if check_activation && error.is_some() {
                self.activation_results.push((key.clone(), false));
            }
            self.entries.insert(
                id.into(),
                Entry {
                    compatible,
                    exports: json!([]),
                    directory: self.bus.catalogue.clone(),
                    native,
                    network: Default::default(),
                    key,
                    script,
                    check_activation: check_activation && error.is_none(),
                    cancelling: false,
                    plugin,
                    device: self.device.clone(),
                    error,
                    state: Value::Null,
                    actions: Vec::new(),
                    subscriptions: BTreeSet::new(),
                    pending: 0,
                    updated: false,
                    results: Vec::new(),
                    task: Value::Null,
                    events: Vec::new(),
                    overlays: Vec::new(),
                    overlay_epoch: 0,
                },
            );
            changed = true;
        }
        if changed {
            self.overlay_window = None;
        }
        changed
    }

    /// Do not materialize a queue or a player snapshot on ordinary animation
    /// frames. Action-only controllers receive one snapshot per user gesture.
    pub(crate) fn due(&self, now: Instant) -> bool {
        let sample = self.sample_at.is_none_or(|t| now >= t);
        self.entries.values().any(|entry| entry.due(sample))
    }

    /// Exact next wake deadline for active controllers, or `None` when no
    /// controller has pending work or periodic subscriptions (zero idle polling).
    pub(crate) fn next_due(&self, now: Instant) -> Option<Instant> {
        self.worker.as_ref()?;
        if self.entries.values().any(|entry| entry.due(false)) {
            return Some(now);
        }
        if self.entries.values().any(|entry| entry.due(true)) {
            return Some(self.sample_at.unwrap_or(now));
        }
        None
    }

    pub(crate) fn update(&mut self, now: Instant, player: &Value) {
        let sample = self.sample_at.is_none_or(|t| now >= t);
        if sample {
            self.sample_at = Some(now + SAMPLE_PERIOD);
        }
        let Some(worker) = &self.worker else {
            return;
        };
        for entry in self.entries.values_mut().filter(|entry| entry.due(sample)) {
            if !entry.send(worker, player, json!({"step":sample}))
                && std::mem::take(&mut entry.check_activation)
            {
                self.activation_results.push((entry.key.clone(), false));
            }
        }
    }

    /// Resolve only a pending upgrade's first activation. Ignore results for
    /// replaced or disabled instances, even on a same-revision re-enable.
    pub(crate) fn activation_result(&mut self) -> Option<Value> {
        while let Some((key, ok)) = self.activation_results.pop() {
            if self
                .entries
                .get(&key.id)
                .is_some_and(|entry| entry.key.token == key.token)
            {
                return Some(json!({"id":key.id,"revision":key.revision,"ok":ok}));
            }
        }
        None
    }

    pub(crate) fn invoke(&mut self, data: &Value, player: &Value) -> Result<()> {
        let entry = self
            .entries
            .get_mut(text(&data["id"]))
            .context("控制器未启用")?;
        ensure!(
            data["revision"] == entry.key.revision && entry.error.is_none(),
            "控制器版本已变，请重新打开"
        );
        // Only actions and panel messages may queue behind an in-flight
        // callback. Position updates are always coalesced.
        ensure!(entry.pending < MAX_PENDING, "控制器繁忙，请稍后重试");
        ensure!(!entry.cancelling, "正在取消任务");
        let packet = if data["cancelTask"] == true && entry.task["running"] == true {
            entry.cancelling = true;
            json!({"cancelTask":true})
        } else if data["saveArtifact"] == true && entry.task["artifact"].is_object() {
            json!({"saveArtifact":true})
        } else if let Some(message) = data.get("message") {
            ensure!(
                serde_json::to_vec(message)?.len() <= MAX_MESSAGE,
                "面板消息过大"
            );
            ensure!(
                entry.subscriptions.contains("message"),
                "控制器未订阅面板消息"
            );
            json!({"message":message})
        } else {
            let action = text(&data["action"]);
            ensure!(
                entry.actions.iter().any(|(id, _)| id == action),
                "未注册的控制器操作"
            );
            json!({"action":action})
        };
        let worker = self.worker.as_ref().context("控制器未启用")?;
        ensure!(entry.send(worker, player, packet), "控制器线程已停止");
        Ok(())
    }

    pub(crate) fn drain(&mut self) -> (bool, Vec<Request>) {
        let mut changed = false;
        let mut commands = Vec::new();
        if let Some(worker) = &self.worker {
            for reply in worker.rx.try_iter().take(32) {
                let Some(entry) = self.entries.get_mut(&reply.key.id) else {
                    continue;
                };
                if entry.key.token != reply.key.token || entry.error.is_some() {
                    continue;
                }
                entry.pending = entry.pending.saturating_sub(1);
                if std::mem::take(&mut entry.check_activation) {
                    self.activation_results
                        .push((reply.key.clone(), reply.output.is_ok()));
                }
                match reply.output {
                    Err(error) => {
                        self.overlay_window = None;
                        self.overlay_dirty |= !entry.overlays.is_empty();
                        entry.fail(error.to_string());
                        changed = true;
                    }
                    Ok(result) => {
                        if reply.cancel_task {
                            entry.cancelling = false;
                        } else if entry.cancelling && result.task.is_some() {
                            // The UI cancelled while this step was in flight.
                            // Never publish a late artifact or its commands.
                            continue;
                        }
                        entry.exports = result.exports;
                        entry.subscriptions = result.subscriptions;
                        if let Some(task) = result.task
                            && task != entry.task
                        {
                            entry.task = task;
                            changed = true;
                        }
                        if entry.actions != result.actions {
                            entry.actions = result.actions;
                            changed = true;
                        }
                        if let Some(state) = result.state
                            && state != entry.state
                        {
                            entry.state = state;
                            changed = true;
                        }
                        for data in result.commands {
                            commands.push(Request {
                                key: reply.key.clone(),
                                data,
                                gesture: reply.gesture,
                            });
                        }
                    }
                }
            }
        }
        changed |= self.poll_services();
        commands.retain(|r| !self.route_service(r));
        (changed, commands)
    }
    pub(crate) fn ack(&mut self, request: &Request, status: &str) {
        if let Some(entry) = self.entries.get_mut(request.id())
            && entry.key.token == request.key.token
            && request.current()
            && entry.subscriptions.contains("result")
            // Up to eight queued gestures can finish before the next sample.
            // Retain one receipt per accepted dispatch, including rejections.
            && entry.results.len() < MAX_PENDING * MAX_COMMANDS
        {
            entry
                .results
                .push(json!({"command":request.data["command"],"status":status}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn player() -> Value {
        json!({"tracks":{"subtitle":"","danmaku":[]},"epoch":9,"positionMs":23250,"canSeek":true,"live":false,
            "media":{"kind":"video","title":"示例","videoId":"BV1","partId":"2"},
            "queue":{"revision":"9007199254740993","items":[{"videoId":"BV1","partId":"2"}],"canNext":true,"canPrevious":true}
        })
    }
    pub(super) fn packet() -> Value {
        json!({"snapshot":{"device":{"hostApi":3},"player":player(),"parameters":{"gain":0.4},"task":{"running":false,"ids":["check"],"result":{}}},
            "store":{},"results":[]})
    }
    pub(super) fn session(script: &str) -> Session {
        Session::new(script, Arc::default()).unwrap()
    }

    #[test]
    fn api3_caps_batch_and_stats_are_scoped() {
        let vm = session(
            r#"globalThis.__mbxActivate = ctx => {
          if (ctx.host.api() !== 3 || !ctx.host.supports('parameters.batch') ||
              ctx.host.supports('secret') || !Object.isFrozen(ctx.host.stats()) ||
              ctx.host.stats().path !== undefined) throw Error('bad capability or stats');
          ctx.on('stats', s => ctx.publish({frames:s.frames}));
          ctx.player.action('set','Apply', () => {
            if (ctx.parameters.setMany({x:0,gain:1}) || ctx.parameters.setMany({gain:NaN}) ||
                ctx.parameters.setMany({}) || !ctx.parameters.setMany({gain:0.25}) ||
                !ctx.parameters.reset()) throw Error('batch validation');
          });
        };"#,
        );
        let mut input = packet();
        let plugin = plugin_state(&json!({"stats":{"frames":8, "path":"hidden"}}));
        input["snapshot"]["stats"] = plugin["stats"].clone();
        input["snapshot"]["device"] = json!({"hostApi":3,"features":["parameters.batch"]});
        vm.run(&input).unwrap();
        input["snapshot"]["stats"]["frames"] = json!(9);
        input["action"] = json!("set");
        let out = vm.run(&input).unwrap();
        assert_eq!(
            out.commands,
            vec![
                json!({"command":"setMany","value":{"gain":0.25}}),
                json!({"command":"resetParameters"})
            ]
        );
        assert_eq!(out.state, Some(json!({"frames":9})));
    }

    #[test]
    fn actions_are_scoped_to_the_snapshot_and_epoch() {
        let vm = session(
            r#"globalThis.__mbxActivate = ctx => {
          const p = ctx.player;
          const first = p.snapshot().epoch;
          if (typeof fetch !== 'undefined' || typeof __lim_core !== 'undefined' ||
              !Object.isFrozen(p.snapshot().queue.items[0])) throw Error('unsafe environment');
          p.action('test','测试', () => {
            const e = p.snapshot().epoch;
            p.play(e); p.pause(e); p.seek(1234,e); p.setVolume(0.4,e); p.setSpeed(1.5,e);
            p.previous(e); p.next(e); p.select(0,e,p.queue().revision);
            ctx.parameters.set('gain',0.75); ctx.task.start('check');
            if (p.seek(100,first) || p.setVolume(2,e) || p.setSpeed(NaN,e) || p.select(5,e,p.queue().revision)
                || ctx.parameters.set('missing',1) || ctx.task.start('unknown')) throw Error('bad input');
          });
        };"#,
        );
        let mut input = packet();
        let first = vm.run(&input).unwrap();
        assert_eq!(first.actions, vec![("test".into(), "测试".into())]);
        assert!(first.commands.is_empty());
        input["action"] = json!("test");
        input["snapshot"]["player"]["epoch"] = json!(10);
        let output = vm.run(&input).unwrap();
        let commands = &output.commands;
        assert_eq!(
            commands
                .iter()
                .map(|v| text(&v["command"]))
                .collect::<Vec<_>>(),
            [
                "play", "pause", "seek", "volume", "speed", "previous", "next", "select", "set",
                "run"
            ]
        );
        assert!(commands[..8].iter().all(|v| v["epoch"] == 10));
        assert_eq!(
            commands[7]["value"],
            json!({"index":0,"revision":"9007199254740993","videoId":"BV1","partId":"2"})
        );
        assert_eq!(commands[8]["id"], "gain");
        assert_eq!(commands[9]["id"], "check");
    }

    #[test]
    fn unsafe_numeric_identifiers_never_cross_the_controller_boundary() {
        let mut data = packet();
        data["snapshot"]["player"]["queue"]["revision"] = json!(u64::MAX);
        let vm = session("globalThis.__mbxActivate = c => c.publish({ok:true})");
        assert!(vm.run(&data).unwrap_err().to_string().contains("安全范围"));
        let vm = session("globalThis.__mbxActivate = c => c.store.set('id', 2 ** 53)");
        assert!(
            vm.run(&packet())
                .unwrap_err()
                .to_string()
                .contains("安全范围")
        );
        let vm =
            session("globalThis.__mbxActivate = c => c.store.set('id', '18446744073709551615')");
        let saved = vm.run(&packet()).unwrap().store.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&saved).unwrap()["id"],
            u64::MAX.to_string()
        );
    }

    #[test]
    fn select_requires_the_displayed_revision_even_when_epoch_and_row_return() {
        let vm = session(
            r#"globalThis.__mbxActivate = ctx => {
              const p = ctx.player, original = p.queue().revision;
              p.action('choose','选曲', () => {
                const {epoch, queue} = p.snapshot();
                if (p.select(0,epoch) || p.select(0,epoch,original) ||
                    p.select(0,epoch,Number(queue.revision)) || p.select(0,epoch+1,queue.revision) ||
                    p.select(-1,epoch,queue.revision) || p.select(0.5,epoch,queue.revision) ||
                    !p.select(0,epoch,queue.revision)) throw Error('revision check');
              });
            }"#,
        );
        let mut input = packet();
        vm.run(&input).unwrap();
        input["snapshot"]["player"]["queue"]["revision"] = json!("9007199254740994");
        input["snapshot"]["player"]["queue"]["items"][0]["partId"] = json!("3");
        vm.run(&input).unwrap();
        input["snapshot"]["player"]["queue"]["revision"] = json!("9007199254740995");
        input["snapshot"]["player"]["queue"]["items"][0]["partId"] = json!("2");
        input["action"] = json!("choose");
        assert_eq!(
            vm.run(&input).unwrap().commands,
            vec![json!({
                "command":"select","epoch":9,
                "value":{"index":0,"revision":"9007199254740995","videoId":"BV1","partId":"2"}
            })]
        );
    }

    #[test]
    fn changes_messages_and_disposition_are_delivered_once() {
        let vm = session(
            r#"globalThis.__mbxActivate = ctx => {
          const seen = {};
          for (const event of ['position','player','media','queue','parameters','message','task','result'])
            ctx.on(event,value => { seen[event] = value; ctx.publish(seen); });
          const stop = ctx.on('position',() => {throw Error('unsubscribed');});
          stop();
          ctx.on('task',task => { if (task.running) ctx.task.cancel(); });
        };"#,
        );
        let mut p = packet();
        vm.run(&p).unwrap();
        assert!(vm.run(&p).unwrap().state.is_none());
        p["snapshot"]["player"]["media"]["title"] = json!("切换");
        p["snapshot"]["player"]["positionMs"] = json!(3000);
        p["snapshot"]["player"]["queue"]["currentIndex"] = json!(0);
        p["snapshot"]["parameters"]["gain"] = json!(0.9);
        p["snapshot"]["task"]["running"] = json!(true);
        p["message"] = json!({"name":"choose","data":[1,2,3]});
        p["results"] = json!([{"command":"seek","status":"stale"}]);
        let output = vm.run(&p).unwrap();
        let state = output.state.unwrap();
        assert_eq!(state["position"], 3000);
        assert_eq!(state["media"]["title"], "切换");
        assert_eq!(state["queue"]["currentIndex"], 0);
        assert_eq!(state["player"]["media"]["title"], "切换");
        assert_eq!(state["parameters"]["gain"], json!(0.9));
        assert_eq!(state["message"], p["message"]);
        assert_eq!(state["result"]["status"], "stale");
        assert_eq!(output.commands, vec![json!({"command":"cancel"})]);
        p.as_object_mut().unwrap().remove("message");
        p["results"] = json!([]);
        assert!(vm.run(&p).unwrap().state.is_none());
    }

    #[test]
    fn script_failure_and_limits_do_not_contaminate_other_runtimes() {
        let isolated = session(
            "globalThis.__mbxActivate = c => c.publish({isolated: !globalThis.Atomics && !globalThis.SharedArrayBuffer})",
        );
        assert_eq!(
            isolated.run(&packet()).unwrap().state,
            Some(json!({"isolated":true}))
        );
        for script in [
            "globalThis.__mbxActivate = () => { while(true){} }",
            "globalThis.__mbxActivate = c => c.publish({x:'a'.repeat(9000)})",
            "globalThis.__mbxActivate = c => c.store.set('key','x'.repeat(34000))",
            "globalThis.__mbxActivate = async c => {c.player.play(9)}",
            "globalThis.__mbxActivate = c => { c.player.action('same','甲',()=>{}); c.player.action('same','乙',()=>{}); }",
            "globalThis.__mbxActivate = c => { c.publish({x:new ArrayBuffer(9000000)}) }",
        ] {
            let vm = session(script);
            assert!(vm.run(&packet()).is_err(), "{script}");
        }
        assert!(Session::new(&"x".repeat(MAX_SCRIPT + 1), Arc::default()).is_err());
        let good = session("globalThis.__mbxActivate = c => { c.publish({ok:true}) };");
        assert_eq!(good.run(&packet()).unwrap().state, Some(json!({"ok":true})));
    }

    pub(super) fn item(id: &str, revision: &str) -> Value {
        json!({"api":3,"id":id,"revision":revision,"enabled":true,"controller":true,"task":{},
            "parameters":[{"id":"gain","default":0.1}],"values":[0.5],"tasks":[{"id":"check"}]})
    }
    pub(super) fn wait(c: &mut Controllers) -> Vec<Request> {
        let until = Instant::now() + Duration::from_secs(3);
        let mut requests = vec![];
        loop {
            requests.extend(c.drain().1);
            if c.entries
                .values()
                .all(|entry| entry.pending == 0 || entry.error.is_some())
            {
                return requests;
            }
            assert!(Instant::now() < until, "controller did not finish");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn package_and_host_must_both_be_api_three_before_loading_any_script() {
        let root = tempfile::tempdir().unwrap();
        let id = "dev.test.api";
        let mut c = Controllers::default();
        let current = item(id, "same");
        for (device, api) in [
            (json!({}), json!(3)),
            (json!({"hostApi":2}), json!(3)),
            (json!({"hostApi":"3"}), json!(3)),
            (json!({"hostApi":3}), json!(2)),
            (json!({"hostApi":3}), Value::Null),
            (json!({"hostApi":3}), json!(4)),
        ] {
            c.set_device(&device);
            let mut unsupported = current.clone();
            unsupported["api"] = api;
            c.sync(
                root.path(),
                &[unsupported],
                || {},
                |_| panic!("incompatible script loaded"),
            );
            assert!(c.error(id).unwrap().contains("MBX 3"));
            assert!(!c.due(Instant::now()));
            assert!(!c.has_instance(id, "same"));
            c.set_device(&json!({"hostApi":3}));
            c.sync(
                root.path(),
                std::slice::from_ref(&current),
                || {},
                |_| Ok("globalThis.__mbxActivate=c=>c.publish({api:c.host.api()})".into()),
            );
            c.update(Instant::now(), &player());
            assert!(wait(&mut c).is_empty());
            assert_eq!(c.state(id)["api"], 3);
            assert!(c.has_instance(id, "same"));
        }
    }

    #[test]
    fn capabilities_are_filtered_and_quality_options_follow_the_current_source() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Controllers::default();
        let id = "dev.miaobili.capabilities";
        let mut device = json!({
            "hostApi":3,"abis":["arm64-v8a"],"sdk":35,"lowRam":false,"memoryClassMiB":512,
            "availableMiB":912,"pressure":false,"glesVersion":"3.2",
            "hardwareBuffer":true,"pcm16":true,"windowF32":true,"videoMatrix":true,
            "providers":["cpu","opencl"], "privateExtra":"redacted"
        });
        c.set_device(&device);
        let script = r#"globalThis.__mbxActivate = c => {
          if (!Object.isFrozen(c.device.snapshot().providers)) throw Error('mutable capabilities');
          c.publish({device:c.device.snapshot()});
          c.on('device',device=>c.publish({device}));
          c.player.action('pick','切换',()=>{
            const p=c.player, s=p.snapshot();
            if (p.setQuality(111,s.epoch) || p.setQuality(80,s.epoch+1)) throw Error('invalid selection');
            p.setQuality(80,s.epoch); p.setAudioQuality(30280,s.epoch);
          });
        }"#;
        c.sync(root.path(), &[item(id, "v1")], || {}, |_| Ok(script.into()));
        let mut p = player();
        p["qualities"] = json!([64, 80]);
        p["audioQualities"] = json!([30280]);
        c.update(Instant::now(), &p);
        wait(&mut c);
        assert!(c.error(id).is_none(), "{:?}", c.error(id));
        let caps = &c.state(id)["device"];
        assert!(caps.get("privateExtra").is_none());
        assert_eq!(caps["abis"], device["abis"]);
        assert_eq!(caps["providers"], device["providers"]);
        assert_eq!(caps["availableMiB"], 912);
        assert_eq!(caps["hardwareBuffer"], true);
        device["availableMiB"] = json!(100);
        device["pressure"] = json!(true);
        c.set_device(&device);
        assert!(c.due(Instant::now()));
        c.update(Instant::now(), &p);
        wait(&mut c);
        assert_eq!(c.state(id)["device"]["pressure"], true);
        let pick = json!({"id":id,"revision":"v1","action":"pick"});
        c.invoke(&pick, &p).unwrap();
        let commands = wait(&mut c);
        assert_eq!(commands.len(), 2);
        assert_eq!(
            commands[0].data,
            json!({"command":"quality","epoch":9,"value":80})
        );
        assert_eq!(
            commands[1].data,
            json!({"command":"audioQuality","epoch":9,"value":30280})
        );
        p["live"] = json!(true);
        c.invoke(&pick, &p).unwrap();
        assert_eq!(wait(&mut c).len(), 1);
        p["offline"] = json!(true);
        c.invoke(&pick, &p).unwrap();
        assert!(wait(&mut c).is_empty());
    }

    #[test]
    fn worker_store_is_private_and_same_revision_reenable_expires_commands() {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"globalThis.__mbxActivate = ctx => {
          const saved = ctx.store.get('count') || 0;
          ctx.publish({saved, gain:ctx.parameters.get('gain')});
          ctx.player.action('fire','播放',() => {
            ctx.store.set('count',saved+1);
            ctx.player.play(ctx.player.snapshot().epoch);
          });
        };"#;
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        let legacy = dir.path().join("mbx-controllers/dev.demo.a.json");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let original = r#"{"count":42}"#;
        fs::write(&legacy, original).unwrap();
        let store = dir.path().join("mbx3/controllers/dev.demo.a.json");
        let a = item("dev.demo.a", "r1");
        let b = item("dev.demo.b", "r1");
        let sync = |c: &mut Controllers, items: &[Value]| {
            c.sync(dir.path(), items, || {}, |_| Ok(script.to_owned()));
            if c.due(Instant::now()) {
                c.update(Instant::now(), &player());
            }
            wait(c);
        };
        sync(&mut c, &[a.clone(), b.clone()]);
        assert_eq!(c.actions("dev.demo.a").len(), 1);
        assert_eq!(c.state("dev.demo.a")["gain"], json!(0.5));
        assert_eq!(c.state("dev.demo.a")["saved"], 0);
        assert!(!c.due(Instant::now() + Duration::from_secs(3600)));
        let action = json!({"id":"dev.demo.a","revision":"r1","action":"fire"});
        c.invoke(&action, &player()).unwrap();
        let req = wait(&mut c).pop().unwrap();
        assert!(req.current());
        assert!(store.is_file());
        let mut disabled = a.clone();
        disabled["enabled"] = json!(false);
        sync(&mut c, &[disabled, b.clone()]);
        assert!(!req.current());
        assert!(c.invoke(&action, &player()).is_err());
        sync(&mut c, &[a.clone(), b.clone()]);
        assert_eq!(c.state("dev.demo.a")["saved"], 1);
        assert_eq!(c.state("dev.demo.b")["saved"], 0);
        sync(&mut c, &[item("dev.demo.a", "r2"), b.clone()]);
        assert!(c.invoke(&action, &player()).is_err());
        assert_eq!(c.state("dev.demo.a")["saved"], 1);
        // Re-enabling the removed ID on the same worker observes the purge.
        sync(&mut c, std::slice::from_ref(&b));
        sync(&mut c, &[a, b]);
        assert_eq!(c.state("dev.demo.a")["saved"], 0);
        assert!(!store.exists());
        assert_eq!(fs::read_to_string(&legacy).unwrap(), original);
    }

    #[test]
    fn upgrade_checks_only_the_first_activation_of_the_current_revision() {
        let root = tempfile::tempdir().unwrap();
        let id = "dev.test.update";
        let pending = |revision: &str| {
            let mut p = item(id, revision);
            p["pendingController"] = json!(true);
            p
        };
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        let run = |c: &mut Controllers, p: Value, source: &str| {
            c.sync(root.path(), &[p], || {}, |_| Ok(source.into()));
            c.update(Instant::now(), &player());
            wait(c);
        };
        let script = r#"globalThis.__mbxActivate = c => {
            c.player.action('throw','模拟后续失败',()=>{throw Error('later');});
        }"#;
        run(&mut c, item(id, "normal"), script);
        assert!(c.activation_result().is_none());
        run(&mut c, pending("upgraded"), script);
        assert_eq!(
            c.activation_result(),
            Some(json!({"id":id,"revision":"upgraded","ok":true}))
        );
        run(&mut c, pending("upgraded"), script);
        assert!(c.activation_result().is_none());
        c.invoke(
            &json!({"id":id,"revision":"upgraded","action":"throw"}),
            &player(),
        )
        .unwrap();
        wait(&mut c);
        assert!(c.error(id).is_some());
        assert!(c.activation_result().is_none());
        run(
            &mut c,
            pending("invalid"),
            "globalThis.__mbxActivate=()=>{ throw Error('failed upgrade') }",
        );
        assert_eq!(
            c.activation_result(),
            Some(json!({"id":id,"revision":"invalid","ok":false}))
        );
        assert!(c.activation_result().is_none());
        run(&mut c, pending("empty"), "");
        assert_eq!(
            c.activation_result(),
            Some(json!({"id":id,"revision":"empty","ok":false}))
        );
        run(&mut c, pending("replaced"), script);
        run(&mut c, item(id, "restored"), script);
        assert!(c.activation_result().is_none());
    }

    #[test]
    fn scanning_in_a_different_order_does_not_evict_or_overbook_active_controllers() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        let sync = |c: &mut Controllers, items: &[Value]| {
            c.sync(
                root.path(),
                items,
                || {},
                |_| Ok("globalThis.__mbxActivate = c => c.publish({ok:true});".into()),
            );
            c.update(Instant::now(), &player());
            wait(c);
            assert_eq!(
                c.entries.values().filter(|v| v.error.is_none()).count(),
                items.len()
            );
        };
        let mut enabled: Vec<_> = (0..12).map(|i| item(&format!("test.{i}"), "1")).collect();
        sync(&mut c, &enabled);
        let first = c.entries["test.0"].key.token;
        enabled.insert(0, item("test.waiting", "1"));
        sync(&mut c, &enabled);
        assert!(c.error("test.waiting").is_none());
        assert_eq!(c.entries["test.0"].key.token, first);
        enabled.pop();
        sync(&mut c, &enabled);
        assert_eq!(c.state("test.waiting")["ok"], true);
        assert_eq!(c.entries["test.0"].key.token, first);
    }
    #[test]
    fn stale_or_malformed_actions_never_invoke_author_code() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        let list = [item("../escape", "r1"), item("safe", "r1")];
        c.sync(
            dir.path(),
            &list,
            || {},
            |target| {
                assert_eq!(target["id"], "safe");
                Ok(
                    "globalThis.__mbxActivate = c => { c.on('message',m=>c.publish({value:m})); };"
                        .into(),
                )
            },
        );
        c.update(Instant::now(), &player());
        wait(&mut c);
        for v in [
            json!({"id":"safe","revision":"other","message":"bad"}),
            json!({"id":"safe","revision":"r1","action":"unknown"}),
            json!({"id":"safe","revision":"r1","message":"x".repeat(4500)}),
        ] {
            assert!(c.invoke(&v, &player()).is_err());
        }
        assert!(c.error("safe").is_none());
        c.invoke(
            &json!({"id":"safe","revision":"r1","message":{"name":"ok","data":false}}),
            &player(),
        )
        .unwrap();
        wait(&mut c);
        assert_eq!(
            c.state("safe"),
            &json!({"value":{"name":"ok","data":false}})
        );
    }

    #[test]
    #[ignore = "set MBX_REWIND_JS to the main.js extracted from the packaged example"]
    fn bundled_rewind_uses_the_action_time_not_the_activation_time() {
        let js = fs::read_to_string(std::env::var("MBX_REWIND_JS").unwrap()).unwrap();
        let vm = session(&js);
        let mut data = packet();
        let activated = vm.run(&data).unwrap();
        assert_eq!(
            activated.actions,
            vec![("rewind".into(), "回退 10 秒".into())]
        );
        data["action"] = json!("rewind");
        for (position, expected) in [(23_250, 13_250), (7_800, 0)] {
            data["snapshot"]["player"]["positionMs"] = json!(position);
            assert_eq!(
                vm.run(&data).unwrap().commands,
                vec![json!({"command":"seek","epoch":9,"value":expected})]
            );
        }
        data["snapshot"]["player"]["canSeek"] = json!(false);
        assert!(vm.run(&data).unwrap().commands.is_empty());
    }
}

#[cfg(test)]
mod demo_tests {
    use super::*;

    fn gesture(id: &str, action: &str) -> Value {
        json!({"id":id,"revision":"r1","action":action})
    }

    #[test]
    fn cancelling_the_in_flight_final_step_discards_its_result_and_commands() {
        let dir = tempfile::tempdir().unwrap();
        let id = "dev.test.cancel";
        let script = r#"globalThis.__mbxActivate = c => {
            c.task.define('finish',function*() {
                c.player.pause(c.player.snapshot().epoch);
                return {result:{done:true},artifact:{name:'late.txt',text:'late'}};
            });
            c.player.action('start','运行',()=>c.task.start('finish'));
        }"#;
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        c.sync(
            dir.path(),
            &[tests::item(id, "r1")],
            || {},
            |_| Ok(script.into()),
        );
        let now = Instant::now();
        let p = tests::player();
        c.update(now, &p);
        tests::wait(&mut c);
        c.invoke(&gesture(id, "start"), &p).unwrap();
        tests::wait(&mut c);
        assert_eq!(c.task(id)["running"], true);
        c.update(now + SAMPLE_PERIOD, &p);
        // Do not drain before signalling cancellation: the completion may
        // exist on the worker, but has not reached the user.
        c.invoke(&json!({"id":id,"revision":"r1","cancelTask":true}), &p)
            .unwrap();
        assert!(tests::wait(&mut c).is_empty());
        assert_eq!(c.task(id)["running"], false);
        assert_eq!(c.task(id)["cancelled"], true);
        assert!(c.task(id)["artifact"].is_null());
        assert_eq!(c.task(id)["result"], json!({}));
        assert!(
            c.invoke(&json!({"id":id,"revision":"r1","saveArtifact":true}), &p)
                .is_err()
        );
    }

    #[test]
    fn local_job_yields_cancels_and_never_delivers_a_late_artifact() {
        let vm = tests::session(
            r#"globalThis.__mbxActivate = ctx => {
            ctx.task.define('test',function*() {
                yield {progress:0.5};
                return {result:{ok:true},artifact:{name:'test.txt',text:'已完成'}};
            });
            ctx.player.action('start','开始',()=>ctx.task.start('test'));
        }"#,
        );
        let mut p = tests::packet();
        vm.run(&p).unwrap();
        p["action"] = json!("start");
        assert_eq!(vm.run(&p).unwrap().task.unwrap()["running"], true);
        p["action"] = Value::Null;
        p["step"] = json!(true);
        assert_eq!(vm.run(&p).unwrap().task.unwrap()["progress"], json!(0.5));
        p["cancelTask"] = json!(true);
        let cancelled = vm.run(&p).unwrap().task.unwrap();
        assert_eq!(cancelled["cancelled"], true);
        assert_eq!(cancelled["running"], false);
        assert!(cancelled["artifact"].is_null());
        p["cancelTask"] = json!(false);
        assert!(vm.run(&p).unwrap().task.is_none());
        p["action"] = json!("start");
        vm.run(&p).unwrap();
        p["action"] = Value::Null;
        vm.run(&p).unwrap();
        let ready = vm.run(&p).unwrap().task.unwrap();
        assert_eq!(ready["progress"], 1);
        assert_eq!(ready["artifact"]["bytes"], 9);
        p["saveArtifact"] = json!(true);
        let cmd = vm.run(&p).unwrap().commands.pop().unwrap();
        assert_eq!(
            cmd,
            json!({"command":"save","name":"test.txt","text":"已完成"})
        );
    }

    #[test]
    #[ignore = "set MBX_CUENOTES_JS to the main.js extracted from the packaged demo"]
    fn bundled_cue_notes_round_trip_through_worker_and_document_picker() {
        let script = fs::read_to_string(std::env::var("MBX_CUENOTES_JS").unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let id = "dev.miaobili.cuenotes";
        let mut item = tests::item(id, "r1");
        item["parameters"][0]["id"] = json!("height");
        item["values"][0] = json!(0.8);
        let mut c = Controllers::default();
        c.set_device(&json!({"hostApi":3}));
        c.sync(dir.path(), &[item], || {}, |_| Ok(script.clone()));
        let player = tests::player();
        let mut now = Instant::now();
        c.update(now, &player);
        tests::wait(&mut c);
        assert!(c.error(id).is_none(), "{:?}", c.error(id));
        c.invoke(&gesture(id, "mark"), &player).unwrap();
        let req = tests::wait(&mut c).pop().unwrap();
        c.set_overlays(&req, 9).unwrap();
        assert!(!c.overlay_changed(9, 23000));
        assert!(c.overlay_changed(9, 23250));
        assert!(!c.overlay_changed(9, 24100));
        assert!(c.overlay_changed(9, 29250));
        assert!(c.overlay_changed(9, 24500));
        assert_eq!(c.overlays(9, 23250)[0]["text"], "练习标注 1");
        assert!(c.overlays(9, 29250).is_empty());
        assert!(c.overlays(10, 24000).is_empty());
        assert!(c.set_overlays(&req, 10).is_err());
        c.invoke(&gesture(id, "generate"), &player).unwrap();
        tests::wait(&mut c);
        now += SAMPLE_PERIOD;
        c.update(now, &player);
        tests::wait(&mut c);
        assert_eq!(c.task(id)["running"], true);
        assert!(c.task(id)["progress"].as_f64().unwrap() > 0.);
        c.invoke(&json!({"id":id,"revision":"r1","cancelTask":true}), &player)
            .unwrap();
        tests::wait(&mut c);
        assert_eq!(c.task(id)["cancelled"], true);
        assert_eq!(c.task(id)["running"], false);
        assert!(c.task(id)["artifact"].is_null());
        assert!(
            c.invoke(
                &json!({"id":id,"revision":"r1","saveArtifact":true}),
                &player
            )
            .is_err()
        );
        c.invoke(&gesture(id, "generate"), &player).unwrap();
        tests::wait(&mut c);
        for _ in 0..13 {
            now += SAMPLE_PERIOD;
            assert!(c.due(now));
            c.update(now, &player);
            tests::wait(&mut c);
        }
        assert_eq!(c.task(id)["result"]["count"], 12);
        c.invoke(
            &json!({"id":id,"revision":"r1","saveArtifact":true}),
            &player,
        )
        .unwrap();
        let save = tests::wait(&mut c).pop().unwrap();
        assert!(c.begin_document(&save, dir.path()).unwrap().is_none());
        let until = Instant::now() + Duration::from_secs(2);
        let dialog = loop {
            if let Some(value) = c.poll_document() {
                break value;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        };
        let Dialog::Save(ticket, path, name) = dialog else {
            panic!()
        };
        assert_eq!(name, "练习标注.vtt");
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.starts_with("WEBVTT\n\n00:00:23.250 --> 00:00:27.250"));
        assert!(contents.contains("练习段落 12"));
        c.document_result(ticket, Ok(Some(path.clone())));
        c.invoke(&gesture(id, "import"), &player).unwrap();
        let read = tests::wait(&mut c).pop().unwrap();
        let Some(Dialog::Open(ticket)) = c.begin_document(&read, dir.path()).unwrap() else {
            panic!()
        };
        let source = dir.path().join("selected.txt");
        fs::write(&source, "文件导入的临时字幕").unwrap();
        c.document_result(ticket, Ok(Some(source.clone())));
        let until = Instant::now() + Duration::from_secs(2);
        while c.document.is_some() {
            c.poll_document();
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
        c.update(now, &player);
        let req = tests::wait(&mut c).pop().unwrap();
        c.set_overlays(&req, 9).unwrap();
        assert_eq!(c.overlays(9, 24000)[0]["text"], "文件导入的临时字幕");
        assert!(!source.exists() && !path.exists());
    }
}
