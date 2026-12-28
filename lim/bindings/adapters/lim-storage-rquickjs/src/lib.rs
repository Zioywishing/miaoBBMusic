//! Independent QuickJS (`rquickjs 0.15`) adapter for `lim-storage`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary (depends ONLY on `lim-rquickjs`
//! and `lim-storage`). Exposes 100% asynchronous binary & UTF-8 KV operations on `__lim_storage`.

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_rquickjs::rquickjs::{Array, ArrayBuffer, Ctx, Exception, Function, Object, TypedArray, Value};
use lim_storage::{
    StorageBackend, StorageCompletion, StorageError, StorageOpId, StorageOutput, StorageWakeupHook,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadMode {
    Bytes,
    Utf8String,
}

/// Retained asynchronous storage adapter store shared between the Rust host loop and QuickJS.
pub struct StorageAdapterStore {
    backend: Rc<dyn StorageBackend>,
    read_modes: HashMap<StorageOpId, ReadMode>,
}

impl StorageAdapterStore {
    /// Creates a store wrapping `backend` (`PlatformStorageBackend` or `MemoryStorageBackend`).
    #[must_use]
    pub fn new(backend: impl StorageBackend + 'static) -> Self {
        Self {
            backend: Rc::new(backend),
            read_modes: HashMap::new(),
        }
    }

    /// Installs a cross-thread host wakeup hook on the underlying backend.
    pub fn set_wakeup_hook(&self, wakeup: Option<StorageWakeupHook>) {
        self.backend.set_wakeup_hook(wakeup);
    }

    /// Returns `true` if any storage operations are pending or completed-unpolled.
    #[inline]
    #[must_use]
    pub fn has_pending(&self) -> bool {
        self.backend.pending_count() > 0
    }

    /// Drains up to `max` completions from the underlying backend.
    pub(crate) fn poll_completions(&mut self, max: usize) -> Vec<(StorageCompletion, ReadMode)> {
        self.backend
            .poll_completions(max)
            .into_iter()
            .map(|c| {
                let mode = self.read_modes.remove(&c.id).unwrap_or(ReadMode::Bytes);
                (c, mode)
            })
            .collect()
    }
}

fn storage_error_code(err: &StorageError) -> &'static str {
    match err {
        StorageError::InvalidNamespace(_) => "InvalidNamespace",
        StorageError::InvalidKey(_) => "InvalidKey",
        StorageError::QuotaExceeded(_) => "QuotaExceeded",
        StorageError::Io(_) => "Io",
        StorageError::TransactionAborted(_) => "TransactionAborted",
        StorageError::BridgeUnavailable(_) => "BridgeUnavailable",
        StorageError::Unsupported(_) => "Unsupported",
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn require_string(val: &Value<'_>, field: &str) -> Result<String, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for '{field}', got {:?}",
            val.type_of()
        ));
    };
    s.to_string().map_err(|e| format!("JsError: {e}"))
}

fn read_value_bytes<'js>(val: Value<'js>) -> Result<Vec<u8>, String> {
    if let Some(s) = val.as_string() {
        return Ok(s.to_string().map_err(|e| format!("JsError: {e}"))?.into_bytes());
    }
    if let Ok(ta) = TypedArray::<u8>::from_value(val.clone()) {
        // SAFETY: No JS executes while borrowed; immediately copied to owned Vec.
        #[allow(unsafe_code)]
        let slice = unsafe { ta.as_bytes() }
            .ok_or_else(|| "InvalidSpec: Uint8Array value is detached".to_string())?;
        return Ok(slice.to_vec());
    }
    if let Some(ab) = ArrayBuffer::from_value(val) {
        // SAFETY: No JS executes while borrowed; immediately copied to owned Vec.
        #[allow(unsafe_code)]
        let slice = unsafe { ab.as_bytes() }
            .ok_or_else(|| "InvalidSpec: ArrayBuffer value is detached".to_string())?;
        return Ok(slice.to_vec());
    }
    Err("TypeMismatch: expected string, Uint8Array, or ArrayBuffer for 'value'".to_string())
}

