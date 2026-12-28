//! Independent QuickJS (`rquickjs 0.15`) adapter for `lim-codecs`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-codecs` (ZERO dependency on `lim-codecs-{apple,android,web}`).
//! - Accepts an injectable [`MediaBackendFactory`] at the app entrypoint via
//!   [`CodecsAdapterStore::with_backend_factory`].
//! - Supports high-speed zero-VM native byte feeding via [`CodecsAdapterStore::push_bytes_native`]
//!   so `lim-fetch`/`lim-fs` `Arc<[u8]>` chunks bypass the script VM completely.
//! - Installs global `__lim_codecs` via [`install`] with 1:1 symmetry with `lim-codecs-mlua`.

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use lim_codecs::analysis::{
    LogSpectrumAnalyzer, PcmBlock, compute_rgb_parade_histogram, pack_spectrum_vec4,
};
use lim_codecs::{
    AudioCodec, CodecBackendCapabilities, CodecError, CodecWakeupHook, MediaBackendFactory,
    MediaCommand, MediaPlayerBackend, MediaPlayerConfig, MediaPlayerEvent, MediaTime,
    PlaybackState, SeekMode, SyntheticMediaPlayer, VideoCodec,
};
use lim_rquickjs::lim_ui_core::{Slot, UiEngine, skia_safe as sk};
use lim_rquickjs::rquickjs::function::Opt;
use lim_rquickjs::rquickjs::{Array, ArrayBuffer, Ctx, Exception, Function, Object, TypedArray, Value};
use lim_rquickjs::{BindingError, EngineHandle};

const PARADE_COLUMNS: u32 = 64;
const PARADE_BINS: u32 = 64;
const CLOCK_TIMESCALE: u32 = 90_000;

struct DefaultSyntheticFactory;

impl MediaBackendFactory for DefaultSyntheticFactory {
    fn capabilities(&self) -> CodecBackendCapabilities {
        CodecBackendCapabilities {
            backend_name: "synthetic-cinema",
            hardware_accelerated: false,
            video_codecs: Vec::new(),
            audio_codecs: Vec::new(),
            min_playback_rate: 0.25,
            max_playback_rate: 4.0,
            pitch_preserving_rate: false,
            supports_pcm_tap: true,
            gpu_blit_owned: false,
        }
    }

    fn create_player(
        &self,
        config: &MediaPlayerConfig,
    ) -> Result<Box<dyn MediaPlayerBackend>, CodecError> {
        Ok(Box::new(SyntheticMediaPlayer::from_config(config)?))
    }
}

struct ManagedPlayer {
    backend: Box<dyn MediaPlayerBackend>,
    frame_slot: Slot<Option<sk::Image>>,
    fft_slots: Vec<Slot<[f32; 4]>>,
    parade_slot: Option<Slot<Option<sk::Image>>>,
    enable_spectrum: bool,
    enable_parade: bool,
    analyzer: LogSpectrumAnalyzer,
}

impl ManagedPlayer {
    fn publish_image(
        &mut self,
        engine: &mut UiEngine,
        image: sk::Image,
    ) -> Result<bool, CodecError> {
        let _ = engine.set_slot(self.frame_slot, Some(image.clone()))?;

        if self.enable_spectrum
            && !self.fft_slots.is_empty()
            && let Some(pcm) = self.backend.poll_pcm_for_analysis()
        {
            let mut bands = [0.0f32; 32];
            if self
                .analyzer
                .compute_32(PcmBlock::from(&pcm), &mut bands)
                .is_ok()
            {
                let packed = pack_spectrum_vec4(&bands);
                for (slot, vec4) in self.fft_slots.iter().zip(packed.iter()) {
                    let _ = engine.set_slot(*slot, *vec4)?;
                }
            }
        }

        if self.enable_parade
            && let Some(parade_slot) = self.parade_slot
            && let Ok(parade) = compute_rgb_parade_histogram(&image, PARADE_COLUMNS, PARADE_BINS)
        {
            let _ = engine.set_slot(parade_slot, Some(parade))?;
        }

        Ok(true)
    }

    fn publish_step(&mut self, engine: &mut UiEngine, dt_secs: f64) -> Result<bool, CodecError> {
        let Some((_info, image)) = self.backend.step(dt_secs)? else {
            return Ok(false);
        };
        self.publish_image(engine, image)
    }

