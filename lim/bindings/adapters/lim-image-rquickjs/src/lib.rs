//! Independent QuickJS (`rquickjs 0.15`) adapter for `lim-image`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-image` (reusing `lim_rquickjs::lim_ui_core::skia_safe`).
//! - Installs global `__lim_image` via [`install`].
//! - Writes decoded `skia_safe::Image` instances directly into caller-owned
//!   `Slot<Option<sk::Image>>` handles in Rust (`step_all`), enforcing per-slot monotonic write
//!   tickets so recycled nodes (`A -> B`) can never suffer stale overwrites.

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

use lim_image::{
    AsyncDecoderConfig, AsyncImageDecoder, DecodeId, DecodeRequest, DecodedImage,
    DecodedImageCache, DecoderExecutionMode, ImageCacheKey, ImageError, decode, decode_thumbhash,
    encode_thumbhash, image_from_rgba8888, sync_slot, thumbhash_aspect_ratio,
};
use lim_rquickjs::lim_ui_core::{Slot, UiEngine, skia_safe as sk};
use lim_rquickjs::rquickjs::{Array, ArrayBuffer, Ctx, Exception, Function, Object, TypedArray, Value};
use lim_rquickjs::{BindingError, EngineHandle};

/// Default LRU byte cache budget (64 MiB).
pub const DEFAULT_IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;

type WakeupHook = Arc<dyn Fn() + Send + Sync>;

struct PendingImageJob {
    slot: Slot<Option<sk::Image>>,
    ticket: u64,
    cache_key: Option<ImageCacheKey>,
    revision: u64,
}

/// Completed async image decode metadata event delivered to script (pixels stay in Rust/Skia).
#[derive(Debug, Clone)]
pub struct ImageDecodeEvent {
    /// Positive decode identifier returned by `decodeToSlot`.
    pub id: u64,
    /// Caller-supplied content revision.
    pub revision: u64,
    /// `true` if decode succeeded and (if not superseded) was published to `targetSlot`.
    pub ok: bool,
    /// `true` if a newer write to `targetSlot` superseded this completion before publication.
    pub superseded: bool,
    /// Decoded pixel width when `ok == true`.
    pub width: Option<i32>,
    /// Decoded pixel height when `ok == true`.
    pub height: Option<i32>,
    /// Original encoded width when `ok == true`.
    pub original_width: Option<i32>,
    /// Original encoded height when `ok == true`.
    pub original_height: Option<i32>,
    /// Explicit error description when `ok == false`.
    pub error: Option<String>,
}

/// Retained image decoding and LRU cache store shared between the Rust host loop and QuickJS.
pub struct ImageAdapterStore {
    decoder_config: AsyncDecoderConfig,
    decoder: Option<AsyncImageDecoder>,
    wakeup: Option<WakeupHook>,
    cache: DecodedImageCache,
    pending: HashMap<DecodeId, PendingImageJob>,
    slot_tickets: HashMap<Slot<Option<sk::Image>>, u64>,
    next_ticket: u64,
    completed: VecDeque<ImageDecodeEvent>,
}

