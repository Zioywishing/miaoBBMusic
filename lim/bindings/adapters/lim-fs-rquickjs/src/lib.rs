//! Independent QuickJS (`rquickjs 0.15`) adapter for `lim-fs`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary (depends ONLY on `lim-rquickjs`
//! and `lim-fs`). Exposes capability-handle asynchronous filesystem operations on `__lim_fs`.

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_fs::{
    AppDirKind, DEFAULT_MAX_READ_BYTES, FilePickerOptions, FsBackend, FsCapabilities,
    FsCompletion, FsEntryKind, FsError, FsHandle, FsHandleInfo, FsOpId, FsOutput, FsWakeupHook,
    SavePickerOptions,
};
use lim_rquickjs::rquickjs::function::Opt;
use lim_rquickjs::rquickjs::{Array, ArrayBuffer, Ctx, Exception, Function, Object, TypedArray, Value};

const MAX_SAFE_INT_F64: f64 = 9_007_199_254_740_991.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadMode {
    Bytes,
    Utf8Text,
}

/// Retained asynchronous filesystem adapter store shared between the Rust host loop and QuickJS.
pub struct FsAdapterStore {
    backend: Rc<dyn FsBackend>,
    read_modes: HashMap<FsOpId, ReadMode>,
}

impl FsAdapterStore {
    /// Creates a store wrapping `backend` (`PlatformFsBackend`, `LocalFsBackend`, or `MemoryFsBackend`).
    #[must_use]
    pub fn new(backend: impl FsBackend + 'static) -> Self {
        Self {
            backend: Rc::new(backend),
            read_modes: HashMap::new(),
        }
    }

    /// Returns a cloned handle to the underlying backend (enables native zero-VM streaming handoff).
    #[must_use]
    pub fn backend(&self) -> Rc<dyn FsBackend> {
        Rc::clone(&self.backend)
    }

    /// Installs a cross-thread host wakeup hook on the underlying backend.
    pub fn set_wakeup_hook(&self, wakeup: Option<FsWakeupHook>) {
        self.backend.set_wakeup_hook(wakeup);
    }

    /// Returns `true` if any filesystem operations are pending or completed-unpolled.
    #[inline]
    #[must_use]
    pub fn has_pending(&self) -> bool {
        self.backend.pending_count() > 0
    }

    /// Drains up to `max` completions from the underlying backend.
    pub(crate) fn poll_completions(&mut self, max: usize) -> Vec<(FsCompletion, ReadMode)> {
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

fn require_safe_u64(val: &Value<'_>, field: &str) -> Result<u64, String> {
    let n = val
        .as_number()
        .ok_or_else(|| format!("TypeMismatch: expected number for '{field}'"))?;
    if !n.is_finite() || !(0.0..=MAX_SAFE_INT_F64).contains(&n) || n.fract() != 0.0 {
        return Err(format!(
            "RangeError: '{field}' must be a non-negative safe integer"
        ));
    }
    Ok(n as u64)
}

fn require_handle(val: &Value<'_>, field: &str) -> Result<FsHandle, String> {
    let n = require_safe_u64(val, field)?;
    if n == 0 {
        return Err(format!("InvalidHandle: '{field}' must be non-zero"));
    }
    Ok(FsHandle(n))
}

fn read_bytes_input<'js>(val: Value<'js>) -> Result<Vec<u8>, String> {
    if let Some(s) = val.as_string() {
        return Ok(s.to_string().map_err(|e| format!("JsError: {e}"))?.into_bytes());
    }
    if let Ok(ta) = TypedArray::<u8>::from_value(val.clone()) {
        // SAFETY: No JS executes while borrowed; bytes are immediately copied into owned Vec.
        #[allow(unsafe_code)]
        let slice = unsafe { ta.as_bytes() }
            .ok_or_else(|| "InvalidSpec: Uint8Array is detached".to_string())?;
        return Ok(slice.to_vec());
    }
    if let Some(ab) = ArrayBuffer::from_value(val) {
        // SAFETY: No JS executes while borrowed; bytes are immediately copied into owned Vec.
        #[allow(unsafe_code)]
        let slice = unsafe { ab.as_bytes() }
            .ok_or_else(|| "InvalidSpec: ArrayBuffer is detached".to_string())?;
        return Ok(slice.to_vec());
    }
    Err("TypeMismatch: expected string, Uint8Array, or ArrayBuffer for 'data'".to_string())
}

fn fs_error_code(err: &FsError) -> &'static str {
    match err {
        FsError::InvalidHandle(_) => "InvalidHandle",
        FsError::InvalidPath(_) => "InvalidPath",
        FsError::InvalidRange(_) => "InvalidRange",
        FsError::NotFound(_) => "NotFound",
        FsError::AlreadyExists(_) => "AlreadyExists",
        FsError::PermissionDenied(_) => "PermissionDenied",
        FsError::PermissionRevoked(_) => "PermissionRevoked",
        FsError::TooLarge { .. } => "TooLarge",
        FsError::Io(_) => "Io",
        FsError::Unsupported(_) => "Unsupported",
        FsError::BridgeUnavailable(_) => "BridgeUnavailable",
        FsError::UserActivationRequired(_) => "UserActivationRequired",
    }
}