    fn publish_gpu_import(
        &mut self,
        engine: &mut UiEngine,
        importer: &mut lim_codecs::GpuFrameImporter<'_>,
    ) -> Result<bool, CodecError> {
        let Some((_info, image)) = self.backend.import_gpu_frame(importer)? else {
            return Ok(false);
        };
        self.publish_image(engine, image)
    }
}

/// Retained media codecs store shared between the Rust host loop and QuickJS.
pub struct CodecsAdapterStore {
    factory: Arc<dyn MediaBackendFactory>,
    players: HashMap<u32, ManagedPlayer>,
    wakeup: Option<CodecWakeupHook>,
    next_id: u32,
}

impl Default for CodecsAdapterStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CodecsAdapterStore {
    /// Creates a store using the deterministic synthetic test factory (for headless unit tests).
    #[must_use]
    pub fn new() -> Self {
        Self::with_backend_factory(Arc::new(DefaultSyntheticFactory))
    }

    /// Creates a store wired to a real platform [`MediaBackendFactory`] (`AppleMediaBackendFactory`,
    /// `AndroidMediaBackendFactory`, `WebMediaBackendFactory`, or optional FFmpeg).
    #[must_use]
    pub fn with_backend_factory(factory: Arc<dyn MediaBackendFactory>) -> Self {
        Self {
            factory,
            players: HashMap::new(),
            wakeup: None,
            next_id: 1,
        }
    }

    /// Installs or clears the host wakeup hook propagated to all current and future players.
    pub fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>) {
        self.wakeup = wakeup.clone();
        for p in self.players.values_mut() {
            p.backend.set_wakeup_hook(wakeup.clone());
        }
    }

    /// High-speed zero-VM native byte ingestion path: feeds `Arc<[u8]>` chunks straight from
    /// `lim-fetch` or `lim-fs` into player `id` without crossing QuickJS.
    pub fn push_bytes_native(
        &mut self,
        id: u32,
        source_id: u32,
        bytes: Arc<[u8]>,
    ) -> Result<usize, CodecError> {
        let player = self
            .players
            .get_mut(&id)
            .ok_or(CodecError::InvalidConfig("unknown media player id"))?;
        player.backend.push_bytes(source_id, bytes)
    }

    /// Signals native end-of-stream for `(id, source_id)`.
    pub fn signal_eof_native(&mut self, id: u32, source_id: u32) -> Result<(), CodecError> {
        let player = self
            .players
            .get_mut(&id)
            .ok_or(CodecError::InvalidConfig("unknown media player id"))?;
        player.backend.signal_eof(source_id)
    }

    /// Steps all live players purely in Rust and publishes updated frames/spectrum/parade slots.
    pub fn step_all(&mut self, engine: &mut UiEngine, dt_secs: f64) -> Result<bool, CodecError> {
        if !dt_secs.is_finite() || dt_secs < 0.0 {
            return Err(CodecError::InvalidTime("dt_secs must be finite and >= 0.0"));
        }
        let mut any_active = false;
        for player in self.players.values_mut() {
            let _ = player.publish_step(engine, dt_secs)?;
            if player.backend.is_active() {
                any_active = true;
            }
        }
        Ok(any_active)
    }

    /// Invokes each live player's optional GPU-scoped frame import hook inside
    /// `HostApp::on_gpu_import` and publishes newly imported GPU `sk::Image` frames directly into
    /// their `ImageSlot`s right before `UiEngine::prepare_frame`.
    pub fn import_gpu_frames(
        &mut self,
        engine: &mut UiEngine,
        importer: &mut lim_codecs::GpuFrameImporter<'_>,
    ) -> Result<bool, CodecError> {
        let mut any_imported = false;
        for player in self.players.values_mut() {
            any_imported |= player.publish_gpu_import(engine, importer)?;
        }
        Ok(any_imported)
    }

    /// Notifies all live players of host GPU context loss and republishes cleanly.
    pub fn on_gpu_context_lost(&mut self, engine: &mut UiEngine) {
        for player in self.players.values_mut() {
            player.backend.on_gpu_context_lost();
            let _ = player.publish_step(engine, 0.0);
        }
    }

    /// Returns `true` if any player requires continuous frame stepping.
    #[must_use]
    pub fn has_active(&self) -> bool {
        self.players.values().any(|p| p.backend.is_active())
    }

    /// Number of registered players.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.players.len()
    }

    /// Returns `true` if no players are registered.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    /// Returns the lifecycle state of player `id`, if registered.
    #[must_use]
    pub fn playback_state(&self, id: u32) -> Option<PlaybackState> {
        self.players.get(&id).map(|p| p.backend.snapshot().state)
    }

    fn allocate_id(&mut self) -> Result<u32, String> {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| "media player id space exhausted".to_string())?;
        Ok(id)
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