fn completion_to_js<'js>(
    ctx: &Ctx<'js>,
    comp: StorageCompletion,
    mode: ReadMode,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("id", comp.id.0 as f64)?;
    match comp.result {
        Ok(StorageOutput::Bytes(opt)) => {
            o.set("ok", true)?;
            o.set("kind", if mode == ReadMode::Utf8String { "string" } else { "bytes" })?;
            o.set("found", opt.is_some())?;
            if let Some(bytes) = opt {
                match mode {
                    ReadMode::Bytes => {
                        o.set("data", TypedArray::<u8>::new(ctx.clone(), bytes)?)?;
                    }
                    ReadMode::Utf8String => match String::from_utf8(bytes) {
                        Ok(s) => o.set("value", s)?,
                        Err(e) => {
                            o.set("ok", false)?;
                            o.set("code", "InvalidUtf8")?;
                            o.set("error", e.to_string())?;
                        }
                    },
                }
            }
        }
        Ok(StorageOutput::Unit) => {
            o.set("ok", true)?;
            o.set("kind", "unit")?;
        }
        Ok(StorageOutput::Bool(b)) => {
            o.set("ok", true)?;
            o.set("kind", "bool")?;
            o.set("removed", b)?;
        }
        Ok(StorageOutput::Keys(keys)) => {
            o.set("ok", true)?;
            o.set("kind", "keys")?;
            let arr = Array::new(ctx.clone())?;
            for (i, k) in keys.iter().enumerate() {
                arr.set(i, k.as_str())?;
            }
            o.set("keys", arr)?;
        }
        Err(err) => {
            o.set("ok", false)?;
            o.set("code", storage_error_code(&err))?;
            o.set("error", err.to_string())?;
        }
    }
    Ok(o)
}

/// Polls up to `max_events` completed storage operations and dispatches them to
/// `__lim_storage._onEvents` (if installed), releasing all Rust borrows BEFORE entering JS.
pub fn dispatch_events_in_ctx<'js>(
    ctx: &Ctx<'js>,
    store: &Rc<RefCell<StorageAdapterStore>>,
    max_events: usize,
) -> lim_rquickjs::rquickjs::Result<usize> {
    let handler: Option<Function<'js>> = ctx
        .globals()
        .get::<_, Object<'js>>("__lim_storage")
        .ok()
        .and_then(|o| o.get("_onEvents").ok());
    let Some(func) = handler else {
        return Ok(0);
    };
    let batch = {
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: StorageAdapterStore"))?;
        guard.poll_completions(max_events)
    };
    if batch.is_empty() {
        return Ok(0);
    }
    let arr = Array::new(ctx.clone())?;
    let count = batch.len();
    for (i, (c, mode)) in batch.into_iter().enumerate() {
        arr.set(i, completion_to_js(ctx, c, mode)?)?;
    }
    let _: Value<'js> = func.call((arr,))?;
    Ok(count)
}