fn entry_kind_str(kind: FsEntryKind) -> &'static str {
    match kind {
        FsEntryKind::File => "file",
        FsEntryKind::Directory => "directory",
        FsEntryKind::Other => "other",
    }
}

fn handle_info_to_js<'js>(
    ctx: &Ctx<'js>,
    info: &FsHandleInfo,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("handle", info.handle.0 as f64)?;
    o.set("name", info.name.as_str())?;
    o.set("kind", entry_kind_str(info.kind))?;
    if let Some(p) = &info.display_path {
        o.set("displayPath", p.as_str())?;
    }
    Ok(o)
}

fn caps_to_js<'js>(
    ctx: &Ctx<'js>,
    caps: FsCapabilities,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("openPath", caps.open_path)?;
    o.set("append", caps.append)?;
    o.set("atomicReplace", caps.atomic_replace)?;
    o.set("seekableRead", caps.seekable_read)?;
    o.set("recursiveDelete", caps.recursive_delete)?;
    o.set("rename", caps.rename)?;
    o.set("filePicker", caps.file_picker)?;
    o.set("savePicker", caps.save_picker)?;
    o.set(
        "pickerRequiresUserActivation",
        caps.picker_requires_user_activation,
    )?;
    Ok(o)
}

fn completion_to_js<'js>(
    ctx: &Ctx<'js>,
    comp: FsCompletion,
    mode: ReadMode,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("id", comp.id.0 as f64)?;
    match comp.result {
        Ok(FsOutput::Handle(info)) => {
            o.set("ok", true)?;
            o.set("kind", "handle")?;
            o.set("handle", info.handle.0 as f64)?;
            o.set("info", handle_info_to_js(ctx, &info)?)?;
        }
        Ok(FsOutput::Metadata(meta)) => {
            o.set("ok", true)?;
            o.set("kind", "metadata")?;
            let m = Object::new(ctx.clone())?;
            m.set("kind", entry_kind_str(meta.kind))?;
            if let Some(sz) = meta.size {
                m.set("size", sz as f64)?;
            }
            m.set("readonly", meta.readonly)?;
            if let Some(ts) = meta.modified_ms {
                m.set("modifiedMs", ts as f64)?;
            }
            m.set("name", meta.name.as_str())?;
            if let Some(p) = &meta.display_path {
                m.set("displayPath", p.as_str())?;
            }
            o.set("metadata", m)?;
        }
        Ok(FsOutput::Bool(b)) => {
            o.set("ok", true)?;
            o.set("kind", "bool")?;
            o.set("value", b)?;
        }
        Ok(FsOutput::Bytes(bytes)) => {
            o.set("ok", true)?;
            match mode {
                ReadMode::Bytes => {
                    o.set("kind", "bytes")?;
                    o.set("data", TypedArray::<u8>::new_copy(ctx.clone(), &bytes)?)?;
                }
                ReadMode::Utf8Text => {
                    o.set("kind", "text")?;
                    match std::str::from_utf8(&bytes) {
                        Ok(s) => o.set("text", s)?,
                        Err(e) => {
                            o.set("ok", false)?;
                            o.set("code", "InvalidUtf8")?;
                            o.set("error", e.to_string())?;
                        }
                    }
                }
            }
        }
        Ok(FsOutput::ReadRange {
            data,
            eof,
            total_size,
        }) => {
            o.set("ok", true)?;
            o.set("kind", "range")?;
            o.set("data", TypedArray::<u8>::new_copy(ctx.clone(), &data)?)?;
            o.set("eof", eof)?;
            if let Some(sz) = total_size {
                o.set("totalSize", sz as f64)?;
            }
        }
        Ok(FsOutput::Unit) => {
            o.set("ok", true)?;
            o.set("kind", "unit")?;
        }
        Ok(FsOutput::DirPage {
            entries,
            next_cursor,
        }) => {
            o.set("ok", true)?;
            o.set("kind", "dirPage")?;
            let arr = Array::new(ctx.clone())?;
            for (i, e) in entries.iter().enumerate() {
                let eo = Object::new(ctx.clone())?;
                eo.set("name", e.name.as_str())?;
                eo.set("kind", entry_kind_str(e.kind))?;
                if let Some(sz) = e.size {
                    eo.set("size", sz as f64)?;
                }
                arr.set(i, eo)?;
            }
            o.set("entries", arr)?;
            if let Some(c) = next_cursor {
                o.set("nextCursor", c)?;
            }
        }
        Ok(FsOutput::Picked { cancelled, handles }) => {
            o.set("ok", true)?;
            o.set("kind", "picked")?;
            o.set("cancelled", cancelled)?;
            let arr = Array::new(ctx.clone())?;
            for (i, h) in handles.iter().enumerate() {
                arr.set(i, handle_info_to_js(ctx, h)?)?;
            }
            o.set("handles", arr)?;
        }
        Ok(FsOutput::Saved { cancelled, handle }) => {
            o.set("ok", true)?;
            o.set("kind", "saved")?;
            o.set("cancelled", cancelled)?;
            if let Some(h) = handle {
                o.set("handle", h.handle.0 as f64)?;
                o.set("info", handle_info_to_js(ctx, &h)?)?;
            }
        }
        Err(err) => {
            o.set("ok", false)?;
            o.set("code", fs_error_code(&err))?;
            o.set("error", err.to_string())?;
        }
    }
    Ok(o)
}