fn require_f64(val: &Value<'_>, field: &str) -> Result<f64, String> {
    let raw = val
        .as_number()
        .ok_or_else(|| format!("TypeMismatch: expected number for '{field}'"))?;
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    Ok(raw)
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
    let n = require_f64(val, field)?;
    if n.fract() != 0.0 || n < 0.0 || n > f64::from(u32::MAX) {
        return Err(format!("TypeMismatch: expected u32 for '{field}'"));
    }
    Ok(n as u32)
}

fn parse_u64(val: &Value<'_>, field: &str) -> Result<u64, String> {
    let n = require_f64(val, field)?;
    if n.fract() != 0.0 || !(0.0..=9_007_199_254_740_991.0).contains(&n) {
        return Err(format!("TypeMismatch: expected safe u64 for '{field}'"));
    }
    Ok(n as u64)
}

fn get_opt_f64(obj: &Object<'_>, field: &str, default: f64) -> Result<f64, String> {
    let v: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if v.is_undefined() || v.is_null() {
        Ok(default)
    } else {
        require_f64(&v, field)
    }
}

fn get_opt_u32(obj: &Object<'_>, field: &str, default: u32) -> Result<u32, String> {
    let v: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if v.is_undefined() || v.is_null() {
        Ok(default)
    } else {
        parse_u32(&v, field)
    }
}

fn get_opt_u64(obj: &Object<'_>, field: &str, default: u64) -> Result<u64, String> {
    let v: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if v.is_undefined() || v.is_null() {
        Ok(default)
    } else {
        parse_u64(&v, field)
    }
}

fn get_opt_bool(obj: &Object<'_>, field: &str, default: bool) -> Result<bool, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    val.as_bool()
        .ok_or_else(|| format!("TypeMismatch: expected boolean for '{field}'"))
}

fn get_opt_string(obj: &Object<'_>, field: &str, default: &str) -> Result<String, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default.to_string());
    }
    val.as_string()
        .ok_or_else(|| format!("TypeMismatch: expected string for '{field}'"))?
        .to_string()
        .map_err(|e| format!("JsError: {e}"))
}

fn read_bytes<'js>(val: Value<'js>) -> Result<Arc<[u8]>, String> {
    if let Ok(ta) = TypedArray::<u8>::from_value(val.clone()) {
        // SAFETY: No JS executes while borrowed; bytes copied immediately into Arc<[u8]>.
        #[allow(unsafe_code)]
        let slice = unsafe { ta.as_bytes() }
            .ok_or_else(|| "InvalidSpec: Uint8Array is detached".to_string())?;
        return Ok(Arc::from(slice));
    }
    if let Some(ab) = ArrayBuffer::from_value(val) {
        // SAFETY: No JS executes while borrowed; bytes copied immediately into Arc<[u8]>.
        #[allow(unsafe_code)]
        let slice = unsafe { ab.as_bytes() }
            .ok_or_else(|| "InvalidSpec: ArrayBuffer is detached".to_string())?;
        return Ok(Arc::from(slice));
    }
    Err("TypeMismatch: expected Uint8Array or ArrayBuffer for 'bytes'".to_string())
}

fn state_str(s: PlaybackState) -> &'static str {
    match s {
        PlaybackState::Idle => "idle",
        PlaybackState::Opening => "opening",
        PlaybackState::Ready => "ready",
        PlaybackState::Playing => "playing",
        PlaybackState::Paused => "paused",
        PlaybackState::Buffering => "buffering",
        PlaybackState::Seeking => "seeking",
        PlaybackState::Ended => "ended",
        PlaybackState::Failed => "failed",
        PlaybackState::Closed => "closed",
    }
}

fn video_codec_str(c: VideoCodec) -> &'static str {
    match c {
        VideoCodec::H264 => "h264",
        VideoCodec::Hevc => "hevc",
        VideoCodec::Av1 => "av1",
        VideoCodec::Vp9 => "vp9",
    }
}

fn audio_codec_str(c: AudioCodec) -> &'static str {
    match c {
        AudioCodec::AacLc => "aac",
        AudioCodec::Opus => "opus",
        AudioCodec::Flac => "flac",
        AudioCodec::Mp3 => "mp3",
        AudioCodec::PcmF32 => "pcm-f32",
    }
}