/// Installs the global `__lim_storage` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<StorageAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // getKvBytes(namespace, key) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "getKvBytes",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ns_v: Value<'js>, key_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ns_s = require_string(&ns_v, "namespace").map_err(|m| throw_js(&ctx, m))?;
                    let key_s = require_string(&key_v, "key").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    let id = guard
                        .backend
                        .get_kv(&ns_s, &key_s)
                        .map_err(|e| throw_js(&ctx, format!("StorageError: {e}")))?;
                    guard.read_modes.insert(id, ReadMode::Bytes);
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // getKvString(namespace, key) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "getKvString",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ns_v: Value<'js>, key_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ns_s = require_string(&ns_v, "namespace").map_err(|m| throw_js(&ctx, m))?;
                    let key_s = require_string(&key_v, "key").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    let id = guard
                        .backend
                        .get_kv(&ns_s, &key_s)
                        .map_err(|e| throw_js(&ctx, format!("StorageError: {e}")))?;
                    guard.read_modes.insert(id, ReadMode::Utf8String);
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // setKv(namespace, key, string | Uint8Array | ArrayBuffer) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "setKv",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      ns_v: Value<'js>,
                      key_v: Value<'js>,
                      val_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let ns_s = require_string(&ns_v, "namespace").map_err(|m| throw_js(&ctx, m))?;
                    let key_s = require_string(&key_v, "key").map_err(|m| throw_js(&ctx, m))?;
                    let bytes = read_value_bytes(val_v).map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    let id = guard
                        .backend
                        .set_kv(&ns_s, &key_s, bytes)
                        .map_err(|e| throw_js(&ctx, format!("StorageError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // removeKv(namespace, key) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "removeKv",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ns_v: Value<'js>, key_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ns_s = require_string(&ns_v, "namespace").map_err(|m| throw_js(&ctx, m))?;
                    let key_s = require_string(&key_v, "key").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    let id = guard
                        .backend
                        .remove_kv(&ns_s, &key_s)
                        .map_err(|e| throw_js(&ctx, format!("StorageError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // listKvKeys(namespace) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "listKvKeys",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ns_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ns_s = require_string(&ns_v, "namespace").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    let id = guard
                        .backend
                        .list_kv_keys(&ns_s)
                        .map_err(|e| throw_js(&ctx, format!("StorageError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // clearKv(namespace) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "clearKv",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, ns_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let ns_s = require_string(&ns_v, "namespace").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    let id = guard
                        .backend
                        .clear_kv(&ns_s)
                        .map_err(|e| throw_js(&ctx, format!("StorageError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // pendingCount() -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "pendingCount",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<u32> {
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                    Ok(guard.backend.pending_count() as u32)
                },
            )?,
        )?;
    }

    // pollEvents(maxEvents?) -> StorageEvent[]
    {
        let st = store;
        ns.set(
            "pollEvents",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      max_v: lim_rquickjs::rquickjs::function::Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let limit = match max_v.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            v.as_int().filter(|&n| n > 0).unwrap_or(64) as usize
                        }
                        _ => 64,
                    };
                    let batch = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: StorageAdapterStore"))?;
                        guard.poll_completions(limit)
                    };
                    let arr = Array::new(ctx.clone())?;
                    for (i, (c, mode)) in batch.into_iter().enumerate() {
                        arr.set(i, completion_to_js(&ctx, c, mode)?)?;
                    }
                    Ok(arr)
                },
            )?,
        )?;
    }

    // setEventHandler(fn | null)
    {
        ns.set(
            "setEventHandler",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, handler: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let ns_obj: Object<'js> = ctx.globals().get("__lim_storage")?;
                    if handler.is_undefined() || handler.is_null() {
                        ns_obj.remove("_onEvents")?;
                    } else if handler.is_function() {
                        ns_obj.set("_onEvents", handler)?;
                    } else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected function or null for setEventHandler",
                        ));
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_storage", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_rquickjs::lim_ui_core::UiEngine;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};
    use lim_storage::MemoryStorageBackend;

    use super::*;

    #[test]
    fn storage_rquickjs_async_kv_string_and_binary_roundtrip() {
        let handle = EngineHandle::new(UiEngine::new());
        let rt = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(StorageAdapterStore::new(
            MemoryStorageBackend::new(),
        )));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            rt.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .expect("install");
            let res: String = rt
                .eval(
                    r#"
                    __lim_storage.setKv('app', 'theme', 'obsidian');
                    __lim_storage.setKv('app', 'bin', new Uint8Array([0, 42, 255]));
                    __lim_storage.getKvString('app', 'theme');
                    __lim_storage.getKvBytes('app', 'bin');
                    __lim_storage.getKvBytes('app', 'absent');
                    __lim_storage.listKvKeys('app');
                    const evs = __lim_storage.pollEvents(16);
                    evs[2].value + '|' + Array.from(evs[3].data).join(',') + '|' + evs[4].found + '|' + evs[5].keys.join(',')
                    "#,
                )
                .expect("eval");
            assert_eq!(res, "obsidian|0,42,255|false|bin,theme");
        }
    }
}