fn parse_picker_opts(val: Option<Value<'_>>) -> Result<FilePickerOptions, String> {
    let mut opts = FilePickerOptions::default();
    let Some(v) = val else {
        return Ok(opts);
    };
    if v.is_undefined() || v.is_null() {
        return Ok(opts);
    }
    let Some(obj) = v.as_object() else {
        return Err("TypeMismatch: picker options must be an object".to_string());
    };
    if let Ok(t) = obj.get::<_, Value<'_>>("title")
        && !t.is_undefined()
        && !t.is_null()
    {
        opts.title = Some(require_string(&t, "title")?);
    }
    if let Ok(m) = obj.get::<_, Value<'_>>("multiple")
        && let Some(b) = m.as_bool()
    {
        opts.multiple = b;
    }
    if let Ok(d) = obj.get::<_, Value<'_>>("directories")
        && let Some(b) = d.as_bool()
    {
        opts.directories = b;
    }
    if let Ok(exts) = obj.get::<_, Value<'_>>("extensions")
        && let Some(arr) = exts.as_array()
    {
        for i in 0..arr.len() {
            if let Ok(item) = arr.get::<Value<'_>>(i) {
                opts.extensions.push(require_string(&item, "extensions[]")?);
            }
        }
    }
    Ok(opts)
}

fn parse_save_opts(val: Option<Value<'_>>) -> Result<SavePickerOptions, String> {
    let mut opts = SavePickerOptions::default();
    let Some(v) = val else {
        return Ok(opts);
    };
    if v.is_undefined() || v.is_null() {
        return Ok(opts);
    }
    let Some(obj) = v.as_object() else {
        return Err("TypeMismatch: save picker options must be an object".to_string());
    };
    if let Ok(t) = obj.get::<_, Value<'_>>("title")
        && !t.is_undefined()
        && !t.is_null()
    {
        opts.title = Some(require_string(&t, "title")?);
    }
    if let Ok(n) = obj.get::<_, Value<'_>>("suggestedName")
        && !n.is_undefined()
        && !n.is_null()
    {
        opts.suggested_name = Some(require_string(&n, "suggestedName")?);
    }
    if let Ok(exts) = obj.get::<_, Value<'_>>("extensions")
        && let Some(arr) = exts.as_array()
    {
        for i in 0..arr.len() {
            if let Ok(item) = arr.get::<Value<'_>>(i) {
                opts.extensions.push(require_string(&item, "extensions[]")?);
            }
        }
    }
    Ok(opts)
}