fn caps_to_js<'js>(
    ctx: &Ctx<'js>,
    caps: &CodecBackendCapabilities,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("backendName", caps.backend_name)?;
    o.set("hardwareAccelerated", caps.hardware_accelerated)?;
    let vc = Array::new(ctx.clone())?;
    for (i, c) in caps.video_codecs.iter().enumerate() {
        vc.set(i, video_codec_str(*c))?;
    }
    o.set("videoCodecs", vc)?;
    let ac = Array::new(ctx.clone())?;
    for (i, c) in caps.audio_codecs.iter().enumerate() {
        ac.set(i, audio_codec_str(*c))?;
    }
    o.set("audioCodecs", ac)?;
    o.set("minPlaybackRate", caps.min_playback_rate)?;
    o.set("maxPlaybackRate", caps.max_playback_rate)?;
    o.set("pitchPreservingRate", caps.pitch_preserving_rate)?;
    o.set("supportsPcmTap", caps.supports_pcm_tap)?;
    o.set("gpuBlitOwned", caps.gpu_blit_owned)?;
    Ok(o)
}

fn event_to_js<'js>(
    ctx: &Ctx<'js>,
    ev: MediaPlayerEvent,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    match ev {
        MediaPlayerEvent::StateChanged {
            state,
            stream_epoch,
        } => {
            o.set("kind", "stateChanged")?;
            o.set("state", state_str(state))?;
            o.set("streamEpoch", stream_epoch as f64)?;
        }
        MediaPlayerEvent::TracksDiscovered { tracks } => {
            o.set("kind", "tracksDiscovered")?;
            o.set("trackCount", tracks.len() as u32)?;
        }
        MediaPlayerEvent::SeekRangeRequired {
            source_id,
            offset,
            len,
        } => {
            o.set("kind", "seekRangeRequired")?;
            o.set("sourceId", source_id)?;
            o.set("offset", offset as f64)?;
            if let Some(l) = len {
                o.set("len", l as f64)?;
            }
        }
        MediaPlayerEvent::Error { message } => {
            o.set("kind", "error")?;
            o.set("message", message)?;
        }
        MediaPlayerEvent::Ended { stream_epoch } => {
            o.set("kind", "ended")?;
            o.set("streamEpoch", stream_epoch as f64)?;
        }
    }
    Ok(o)
}