impl Default for ImageAdapterStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageAdapterStore {
    /// Creates a store with default decoder limits and a 64 MiB LRU cache.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(AsyncDecoderConfig::default(), DEFAULT_IMAGE_CACHE_BYTES)
            .expect("default ImageAdapterStore capacity is valid")
    }

    /// Creates a store with explicit decoder queue/memory limits and LRU cache byte budget.
    pub fn with_config(
        decoder_config: AsyncDecoderConfig,
        cache_bytes: usize,
    ) -> Result<Self, ImageError> {
        let cache = DecodedImageCache::new(cache_bytes)?;
        Ok(Self {
            decoder_config,
            decoder: None,
            wakeup: None,
            cache,
            pending: HashMap::new(),
            slot_tickets: HashMap::new(),
            next_ticket: 1,
            completed: VecDeque::new(),
        })
    }

    /// Installs a cross-thread wakeup hook invoked whenever a background decode completes.
    pub fn set_wakeup_hook(&mut self, wakeup: Option<WakeupHook>) {
        self.wakeup = wakeup.clone();
        if let Some(dec) = &self.decoder {
            dec.set_wakeup_hook(wakeup);
        }
    }

    /// Reports the honest execution mode (`AsyncWorker` on native, `BoundedSync` on Wasm).
    #[must_use]
    pub const fn execution_mode(&self) -> DecoderExecutionMode {
        #[cfg(not(target_arch = "wasm32"))]
        {
            DecoderExecutionMode::AsyncWorker
        }
        #[cfg(target_arch = "wasm32")]
        {
            DecoderExecutionMode::BoundedSync
        }
    }

    fn ensure_decoder(&mut self) -> Result<&mut AsyncImageDecoder, ImageError> {
        if self.decoder.is_none() {
            let dec =
                AsyncImageDecoder::try_new_with_wakeup(self.decoder_config, self.wakeup.clone())?;
            self.decoder = Some(dec);
        }
        Ok(self.decoder.as_mut().expect("decoder initialized"))
    }

    fn bump_slot_ticket(&mut self, slot: Slot<Option<sk::Image>>) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket = self.next_ticket.wrapping_add(1).max(1);
        self.slot_tickets.insert(slot, ticket);
        ticket
    }

    /// Drains ready background decode completions, populates the LRU cache, and writes non-stale
    /// images directly into their bound `Slot<Option<sk::Image>>` handles in Rust.
    ///
    /// Returns `Ok(true)` if at least one slot was updated (signaling redraw), `Ok(false)`
    /// otherwise.
    pub fn step_all(&mut self, engine: &mut UiEngine) -> Result<bool, ImageError> {
        let Some(dec) = self.decoder.as_mut() else {
            return Ok(false);
        };
        let ready = dec.poll_completed();
        if ready.is_empty() {
            return Ok(false);
        }

        let mut any_slot_changed = false;
        for item in ready {
            let Some(job) = self.pending.remove(&item.id) else {
                continue;
            };
            let is_current = self.slot_tickets.get(&job.slot) == Some(&job.ticket);
            match item.result {
                Ok(decoded) => {
                    let w = decoded.image.width();
                    let h = decoded.image.height();
                    let ow = decoded.original_size.width;
                    let oh = decoded.original_size.height;
                    if let Some(key) = job.cache_key {
                        let _ = self.cache.insert_decoded(key, decoded.clone());
                    }
                    let mut superseded = !is_current;
                    if is_current {
                        match sync_slot(engine, job.slot, Some(decoded.image)) {
                            Ok(changed) => any_slot_changed |= changed,
                            Err(ImageError::Engine(_)) => {
                                // Target slot was destroyed while decoding: retire ticket cleanly.
                                self.slot_tickets.remove(&job.slot);
                                superseded = true;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    self.completed.push_back(ImageDecodeEvent {
                        id: item.id.raw(),
                        revision: job.revision,
                        ok: true,
                        superseded,
                        width: Some(w),
                        height: Some(h),
                        original_width: Some(ow),
                        original_height: Some(oh),
                        error: None,
                    });
                }
                Err(err) => {
                    self.completed.push_back(ImageDecodeEvent {
                        id: item.id.raw(),
                        revision: job.revision,
                        ok: false,
                        superseded: !is_current,
                        width: None,
                        height: None,
                        original_width: None,
                        original_height: None,
                        error: Some(err.to_string()),
                    });
                }
            }
        }
        Ok(any_slot_changed)
    }

    /// Returns `true` if any decode completions are queued for script delivery.
    #[inline]
    #[must_use]
    pub fn has_completed_events(&self) -> bool {
        !self.completed.is_empty()
    }

    /// Returns `true` if any background decodes are still in flight.
    #[inline]
    #[must_use]
    pub fn has_in_flight(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Evicts GPU-backed textures from the LRU cache on GPU context loss while preserving CPU
    /// raster images.
    pub fn on_gpu_context_lost(&mut self) -> usize {
        self.cache.evict_gpu_backed()
    }

    /// Cancels all in-flight jobs and clears pending completions cleanly on teardown.
    pub fn clear_all(&mut self) {
        if let Some(dec) = self.decoder.as_mut() {
            let ids: Vec<DecodeId> = self.pending.keys().copied().collect();
            for id in ids {
                let _ = dec.cancel(id);
            }
        }
        self.pending.clear();
        self.slot_tickets.clear();
        self.completed.clear();
        self.cache.clear();
    }

    fn drain_events(&mut self, max_events: usize) -> Vec<ImageDecodeEvent> {
        let count = self.completed.len().min(max_events.max(1));
        self.completed.drain(..count).collect()
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(
    ctx: &Ctx<'js>,
    res: Result<T, BindingError>,
) -> lim_rquickjs::rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn read_binary_bytes<'js>(val: Value<'js>, field: &str) -> Result<Vec<u8>, String> {
    if let Ok(ta) = TypedArray::<u8>::from_value(val.clone()) {
        // SAFETY: No JavaScript executes while the slice is borrowed; `TypedArray::as_bytes()`
        // returns the view respecting `byteOffset` and `byteLength` (or `None` if detached), and
        // we immediately copy into an owned `Vec<u8>`.
        #[allow(unsafe_code)]
        let slice = unsafe { ta.as_bytes() }
            .ok_or_else(|| format!("InvalidSpec: Uint8Array for '{field}' is detached"))?;
        return Ok(slice.to_vec());
    }
    if let Some(ab) = ArrayBuffer::from_value(val) {
        // SAFETY: No JavaScript executes while the slice is borrowed; immediately copied into
        // owned `Vec<u8>` (returns `None` if detached).
        #[allow(unsafe_code)]
        let slice = unsafe { ab.as_bytes() }
            .ok_or_else(|| format!("InvalidSpec: ArrayBuffer for '{field}' is detached"))?;
        return Ok(slice.to_vec());
    }
    Err(format!(
        "TypeMismatch: expected Uint8Array or ArrayBuffer for '{field}'"
    ))
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_i32(val: &Value<'_>, field: &str) -> Result<i32, String> {
    if let Some(i) = val.as_int() {
        return Ok(i);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= f64::from(i32::MIN)
        && f <= f64::from(i32::MAX)
    {
        return Ok(f as i32);
    }
    Err(format!(
        "TypeMismatch: expected integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_u64(val: &Value<'_>, field: &str) -> Result<u64, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u64);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && (0.0..=9_007_199_254_740_991.0).contains(&f)
    {
        return Ok(f as u64);
    }
    Err(format!(
        "TypeMismatch: expected safe non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_subset(val: &Value<'_>) -> Result<Option<[i32; 4]>, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(arr) = val.as_array() else {
        return Err("TypeMismatch: expected [left, top, right, bottom] for 'subset'".to_string());
    };
    if arr.len() != 4 {
        return Err("InvalidSpec: 'subset' must have exactly 4 integers".to_string());
    }
    let l: Value<'_> = arr.get(0).map_err(|e| format!("JsError: {e}"))?;
    let t: Value<'_> = arr.get(1).map_err(|e| format!("JsError: {e}"))?;
    let r: Value<'_> = arr.get(2).map_err(|e| format!("JsError: {e}"))?;
    let b: Value<'_> = arr.get(3).map_err(|e| format!("JsError: {e}"))?;
    Ok(Some([
        parse_i32(&l, "subset[0]")?,
        parse_i32(&t, "subset[1]")?,
        parse_i32(&r, "subset[2]")?,
        parse_i32(&b, "subset[3]")?,
    ]))
}

fn parse_cache_key(val: &Value<'_>) -> Result<ImageCacheKey, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected object for 'cacheKey'".to_string());
    };
    let source_id_val: Value<'_> = obj.get("sourceId").map_err(|e| format!("JsError: {e}"))?;
    let source_id = parse_u64(&source_id_val, "cacheKey.sourceId")?;
    let rev_val: Value<'_> = obj.get("revision").map_err(|e| format!("JsError: {e}"))?;
    let revision = if rev_val.is_undefined() || rev_val.is_null() {
        0
    } else {
        parse_u64(&rev_val, "cacheKey.revision")?
    };
    let tw_val: Value<'_> = obj
        .get("targetWidth")
        .map_err(|e| format!("JsError: {e}"))?;
    let th_val: Value<'_> = obj
        .get("targetHeight")
        .map_err(|e| format!("JsError: {e}"))?;
    let target_size = match (
        tw_val.is_undefined() || tw_val.is_null(),
        th_val.is_undefined() || th_val.is_null(),
    ) {
        (true, true) => None,
        (false, false) => Some([
            parse_u32(&tw_val, "cacheKey.targetWidth")?,
            parse_u32(&th_val, "cacheKey.targetHeight")?,
        ]),
        _ => {
            return Err(
                "InvalidSpec: cacheKey.targetWidth and targetHeight must both be provided"
                    .to_string(),
            );
        }
    };
    let sub_val: Value<'_> = obj.get("subset").map_err(|e| format!("JsError: {e}"))?;
    let subset = parse_subset(&sub_val)?;
    let frame_val: Value<'_> = obj
        .get("frameIndex")
        .map_err(|e| format!("JsError: {e}"))?;
    let frame_index = if frame_val.is_undefined() || frame_val.is_null() {
        0
    } else {
        parse_u32(&frame_val, "cacheKey.frameIndex")?
    };
    let color_val: Value<'_> = obj
        .get("colorVariant")
        .map_err(|e| format!("JsError: {e}"))?;
    let color_variant = if color_val.is_undefined() || color_val.is_null() {
        0
    } else {
        let v = parse_u32(&color_val, "cacheKey.colorVariant")?;
        u8::try_from(v)
            .map_err(|_| "InvalidSpec: cacheKey.colorVariant must be in 0..=255".to_string())?
    };
    Ok(ImageCacheKey {
        source_id,
        revision,
        target_size,
        subset,
        frame_index,
        color_variant,
    })
}

struct ParsedDecodeOpts {
    revision: u64,
    target_size: Option<[u32; 2]>,
    subset: Option<[i32; 4]>,
    frame_index: u32,
    cache_key: Option<ImageCacheKey>,
    max_decode_memory: Option<usize>,
}

fn parse_decode_opts(val: &Value<'_>) -> Result<ParsedDecodeOpts, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(ParsedDecodeOpts {
            revision: 0,
            target_size: None,
            subset: None,
            frame_index: 0,
            cache_key: None,
            max_decode_memory: None,
        });
    }
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected object for decode options".to_string());
    };
    let rev_val: Value<'_> = obj.get("revision").map_err(|e| format!("JsError: {e}"))?;
    let revision = if rev_val.is_undefined() || rev_val.is_null() {
        0
    } else {
        parse_u64(&rev_val, "opts.revision")?
    };
    let tw_val: Value<'_> = obj
        .get("targetWidth")
        .map_err(|e| format!("JsError: {e}"))?;
    let th_val: Value<'_> = obj
        .get("targetHeight")
        .map_err(|e| format!("JsError: {e}"))?;
    let target_size = match (
        tw_val.is_undefined() || tw_val.is_null(),
        th_val.is_undefined() || th_val.is_null(),
    ) {
        (true, true) => None,
        (false, false) => Some([
            parse_u32(&tw_val, "opts.targetWidth")?,
            parse_u32(&th_val, "opts.targetHeight")?,
        ]),
        _ => {
            return Err(
                "InvalidSpec: opts.targetWidth and opts.targetHeight must both be provided"
                    .to_string(),
            );
        }
    };
    let sub_val: Value<'_> = obj.get("subset").map_err(|e| format!("JsError: {e}"))?;
    let subset = parse_subset(&sub_val)?;
    let frame_val: Value<'_> = obj
        .get("frameIndex")
        .map_err(|e| format!("JsError: {e}"))?;
    let frame_index = if frame_val.is_undefined() || frame_val.is_null() {
        0
    } else {
        parse_u32(&frame_val, "opts.frameIndex")?
    };
    let mem_val: Value<'_> = obj
        .get("maxDecodeMemory")
        .map_err(|e| format!("JsError: {e}"))?;
    let max_decode_memory = if mem_val.is_undefined() || mem_val.is_null() {
        None
    } else {
        let bytes = parse_u64(&mem_val, "opts.maxDecodeMemory")?;
        Some(usize::try_from(bytes).map_err(|_| "InvalidSpec: maxDecodeMemory overflow")?)
    };
    let ck_val: Value<'_> = obj.get("cacheKey").map_err(|e| format!("JsError: {e}"))?;
    let cache_key = if ck_val.is_undefined() || ck_val.is_null() {
        None
    } else {
        let mut key = parse_cache_key(&ck_val)?;
        if key.target_size.is_none() {
            key.target_size = target_size;
        }
        if key.subset.is_none() {
            key.subset = subset;
        }
        if key.frame_index == 0 {
            key.frame_index = frame_index;
        }
        Some(key)
    };
    Ok(ParsedDecodeOpts {
        revision,
        target_size,
        subset,
        frame_index,
        cache_key,
        max_decode_memory,
    })
}

fn build_decode_request(bytes: Vec<u8>, opts: &ParsedDecodeOpts) -> Result<DecodeRequest, String> {
    let mut req = DecodeRequest::new(sk::Data::new_copy(&bytes));
    if let Some([w, h]) = opts.target_size {
        let iw = i32::try_from(w).map_err(|_| "InvalidSpec: targetWidth > i32::MAX")?;
        let ih = i32::try_from(h).map_err(|_| "InvalidSpec: targetHeight > i32::MAX")?;
        req.target_size = Some(sk::ISize::new(iw, ih));
    }
    if let Some([l, t, r, b]) = opts.subset {
        req.subset = Some(sk::IRect::new(l, t, r, b));
    }
    req.frame_index = opts.frame_index as usize;
    if let Some(mem) = opts.max_decode_memory {
        req.max_decode_memory = Some(mem);
    }
    Ok(req)
}

fn event_to_js<'js>(
    ctx: &Ctx<'js>,
    ev: &ImageDecodeEvent,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("id", ev.id as f64)?;
    obj.set("revision", ev.revision as f64)?;
    obj.set("ok", ev.ok)?;
    obj.set("superseded", ev.superseded)?;
    if let Some(w) = ev.width {
        obj.set("width", w)?;
    }
    if let Some(h) = ev.height {
        obj.set("height", h)?;
    }
    if let Some(ow) = ev.original_width {
        obj.set("originalWidth", ow)?;
    }
    if let Some(oh) = ev.original_height {
        obj.set("originalHeight", oh)?;
    }
    if let Some(err) = &ev.error {
        obj.set("error", err.as_str())?;
    }
    Ok(obj)
}

/// Dispatches up to `max_events` queued completion events to `__lim_image._onEvents` (if set),
/// releasing all Rust borrows BEFORE invoking JavaScript so handlers may freely call `__lim_image`
/// reentrantly. Returns the number of dispatched events (`0` with zero VM overhead when idle).
pub fn dispatch_events_in_ctx<'js>(
    ctx: &Ctx<'js>,
    store: &Rc<RefCell<ImageAdapterStore>>,
    max_events: usize,
) -> lim_rquickjs::rquickjs::Result<usize> {
    let batch = {
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: ImageAdapterStore"))?;
        if !guard.has_completed_events() {
            return Ok(0);
        }
        guard.drain_events(max_events)
    };
    if batch.is_empty() {
        return Ok(0);
    }
    let ns: Option<Object<'js>> = ctx.globals().get("__lim_image").ok();
    let handler: Option<Function<'js>> = ns.and_then(|o| o.get("_onEvents").ok());
    let Some(func) = handler else {
        // Put events back if no push handler is installed (caller may use pull `pollCompleted`).
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: ImageAdapterStore"))?;
        for ev in batch.into_iter().rev() {
            guard.completed.push_front(ev);
        }
        return Ok(0);
    };
    let arr = Array::new(ctx.clone())?;
    for (i, ev) in batch.iter().enumerate() {
        arr.set(i, event_to_js(ctx, ev)?)?;
    }
    let count = batch.len();
    let _: Value<'js> = func.call((arr,))?;
    Ok(count)
}

/// Installs the global `__lim_image` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<ImageAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // executionMode() -> "async-worker" | "bounded-sync"
    {
        let st = Rc::clone(&store);
        ns.set(
            "executionMode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<&'static str> {
                let guard = st
                    .try_borrow()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                Ok(match guard.execution_mode() {
                    DecoderExecutionMode::AsyncWorker => "async-worker",
                    DecoderExecutionMode::BoundedSync => "bounded-sync",
                })
            })?,
        )?;
    }

    // decodeToSlot(bytes, targetSlot, opts?) -> decodeId
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "decodeToSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      bytes_val: Value<'js>,
                      slot_val: Value<'js>,
                      opts_val: lim_rquickjs::rquickjs::function::Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let bytes =
                        read_binary_bytes(bytes_val, "bytes").map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_image(&slot_val))?;
                    let opts_v = opts_val.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    let opts = parse_decode_opts(&opts_v).map_err(|m| throw_js(&ctx, m))?;
                    let req = build_decode_request(bytes, &opts).map_err(|m| throw_js(&ctx, m))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                    let ticket = guard.bump_slot_ticket(slot);
                    let id = guard
                        .ensure_decoder()
                        .and_then(|dec| dec.submit(req, opts.revision))
                        .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                    guard.pending.insert(
                        id,
                        PendingImageJob {
                            slot,
                            ticket,
                            cache_key: opts.cache_key,
                            revision: opts.revision,
                        },
                    );
                    Ok(id.raw() as f64)
                },
            )?,
        )?;
    }

    // decodeSyncToSlot(bytes, targetSlot, opts?) -> { width, height, originalWidth, originalHeight }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "decodeSyncToSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      bytes_val: Value<'js>,
                      slot_val: Value<'js>,
                      opts_val: lim_rquickjs::rquickjs::function::Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let bytes =
                        read_binary_bytes(bytes_val, "bytes").map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_image(&slot_val))?;
                    let opts_v = opts_val.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    let opts = parse_decode_opts(&opts_v).map_err(|m| throw_js(&ctx, m))?;
                    let req = build_decode_request(bytes, &opts).map_err(|m| throw_js(&ctx, m))?;
                    let decoded =
                        decode(req).map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                    let _ = guard.bump_slot_ticket(slot);
                    if let Some(key) = opts.cache_key {
                        let _ = guard.cache.insert_decoded(key, decoded.clone());
                    }
                    let img = decoded.image.clone();
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, Some(img))))?;

                    let out = Object::new(ctx.clone())?;
                    out.set("width", decoded.image.width())?;
                    out.set("height", decoded.image.height())?;
                    out.set("originalWidth", decoded.original_size.width)?;
                    out.set("originalHeight", decoded.original_size.height)?;
                    Ok(out)
                },
            )?,
        )?;
    }

    // cancelDecode(id) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "cancelDecode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                let raw_id = parse_u64(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                let target = guard
                    .pending
                    .keys()
                    .copied()
                    .find(|k| k.raw() == raw_id);
                let Some(id) = target else {
                    return Ok(false);
                };
                guard.pending.remove(&id);
                if let Some(dec) = guard.decoder.as_mut() {
                    let _ = dec.cancel(id);
                }
                Ok(true)
            })?,
        )?;
    }

    // decodeThumbHashToSlot(bytes, targetSlot) -> { width, height, aspectRatio }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "decodeThumbHashToSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      bytes_val: Value<'js>,
                      slot_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let bytes =
                        read_binary_bytes(bytes_val, "bytes").map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_image(&slot_val))?;
                    let img = decode_thumbhash(&bytes)
                        .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                    let aspect = thumbhash_aspect_ratio(&bytes)
                        .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                    let w = img.width();
                    let h = img.height();
                    {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                        let _ = guard.bump_slot_ticket(slot);
                    }
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, Some(img))))?;
                    let out = Object::new(ctx.clone())?;
                    out.set("width", w)?;
                    out.set("height", h)?;
                    out.set("aspectRatio", f64::from(aspect))?;
                    Ok(out)
                },
            )?,
        )?;
    }

    // encodeThumbHash(width, height, rgbaBytes) -> Uint8Array
    {
        ns.set(
            "encodeThumbHash",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      w_val: Value<'js>,
                      h_val: Value<'js>,
                      rgba_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<TypedArray<'js, u8>> {
                    let w = parse_u32(&w_val, "width").map_err(|m| throw_js(&ctx, m))?;
                    let h = parse_u32(&h_val, "height").map_err(|m| throw_js(&ctx, m))?;
                    let rgba =
                        read_binary_bytes(rgba_val, "rgbaBytes").map_err(|m| throw_js(&ctx, m))?;
                    let hash = encode_thumbhash(w as usize, h as usize, &rgba)
                        .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                    TypedArray::<u8>::new(ctx.clone(), hash)
                },
            )?,
        )?;
    }

    // thumbHashAspectRatio(bytes) -> number
    {
        ns.set(
            "thumbHashAspectRatio",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, bytes_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                let bytes = read_binary_bytes(bytes_val, "bytes").map_err(|m| throw_js(&ctx, m))?;
                let ratio = thumbhash_aspect_ratio(&bytes)
                    .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                Ok(f64::from(ratio))
            })?,
        )?;
    }

    // setRgbaToSlot(targetSlot, width, height, premul, rgbaBytes) -> boolean
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setRgbaToSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      w_val: Value<'js>,
                      h_val: Value<'js>,
                      premul: bool,
                      rgba_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<bool> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_image(&slot_val))?;
                    let w = parse_u32(&w_val, "width").map_err(|m| throw_js(&ctx, m))?;
                    let h = parse_u32(&h_val, "height").map_err(|m| throw_js(&ctx, m))?;
                    let rgba =
                        read_binary_bytes(rgba_val, "rgbaBytes").map_err(|m| throw_js(&ctx, m))?;
                    let img = image_from_rgba8888(w, h, premul, &rgba)
                        .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                    {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                        let _ = guard.bump_slot_ticket(slot);
                    }
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, Some(img))))
                },
            )?,
        )?;
    }

    // clearSlot(targetSlot) -> boolean (also supersedes any in-flight decode targeting targetSlot)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "clearSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, slot_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                let slot = to_js_binding(&ctx, eng.extract_slot_image(&slot_val))?;
                {
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                    let _ = guard.bump_slot_ticket(slot);
                }
                to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, None)))
            })?,
        )?;
    }

    // bindCachedToSlot(cacheKey, targetSlot) -> { hit, width?, height?, originalWidth?, originalHeight? }
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "bindCachedToSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      key_val: Value<'js>,
                      slot_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let key = parse_cache_key(&key_val).map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_image(&slot_val))?;
                    let hit: Option<DecodedImage> = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                        let found = guard.cache.get_decoded(&key);
                        if found.is_some() {
                            let _ = guard.bump_slot_ticket(slot);
                        }
                        found
                    };
                    let out = Object::new(ctx.clone())?;
                    if let Some(decoded) = hit {
                        let w = decoded.image.width();
                        let h = decoded.image.height();
                        let ow = decoded.original_size.width;
                        let oh = decoded.original_size.height;
                        to_js_binding(
                            &ctx,
                            eng.with_engine(|e| e.set_slot(slot, Some(decoded.image))),
                        )?;
                        out.set("hit", true)?;
                        out.set("width", w)?;
                        out.set("height", h)?;
                        out.set("originalWidth", ow)?;
                        out.set("originalHeight", oh)?;
                    } else {
                        out.set("hit", false)?;
                    }
                    Ok(out)
                },
            )?,
        )?;
    }

    // evictCache(cacheKey) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "evictCache",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, key_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                let key = parse_cache_key(&key_val).map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                Ok(guard.cache.remove(&key).is_some())
            })?,
        )?;
    }

    // clearCache()
    {
        let st = Rc::clone(&store);
        ns.set(
            "clearCache",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                guard.cache.clear();
                Ok(())
            })?,
        )?;
    }

    // setCacheBudget(maxBytes) -> evictedCount
    {
        let st = Rc::clone(&store);
        ns.set(
            "setCacheBudget",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, bytes_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<u32> {
                let raw = parse_u64(&bytes_val, "maxBytes").map_err(|m| throw_js(&ctx, m))?;
                let bytes = usize::try_from(raw)
                    .map_err(|_| throw_js(&ctx, "InvalidSpec: maxBytes overflow"))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                let evicted = guard
                    .cache
                    .set_max_bytes(bytes)
                    .map_err(|e| throw_js(&ctx, format!("ImageError: {e}")))?;
                Ok(evicted as u32)
            })?,
        )?;
    }

    // cacheStats() -> { count, currentBytes, maxBytes, inFlight }
    {
        let st = Rc::clone(&store);
        ns.set(
            "cacheStats",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                let guard = st
                    .try_borrow()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                let out = Object::new(ctx.clone())?;
                out.set("count", guard.cache.len() as u32)?;
                out.set("currentBytes", guard.cache.current_bytes() as f64)?;
                out.set("maxBytes", guard.cache.max_bytes() as f64)?;
                out.set("inFlight", guard.pending.len() as u32)?;
                Ok(out)
            })?,
        )?;
    }

    // pollCompleted(maxEvents?) -> ImageDecodeEvent[]
    {
        let st = store;
        ns.set(
            "pollCompleted",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      max_val: lim_rquickjs::rquickjs::function::Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let limit = match max_val.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            parse_u32(&v, "maxEvents").map_err(|m| throw_js(&ctx, m))? as usize
                        }
                        _ => 64,
                    };
                    let batch = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ImageAdapterStore"))?;
                        guard.drain_events(limit)
                    };
                    let arr = Array::new(ctx.clone())?;
                    for (i, ev) in batch.iter().enumerate() {
                        arr.set(i, event_to_js(&ctx, ev)?)?;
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
                    let ns_obj: Object<'js> = ctx.globals().get("__lim_image")?;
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

    ctx.globals().set("__lim_image", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use lim_rquickjs::{EnginePhase, LimJsRuntime, TypedSlot};

    use super::*;

    fn make_png(w: u32, h: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = 255;
        }
        let img = image_from_rgba8888(w, h, true, &rgba).expect("rgba");
        img.encode(None, sk::EncodedImageFormat::PNG, 95)
            .expect("png")
            .as_bytes()
            .to_vec()
    }

    #[test]
    fn image_rquickjs_async_decode_ticket_supersede_lru_and_thumbhash() {
        let handle = EngineHandle::new(UiEngine::new());
        let rt = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(ImageAdapterStore::new()));
        let slot = handle.with_engine(|e| Ok(e.create_slot::<Option<sk::Image>>(None))).unwrap();

        let png_a = make_png(32, 24, 220, 40, 40);
        let png_b = make_png(16, 16, 40, 220, 40);

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            rt.with_ctx(|ctx| {
                install(&ctx, handle.clone(), Rc::clone(&store))?;
                ctx.globals()
                    .set("__slot", handle.wrap_slot(&ctx, TypedSlot::Image(slot))?)?;
                ctx.globals()
                    .set("__pngA", TypedArray::<u8>::new(ctx.clone(), png_a.clone())?)?;
                ctx.globals()
                    .set("__pngB", TypedArray::<u8>::new(ctx.clone(), png_b.clone())?)?;
                Ok::<(), lim_rquickjs::rquickjs::Error>(())
            })
            .expect("setup");
        }

        // 1. Submit async decode A, then immediately supersede slot with sync decode B (A -> B reuse!).
        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            let res: String = rt
                .eval(
                    r#"
                    const idA = __lim_image.decodeToSlot(__pngA, __slot, {
                        revision: 1,
                        cacheKey: { sourceId: 101, revision: 1 }
                    });
                    const infoB = __lim_image.decodeSyncToSlot(__pngB, __slot, {
                        cacheKey: { sourceId: 202, revision: 1 }
                    });
                    idA + '|' + infoB.width + 'x' + infoB.height
                    "#,
                )
                .expect("eval");
            assert_eq!(res, "1|16x16");
        }

        // Wait for async decode A to finish and step_all into engine.
        let deadline = Instant::now() + Duration::from_secs(5);
        while store.borrow().has_in_flight() && Instant::now() < deadline {
            handle
                .with_engine(|e| {
                    let _ = store.borrow_mut().step_all(e);
                    Ok(())
                })
                .unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }

        // Slot MUST STILL contain B (16x16), NEVER overwritten by stale async decode A (32x24)!
        let cur = handle.with_engine(|e| Ok(e.get_slot(slot)?.clone())).unwrap();
        let img = cur.expect("slot has image");
        assert_eq!((img.width(), img.height()), (16, 16));

        // Poll completion event: A succeeded, was cached, and marked superseded = true; cache hit binds A!
        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            let summary: String = rt
                .eval(
                    r#"
                    const evs = __lim_image.pollCompleted();
                    const hitA = __lim_image.bindCachedToSlot({ sourceId: 101, revision: 1 }, __slot);
                    const hash = __lim_image.encodeThumbHash(4, 4, new Uint8Array(4 * 4 * 4).fill(200));
                    const th = __lim_image.decodeThumbHashToSlot(hash, __slot);
                    evs.length + '|' + evs[0].ok + '|' + evs[0].superseded + '|' + hitA.hit + '|' + hitA.originalWidth + '|' + (th.width > 0)
                    "#,
                )
                .expect("eval 2");
            assert_eq!(summary, "1|true|true|true|32|true");
        }
    }
}