/// Polls up to `max_events` completed filesystem operations and dispatches them to
/// `__lim_fs._onEvents` (if installed), releasing all Rust borrows BEFORE entering JS.
pub fn dispatch_events_in_ctx<'js>(
    ctx: &Ctx<'js>,
    store: &Rc<RefCell<FsAdapterStore>>,
    max_events: usize,
) -> lim_rquickjs::rquickjs::Result<usize> {
    let handler: Option<Function<'js>> = ctx
        .globals()
        .get::<_, Object<'js>>("__lim_fs")
        .ok()
        .and_then(|o| o.get("_onEvents").ok());
    let Some(func) = handler else {
        return Ok(0);
    };
    let batch = {
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: FsAdapterStore"))?;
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

/// Installs the global `__lim_fs` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<FsAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // capabilities() -> FsCapabilities
    {
        let st = Rc::clone(&store);
        ns.set(
            "capabilities",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let caps = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .capabilities();
                    caps_to_js(&ctx, caps)
                },
            )?,
        )?;
    }

    // openAppDir("data" | "cache" | "temp") -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "openAppDir",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, kind_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let s = require_string(&kind_v, "kind").map_err(|m| throw_js(&ctx, m))?;
                    let kind = match s.as_str() {
                        "data" => AppDirKind::Data,
                        "cache" => AppDirKind::Cache,
                        "temp" => AppDirKind::Temp,
                        _ => {
                            return Err(throw_js(
                                &ctx,
                                format!("InvalidSpec: unknown app dir kind '{s}'"),
                            ));
                        }
                    };
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .open_app_dir(kind)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // openPath(path) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "openPath",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, path_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let p = require_string(&path_v, "path").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .open_path(&p)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // openChild(dirHandle, name) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "openChild",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      dir_v: Value<'js>,
                      name_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let dir = require_handle(&dir_v, "dir").map_err(|m| throw_js(&ctx, m))?;
                    let name = require_string(&name_v, "name").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .open_child(dir, &name)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // releaseHandle(handle)
    {
        let st = Rc::clone(&store);
        ns.set(
            "releaseHandle",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, h_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    st.try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .release_handle(h)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(())
                },
            )?,
        )?;
    }

    // metadata(handle) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "metadata",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, h_v: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .metadata(h)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // exists(dirHandle, name) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "exists",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      dir_v: Value<'js>,
                      name_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let dir = require_handle(&dir_v, "dir").map_err(|m| throw_js(&ctx, m))?;
                    let name = require_string(&name_v, "name").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .exists(dir, &name)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // readBytes(handle, maxBytes?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "readBytes",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      h_v: Value<'js>,
                      max_v: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    let max_bytes = match max_v.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            require_safe_u64(&v, "maxBytes").map_err(|m| throw_js(&ctx, m))?
                        }
                        _ => DEFAULT_MAX_READ_BYTES,
                    };
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?;
                    let id = guard
                        .backend
                        .read_bytes(h, max_bytes)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    guard.read_modes.insert(id, ReadMode::Bytes);
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // readText(handle, maxBytes?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "readText",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      h_v: Value<'js>,
                      max_v: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    let max_bytes = match max_v.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            require_safe_u64(&v, "maxBytes").map_err(|m| throw_js(&ctx, m))?
                        }
                        _ => DEFAULT_MAX_READ_BYTES,
                    };
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?;
                    let id = guard
                        .backend
                        .read_bytes(h, max_bytes)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    guard.read_modes.insert(id, ReadMode::Utf8Text);
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // readRange(handle, offset, len) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "readRange",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      h_v: Value<'js>,
                      off_v: Value<'js>,
                      len_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    let off = require_safe_u64(&off_v, "offset").map_err(|m| throw_js(&ctx, m))?;
                    let len = require_safe_u64(&len_v, "len").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .read_range(h, off, len)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // writeBytes(handle, data, atomic?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "writeBytes",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      h_v: Value<'js>,
                      data_v: Value<'js>,
                      atomic_v: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    let bytes = read_bytes_input(data_v).map_err(|m| throw_js(&ctx, m))?;
                    let atomic = atomic_v.0.and_then(|v| v.as_bool()).unwrap_or(false);
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .write_bytes(h, bytes, atomic)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // appendBytes(handle, data) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "appendBytes",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      h_v: Value<'js>,
                      data_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let h = require_handle(&h_v, "handle").map_err(|m| throw_js(&ctx, m))?;
                    let bytes = read_bytes_input(data_v).map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .append_bytes(h, bytes)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // readDir(dirHandle, cursor?, limit?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "readDir",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      dir_v: Value<'js>,
                      cursor_v: Opt<Value<'js>>,
                      limit_v: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let dir = require_handle(&dir_v, "dir").map_err(|m| throw_js(&ctx, m))?;
                    let cursor = match cursor_v.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            Some(require_string(&v, "cursor").map_err(|m| throw_js(&ctx, m))?)
                        }
                        _ => None,
                    };
                    let limit = match limit_v.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            require_safe_u64(&v, "limit").map_err(|m| throw_js(&ctx, m))? as usize
                        }
                        _ => 256,
                    };
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .read_dir(dir, cursor, limit)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // createDirAll(dirHandle, relPath) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "createDirAll",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      dir_v: Value<'js>,
                      rel_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let dir = require_handle(&dir_v, "dir").map_err(|m| throw_js(&ctx, m))?;
                    let rel = require_string(&rel_v, "relPath").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .create_dir_all(dir, &rel)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // remove(dirHandle, name, recursive?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "remove",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      dir_v: Value<'js>,
                      name_v: Value<'js>,
                      rec_v: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let dir = require_handle(&dir_v, "dir").map_err(|m| throw_js(&ctx, m))?;
                    let name = require_string(&name_v, "name").map_err(|m| throw_js(&ctx, m))?;
                    let recursive = rec_v.0.and_then(|v| v.as_bool()).unwrap_or(false);
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .remove(dir, &name, recursive)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // rename(srcDir, srcName, dstDir, dstName) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "rename",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      src_dir_v: Value<'js>,
                      src_name_v: Value<'js>,
                      dst_dir_v: Value<'js>,
                      dst_name_v: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let src_dir =
                        require_handle(&src_dir_v, "srcDir").map_err(|m| throw_js(&ctx, m))?;
                    let src_name =
                        require_string(&src_name_v, "srcName").map_err(|m| throw_js(&ctx, m))?;
                    let dst_dir =
                        require_handle(&dst_dir_v, "dstDir").map_err(|m| throw_js(&ctx, m))?;
                    let dst_name =
                        require_string(&dst_name_v, "dstName").map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .rename(src_dir, &src_name, dst_dir, &dst_name)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // openFilePicker(opts?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "openFilePicker",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, opts_v: Opt<Value<'js>>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let opts = parse_picker_opts(opts_v.0).map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .open_file_picker(opts)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
                    Ok(id.0 as f64)
                },
            )?,
        )?;
    }

    // saveFilePicker(opts?) -> opId
    {
        let st = Rc::clone(&store);
        ns.set(
            "saveFilePicker",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, opts_v: Opt<Value<'js>>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let opts = parse_save_opts(opts_v.0).map_err(|m| throw_js(&ctx, m))?;
                    let id = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .save_file_picker(opts)
                        .map_err(|e| throw_js(&ctx, format!("FsError: {e}")))?;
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
                    Ok(st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?
                        .backend
                        .pending_count() as u32)
                },
            )?,
        )?;
    }

    // pollEvents(maxEvents?) -> FsEvent[]
    {
        let st = store;
        ns.set(
            "pollEvents",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      max_v: Opt<Value<'js>>|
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
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FsAdapterStore"))?;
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
                    let ns_obj: Object<'js> = ctx.globals().get("__lim_fs")?;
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

    ctx.globals().set("__lim_fs", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_fs::MemoryFsBackend;
    use lim_rquickjs::lim_ui_core::UiEngine;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};

    use super::*;

    #[test]
    fn fs_rquickjs_handles_range_and_atomic_write() {
        let handle = EngineHandle::new(UiEngine::new());
        let rt = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(FsAdapterStore::new(MemoryFsBackend::new())));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            rt.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .expect("install");
            let res: String = rt
                .eval(
                    r#"
                    const caps = __lim_fs.capabilities();
                    __lim_fs.openAppDir('cache');
                    const dir = __lim_fs.pollEvents(8)[0].handle;
                    __lim_fs.openChild(dir, 'sample.bin');
                    const file = __lim_fs.pollEvents(8)[0].handle;
                    __lim_fs.writeBytes(file, new Uint8Array([65, 66, 67, 68, 69]), true);
                    __lim_fs.readRange(file, 1, 3);
                    __lim_fs.readText(file, 64);
                    const evs = __lim_fs.pollEvents(8);
                    const range = Array.from(evs[1].data).join(',');
                    __lim_fs.releaseHandle(file);
                    __lim_fs.releaseHandle(dir);
                    caps.atomicReplace + '|' + range + '|' + evs[2].text
                    "#,
                )
                .expect("eval");
            assert_eq!(res, "true|66,67,68|ABCDE");
        }
    }
}