#[allow(clippy::too_many_arguments)]
fn create_player_impl<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    st: &Rc<RefCell<CodecsAdapterStore>>,
    frame_slot_val: Value<'js>,
    fft_slots_val: Value<'js>,
    parade_slot_val: Value<'js>,
    config_val: Value<'js>,
    force_synthetic: bool,
) -> lim_rquickjs::rquickjs::Result<u32> {
    let frame_slot = to_js_binding(ctx, eng.extract_slot_image(&frame_slot_val))?;
    let mut fft_slots = Vec::new();
    if !fft_slots_val.is_undefined() && !fft_slots_val.is_null() {
        let Some(fft_arr) = fft_slots_val.as_array() else {
            return Err(throw_js(
                ctx,
                "TypeMismatch: expected SlotHandle<'vec4'>[] for 'fftSlots'",
            ));
        };
        for i in 0..fft_arr.len() {
            let item: Value<'_> = fft_arr.get(i)?;
            fft_slots.push(to_js_binding(ctx, eng.extract_slot_vec4(&item))?);
        }
    }
    let parade_slot = if parade_slot_val.is_undefined() || parade_slot_val.is_null() {
        None
    } else {
        Some(to_js_binding(ctx, eng.extract_slot_image(&parade_slot_val))?)
    };

    let mut cfg = MediaPlayerConfig::default();
    if let Some(obj) = config_val.as_object() {
        cfg.format_hint = get_opt_string(obj, "format", "auto").map_err(|m| throw_js(ctx, m))?;
        cfg.width = get_opt_u32(obj, "width", 0).map_err(|m| throw_js(ctx, m))?;
        cfg.height = get_opt_u32(obj, "height", 0).map_err(|m| throw_js(ctx, m))?;
        cfg.duration_secs =
            get_opt_f64(obj, "durationSecs", 0.0).map_err(|m| throw_js(ctx, m))?;
        cfg.fps = get_opt_f64(obj, "fps", 24.0).map_err(|m| throw_js(ctx, m))?;
        cfg.seed = get_opt_u64(obj, "seed", 0).map_err(|m| throw_js(ctx, m))?;
        cfg.autoplay = get_opt_bool(obj, "autoplay", false).map_err(|m| throw_js(ctx, m))?;
        cfg.looping = get_opt_bool(obj, "looping", false).map_err(|m| throw_js(ctx, m))?;
        cfg.enable_spectrum = get_opt_bool(obj, "enableSpectrum", !fft_slots.is_empty())
            .map_err(|m| throw_js(ctx, m))?;
        cfg.enable_parade = get_opt_bool(obj, "enableParade", parade_slot.is_some())
            .map_err(|m| throw_js(ctx, m))?;
    }
    if force_synthetic {
        cfg.format_hint = "synthetic".to_string();
    }

    let (factory, wakeup) = {
        let guard = st
            .try_borrow()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
        (Arc::clone(&guard.factory), guard.wakeup.clone())
    };
    let mut backend = factory
        .create_player(&cfg)
        .map_err(|e| throw_js(ctx, format!("CodecError: {e}")))?;
    backend.set_wakeup_hook(wakeup);

    let mut managed = ManagedPlayer {
        backend,
        frame_slot,
        fft_slots,
        parade_slot,
        enable_spectrum: cfg.enable_spectrum,
        enable_parade: cfg.enable_parade,
        analyzer: LogSpectrumAnalyzer::new(),
    };

    // Publish initial frame immediately if available (e.g. synthetic poster frame).
    let pub_res: Result<Result<bool, CodecError>, BindingError> =
        eng.with_engine(|e| Ok(managed.publish_step(e, 0.0)));
    match pub_res {
        Ok(Ok(_)) => {}
        Ok(Err(ce)) => return Err(throw_js(ctx, format!("CodecError: {ce}"))),
        Err(be) => return Err(throw_js(ctx, be.to_string())),
    }

    let mut guard = st
        .try_borrow_mut()
        .map_err(|_| throw_js(ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
    let id = guard.allocate_id().map_err(|m| throw_js(ctx, m))?;
    guard.players.insert(id, managed);
    Ok(id)
}

/// Installs the global `__lim_codecs` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<CodecsAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // capabilities() -> CodecBackendCapabilities
    {
        let st = Rc::clone(&store);
        ns.set(
            "capabilities",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let caps = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?
                        .factory
                        .capabilities();
                    caps_to_js(&ctx, &caps)
                },
            )?,
        )?;
    }

    // createPlayer(frameSlot, fftSlots?, paradeSlot?, config?) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createPlayer",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      frame_slot_val: Value<'js>,
                      fft_slots_val: Opt<Value<'js>>,
                      parade_slot_val: Opt<Value<'js>>,
                      config_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    create_player_impl(
                        &ctx,
                        &eng,
                        &st,
                        frame_slot_val,
                        fft_slots_val.0.unwrap_or_else(|| Value::new_undefined(ctx.clone())),
                        parade_slot_val.0.unwrap_or_else(|| Value::new_undefined(ctx.clone())),
                        config_val.0.unwrap_or_else(|| Value::new_undefined(ctx.clone())),
                        false,
                    )
                },
            )?,
        )?;
    }

    // createCinemaPlayer(frameSlot, fftSlots, paradeSlot, config) -> number (explicit synthetic opt-in)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createCinemaPlayer",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      frame_slot_val: Value<'js>,
                      fft_slots_val: Value<'js>,
                      parade_slot_val: Value<'js>,
                      config_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    create_player_impl(
                        &ctx,
                        &eng,
                        &st,
                        frame_slot_val,
                        fft_slots_val,
                        parade_slot_val,
                        config_val,
                        true,
                    )
                },
            )?,
        )?;
    }

    // pushBytes(id, sourceId, Uint8Array | ArrayBuffer) -> consumedBytes
    {
        let st = Rc::clone(&store);
        ns.set(
            "pushBytes",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      source_val: Value<'js>,
                      bytes_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let source_id =
                        parse_u32(&source_val, "sourceId").map_err(|m| throw_js(&ctx, m))?;
                    let bytes = read_bytes(bytes_val).map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    let n = player
                        .backend
                        .push_bytes(source_id, bytes)
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))?;
                    Ok(n as u32)
                },
            )?,
        )?;
    }

    // signalEof(id, sourceId)
    {
        let st = Rc::clone(&store);
        ns.set(
            "signalEof",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      source_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let source_id =
                        parse_u32(&source_val, "sourceId").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player
                        .backend
                        .signal_eof(source_id)
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))?;
                    Ok(())
                },
            )?,
        )?;
    }

    // play(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "play",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player
                        .backend
                        .apply_command(MediaCommand::Play)
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))
                },
            )?,
        )?;
    }

    // pause(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "pause",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player
                        .backend
                        .apply_command(MediaCommand::Pause)
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))
                },
            )?,
        )?;
    }

    // togglePlay(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "togglePlay",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    let cmd = if player.backend.snapshot().playing {
                        MediaCommand::Pause
                    } else {
                        MediaCommand::Play
                    };
                    player
                        .backend
                        .apply_command(cmd)
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))
                },
            )?,
        )?;
    }

    // seek(id, secs, mode?)
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "seek",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      secs_val: Value<'js>,
                      mode_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let secs = require_f64(&secs_val, "secs").map_err(|m| throw_js(&ctx, m))?;
                    let mode = match mode_val.0.and_then(|v| v.as_string().and_then(|s| s.to_string().ok())) {
                        Some(s) if s == "keyframe" => SeekMode::NearestKeyframe,
                        _ => SeekMode::Exact,
                    };
                    let position = MediaTime::from_secs_f64(secs, CLOCK_TIMESCALE)
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player
                        .backend
                        .apply_command(MediaCommand::Seek { position, mode })
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))?;
                    let pub_res: Result<Result<bool, CodecError>, BindingError> =
                        eng.with_engine(|e| Ok(player.publish_step(e, 0.0)));
                    match pub_res {
                        Ok(Ok(_)) => Ok(()),
                        Ok(Err(ce)) => Err(throw_js(&ctx, format!("CodecError: {ce}"))),
                        Err(be) => Err(throw_js(&ctx, be.to_string())),
                    }
                },
            )?,
        )?;
    }

    // setRate(id, rate)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setRate",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      rate_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let rate = require_f64(&rate_val, "rate").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player
                        .backend
                        .apply_command(MediaCommand::SetRate(rate))
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))
                },
            )?,
        )?;
    }

    // setVolume(id, volume)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setVolume",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      vol_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let vol = require_f64(&vol_val, "volume").map_err(|m| throw_js(&ctx, m))? as f32;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player
                        .backend
                        .apply_command(MediaCommand::SetVolume(vol))
                        .map_err(|e| throw_js(&ctx, format!("CodecError: {e}")))
                },
            )?,
        )?;
    }

    // setAnalysisEnabled(id, spectrum, parade)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setAnalysisEnabled",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      spec_val: Value<'js>,
                      parade_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    player.enable_spectrum = spec_val.as_bool().unwrap_or(false);
                    player.enable_parade = parade_val.as_bool().unwrap_or(false);
                    Ok(())
                },
            )?,
        )?;
    }

    // state(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "state",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let player = guard.players.get(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                    })?;
                    let snap = player.backend.snapshot();
                    let obj = Object::new(ctx.clone())?;
                    obj.set("state", state_str(snap.state))?;
                    obj.set("playing", snap.playing)?;
                    obj.set("timeSecs", snap.time_secs)?;
                    obj.set("durationSecs", snap.duration_secs)?;
                    obj.set("rate", snap.rate)?;
                    obj.set("volume", f64::from(snap.volume))?;
                    obj.set("streamEpoch", snap.stream_epoch as f64)?;
                    obj.set("videoWidth", snap.video_size[0])?;
                    obj.set("videoHeight", snap.video_size[1])?;
                    obj.set("hardwareAccelerated", snap.hardware_accelerated)?;
                    Ok(obj)
                },
            )?,
        )?;
    }

    // pollEvents(id, maxEvents?) -> MediaEvent[]
    {
        let st = Rc::clone(&store);
        ns.set(
            "pollEvents",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      max_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let max = max_val
                        .0
                        .and_then(|v| v.as_int())
                        .filter(|&n| n > 0)
                        .unwrap_or(32) as usize;
                    let evs = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                        let player = guard.players.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown media player id {id}"))
                        })?;
                        player.backend.poll_events(max)
                    };
                    let arr = Array::new(ctx.clone())?;
                    for (i, ev) in evs.into_iter().enumerate() {
                        arr.set(i, event_to_js(&ctx, ev)?)?;
                    }
                    Ok(arr)
                },
            )?,
        )?;
    }

    // destroy(id)
    {
        let st = store;
        ns.set(
            "destroy",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: CodecsAdapterStore"))?;
                    let Some(mut player) = guard.players.remove(&id) else {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown media player id {id}"),
                        ));
                    };
                    let _ = player.backend.apply_command(MediaCommand::Close);
                    Ok(())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_codecs", ns)?;
    Ok(())
}
