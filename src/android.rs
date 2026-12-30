//! Android GLThread JNI host built strictly on `lim_host::android::AndroidAppDriver`
//! and `lim_codecs_android::AndroidGlTextureImporter` (Route B).
//!
//! Zero synchronous GL -> UI JNI callbacks: all outbound UI/Media3/MBX/SAF operations
//! drain at the end of a frame/event as a single `LimHostBridge.postCommands(json, blobs)` call,
//! and all inbound UI/Media3/IME/SAF events arrive asynchronously via `GLSurfaceView.queueEvent()`.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, ensure};
#[cfg(feature = "fixtures")]
use jni::sys::jstring;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteArray, JClass, JFloatArray, JObject, JString, JValue},
    sys::{jboolean, jdouble, jfloat, jint, jlong},
};
use lim_clipboard::set_native_clipboard_bridge;
use lim_codecs_android::{
    AndroidGlTextureImporter, GL_RGBA8, GL_TEXTURE_2D, IDENTITY_TRANSFORM_MATRIX,
};
use lim_host::{
    Brightness, HostEvent, Insets, PlatformSettings, ViewMetrics, android::AndroidAppDriver,
};
use lim_input::{
    KeyEvent, KeyPhase, LogicalKey, Modifiers, PhysicalKey, PointerData, PointerKind, PointerPhase,
    PointerSignal, ScrollUnit, android_bridge::android_keycode_to_key_event, pointer_buttons,
};
use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk};
use miaobb_native_host::{HostConfig, NativeHost};
use serde_json::{Value, json};

use crate::{
    app::{App, LaunchOptions, MiaoBiliHostApp, vendor_keys},
    image_view::ImageRole,
    images::AvifDecoder,
    platform::{
        AndroidBridgePlatform, AndroidMediaSnapshot, InstallApkStatus, PlatformCommand,
        PlatformEvent,
    },
    updater::BuildInfo,
};
use miaobb_native_core::infrastructure::image_variants::ImageTier;

#[path = "android_documents.rs"]
pub(crate) mod documents;
#[cfg(feature = "fixtures")]
#[path = "android_inspect.rs"]
mod inspect;

pub async fn new_host(config: HostConfig) -> Result<crate::model::Host> {
    #[cfg(feature = "fixtures")]
    if config.source_mode.as_deref() == Some("fixture") {
        use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;

        let store = SqliteUserDataStore::open(&config.data_dir.join("user-data-fixtures.sqlite3"))?;
        let source = miaobb_native_host::fixture::source_at(&config.data_dir);
        return Ok(NativeHost::with_parts(config, store, source).await?);
    }
    Ok(NativeHost::new(config).await?)
}

#[derive(Clone, Copy, PartialEq)]
struct WindowSnapshot {
    density: f32,
    back: bool,
    hand: bool,
    fullscreen: bool,
    keep_screen_on: bool,
    in_stage: bool,
    auto_rotate_fullscreen: bool,
    portrait_video: bool,
    screen_locked: bool,
    light_status_bar: bool,
    light_nav_bar: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct EditorSnapshot {
    id: u64,
    bounds: [f32; 4],
    top: f32,
    alpha: f32,
    size: f32,
    ink: i32,
    muted: i32,
    active: bool,
    search: bool,
    multiline: bool,
    comment: bool,
    grid: bool,
    sending: bool,
    hint: &'static str,
}

#[derive(Clone, PartialEq)]
struct SessionClock {
    at: Instant,
    title: String,
    artist: String,
    cover: String,
    position: u64,
    duration: u64,
    speed: f32,
    playing: bool,
    loading: bool,
    live: bool,
    can_prev: bool,
    can_next: bool,
}

impl SessionClock {
    fn current(&self, next: &Self) -> bool {
        if self.playing != next.playing
            || self.loading != next.loading
            || self.duration != next.duration
            || (self.speed - next.speed).abs() > 1e-4
            || self.live != next.live
            || self.can_prev != next.can_prev
            || self.can_next != next.can_next
            || self.title != next.title
            || self.artist != next.artist
            || self.cover != next.cover
        {
            return false;
        }
        let elapsed = next.at.saturating_duration_since(self.at).as_millis() as u64;
        if !self.playing {
            return self.position == next.position && elapsed < 2_000;
        }
        if self.loading {
            return elapsed < 500 && next.position.abs_diff(self.position) < 500;
        }
        let expected = self
            .position
            .saturating_add((elapsed as f32 * self.speed) as u64);
        elapsed < 1_000 && next.position.abs_diff(expected) < 250
    }
}

struct AndroidHostState {
    driver: AndroidAppDriver<MiaoBiliHostApp>,
    gl_importer: AndroidGlTextureImporter,
    bridge: GlobalRef,
    vm: Arc<JavaVM>,
    trace_frames: bool,
    vsync_base_ns: Option<i64>,
    last_clock_ns: u64,
    last_video_gen: i32,
    last_window: Option<WindowSnapshot>,
    last_editor: Option<EditorSnapshot>,
    last_session: Option<SessionClock>,
    last_artwork_cover: String,
    artwork_sent: bool,
    pending_extensions_state: Option<Value>,
}

impl AndroidHostState {
    fn monotonic_ns(&mut self, raw_ns: i64) -> u64 {
        let base = *self.vsync_base_ns.get_or_insert(raw_ns);
        let delta = raw_ns.wrapping_sub(base).max(0) as u64;
        let next = delta.saturating_add(1);
        self.last_clock_ns = self.last_clock_ns.max(next);
        self.last_clock_ns
    }

    fn install_wakeup_hook(&mut self) {
        let vm = Arc::clone(&self.vm);
        let bridge = self.bridge.clone();
        self.driver
            .driver_mut()
            .set_wakeup_signal_hook(Some(Arc::new(move || {
                if let Ok(mut env) = vm.attach_current_thread_as_daemon()
                    && env
                        .call_method(bridge.as_obj(), "wakeFromWorker", "()V", &[])
                        .is_err()
                {
                    let _ = env.exception_clear();
                }
            })));
    }
}

impl Drop for AndroidHostState {
    fn drop(&mut self) {
        // Ensure DirectContext is abandoned BEFORE dropping gl_importer's Skia GPU staging_surface.
        self.driver.gl_host_mut().abandon_gpu_resources();
        self.gl_importer.on_gpu_context_lost();
    }
}

thread_local! {
    static HOST: RefCell<Option<AndroidHostState>> = const { RefCell::new(None) };
}

fn entry<T: Default>(mut env: JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Result<T>) -> T {
    let message = match catch_unwind(AssertUnwindSafe(|| f(&mut env))) {
        Ok(Ok(value)) => return value,
        Ok(Err(error)) => format!("{error:#}"),
        Err(panic) => {
            let detail = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("unknown failure");
            format!("LIM native callback panicked: {detail}")
        }
    };
    if !env.exception_check().unwrap_or(true) {
        let _ = env.throw_new("java/lang/IllegalStateException", message);
    }
    T::default()
}

fn with_host<T>(f: impl FnOnce(&mut AndroidHostState) -> Result<T>) -> Result<T> {
    HOST.with_borrow_mut(|slot| {
        let state = slot
            .as_mut()
            .context("LIM Android host is not initialized")?;
        f(state)
    })
}

fn jstring_opt(env: &mut JNIEnv, value: &JString) -> Result<Option<String>> {
    if value.is_null() {
        Ok(None)
    } else {
        Ok(Some(String::from(env.get_string(value)?)))
    }
}

fn editor_frame(engine: &mut UiEngine, app: &mut App) -> Result<Option<EditorSnapshot>> {
    let Some((node, size, ink, muted, hint)) = app.scene.field else {
        app.close_input_session();
        return Ok(None);
    };
    let mut rect = app
        .scene
        .bounds(engine, node)
        .context("input node is no longer mounted")?;
    let (id, search, multiline) = app.input_connection()?;
    let size_on_page = engine.layout(node)?.size;
    rect = sk::Rect::from_xywh(
        if search {
            rect.left
        } else {
            rect.center_x() - size_on_page.width * 0.5
        },
        rect.center_y() - size_on_page.height * 0.5,
        size_on_page.width,
        size_on_page.height,
    );
    let argb = |c: sk::Color| i32::from_be_bytes([c.a(), c.r(), c.g(), c.b()]);
    Ok(Some(EditorSnapshot {
        id,
        bounds: [rect.left, rect.top, rect.width(), rect.height()],
        top: if search {
            app.retained.map_or(0., |(_, top)| top)
        } else {
            0.
        },
        size,
        alpha: if search && app.previous.is_some() {
            app.search_flight.as_ref().map_or(1., |f| f.text_alpha())
        } else {
            1.
        },
        ink: argb(ink),
        muted: argb(muted),
        active: app.wants_text(),
        search,
        multiline,
        comment: app.discussion.composer.is_some(),
        grid: app.discussion.grid,
        sending: app.discussion.sending,
        hint,
    }))
}

fn encode_artwork_256(image: &sk::Image) -> Option<Vec<u8>> {
    let mut surface = sk::surfaces::raster_n32_premul((256, 256))?;
    let canvas = surface.canvas();
    let (w, h) = (256.0_f32, 256.0_f32);
    let scale = (w / image.width().max(1) as f32).max(h / image.height().max(1) as f32);
    let (iw, ih) = (image.width() as f32 * scale, image.height() as f32 * scale);
    let dst = sk::Rect::from_xywh((w - iw) * 0.5, (h - ih) * 0.5, iw, ih);
    canvas.draw_image_rect_with_sampling_options(
        image,
        None,
        dst,
        sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
        &sk::Paint::default(),
    );
    surface
        .image_snapshot()
        .encode(None, sk::EncodedImageFormat::PNG, 100)
        .map(|d| d.as_bytes().to_vec())
}

fn collect_presentation_and_session(
    state: &mut AndroidHostState,
    after_paint: bool,
    force_session: bool,
    out: &mut Vec<PlatformCommand>,
) -> Result<()> {
    let (engine, host_app) = state.driver.driver_mut().engine_and_app_mut();
    let Some(app) = host_app.app_mut() else {
        return Ok(());
    };

    if !after_paint {
        // Hide the Android native LimEditText immediately on input/back that
        // leaves the search route (e.g. tapping search close `×`) BEFORE the
        // next GL frame swaps, preventing 1-frame ghost placeholder text over home.
        if state.last_editor.is_some_and(|e| e.id != 0 && e.search)
            && (app.screen.route.name != "search" || app.modal.is_some())
        {
            state.last_editor = Some(EditorSnapshot::default());
            out.push(PlatformCommand::PositionEditor {
                id: 0,
                initial: None,
                hint: None,
                bounds: [0.; 4],
                top: 0.,
                alpha: 0.,
                size: 0.,
                ink: 0,
                muted: 0,
                active: false,
                search: false,
                multiline: false,
                comment: false,
                grid: false,
                sending: false,
                caret: 0,
            });
        }
    }

    if after_paint {
        let status = &app.player.status;
        let dark = app
            .retained
            .map_or(app.override_dark || app.system_dark, |(p, _)| p.dark);
        let route_name = app.screen.route.name;
        let is_lightbox = route_name == "image";
        let in_stage = app.in_stage();
        let phone_stage = !app.fullscreen()
            && app.w <= crate::chrome::NARROW
            && ((matches!(route_name, "detail" | "player")
                && (app.loading
                    || app.media.playing()
                    || app
                        .screen
                        .page
                        .blocks
                        .iter()
                        .any(|b| matches!(b, crate::model::Block::Hero(_)))))
                || (route_name == "live" && !app.screen.route.params["roomId"].is_null()));
        let portrait_video = app.portrait_video();
        let auto_rotate_fullscreen = in_stage
            && app.media.playing()
            && app.settings["autoRotateFullscreen"] != false
            && !status.audio_only
            && !app.media.locked
            && !portrait_video
            && app.modal.is_none()
            && !app.editor.active;
        let window = WindowSnapshot {
            density: app.dpr,
            back: app.can_back(),
            hand: app.pointer_active(),
            fullscreen: app.fullscreen(),
            keep_screen_on: in_stage
                && app.media.playing()
                && !status.audio_only
                && !status.paused
                && !status.ended
                && status.error.is_none(),
            in_stage,
            auto_rotate_fullscreen,
            portrait_video,
            screen_locked: app.media.locked,
            light_status_bar: !dark && !is_lightbox && !phone_stage,
            light_nav_bar: !dark && !is_lightbox,
        };
        let prev_window = state.last_window.replace(window);
        // Only emit "present" when window-level attributes actually changed; ignore per-frame
        // video rect interpolation during 320ms fullscreen/cover transitions.
        if prev_window.is_none_or(|prev| {
            prev.back != window.back
                || prev.hand != window.hand
                || prev.fullscreen != window.fullscreen
                || prev.keep_screen_on != window.keep_screen_on
                || prev.in_stage != window.in_stage
                || prev.auto_rotate_fullscreen != window.auto_rotate_fullscreen
                || prev.portrait_video != window.portrait_video
                || prev.screen_locked != window.screen_locked
                || prev.light_status_bar != window.light_status_bar
                || prev.light_nav_bar != window.light_nav_bar
        }) {
            out.push(PlatformCommand::PresentWindow {
                video_rect: app.video_rect().unwrap_or_default(),
                back: window.back,
                hand: window.hand,
                fullscreen: window.fullscreen,
                keep_screen_on: window.keep_screen_on,
                in_stage: window.in_stage,
                auto_rotate_fullscreen: window.auto_rotate_fullscreen,
                portrait_video: window.portrait_video,
                screen_locked: window.screen_locked,
                light_status_bar: window.light_status_bar,
                light_nav_bar: window.light_nav_bar,
            });
        }

        let field = editor_frame(engine, app)?;
        let prev_editor = state.last_editor.replace(field.unwrap_or_default());
        let prev_active = prev_editor.filter(|e| e.id != 0);
        let rescale = prev_window.is_some_and(|w| (w.density - window.density).abs() > 1e-4);
        let created = field.map(|f| f.id) != prev_active.map(|f| f.id);
        let caret = if field.is_some_and(|f| f.comment) && created {
            app.editor
                .text
                .get(..app.editor.cursor)
                .unwrap_or(&app.editor.text)
                .encode_utf16()
                .count() as i32
        } else {
            0
        };

        // Strictly emit PositionEditor BEFORE DecorateComment so HostCommandDispatcher creates or
        // rescales the matching LimEditText before attaching comment emote ImageSpans.
        if prev_active != field || (rescale && field.is_some()) {
            let f = field.unwrap_or_default();
            let (initial, hint) = if field.is_some() && created {
                (Some(app.editor.text.clone()), Some(f.hint.to_owned()))
            } else {
                (None, None)
            };
            out.push(PlatformCommand::PositionEditor {
                id: f.id,
                initial,
                hint,
                bounds: f.bounds,
                top: f.top,
                alpha: f.alpha,
                size: f.size,
                ink: f.ink,
                muted: f.muted,
                active: f.active,
                search: f.search,
                multiline: f.multiline,
                comment: f.comment,
                grid: f.grid,
                sending: f.sending,
                caret,
            });
        }

        if let Some(f) = field
            && f.comment
        {
            if created || rescale {
                app.discussion.emotes.decorated.clear();
            }
            for (token, item) in &app.discussion.emotes.used {
                if app.discussion.emotes.decorated.contains(token)
                    || !app.editor.text.contains(token)
                {
                    continue;
                }
                let Some(url) = item["url"].as_str() else {
                    continue;
                };
                if let Some(image) =
                    app.images
                        .request_for_role(url, ImageRole::Emote, ImageTier::Small)
                    && let Some(data) = image.encode(None, sk::EncodedImageFormat::PNG, 100)
                {
                    out.push(PlatformCommand::DecorateComment {
                        id: f.id,
                        token: token.clone(),
                        png_bytes: data.as_bytes().to_vec(),
                    });
                    app.discussion.emotes.decorated.insert(token.clone());
                }
            }
        }
    }

    // MediaSession + Artwork synchronization.
    let attached = app.media.playing();
    let starting = app.media.transition.is_some();
    if !attached {
        if state.last_session.take().is_some() {
            out.push(PlatformCommand::MediaSessionStopped);
            state.last_artwork_cover.clear();
            state.artwork_sent = false;
        }
        return Ok(());
    }

    if force_session || !starting || state.last_session.is_some() {
        let s = &app.player.status;
        let queue = app.queue.player_ui();
        let clock = SessionClock {
            at: Instant::now(),
            title: app.media.title.clone(),
            artist: queue["authorName"].as_str().unwrap_or_default().to_owned(),
            cover: app.media.cover.clone(),
            position: s.position_ms,
            duration: s.duration_ms,
            speed: s.speed as f32,
            playing: !s.paused && !s.ended && s.error.is_none(),
            loading: s.loading,
            live: s.live,
            can_prev: queue["canPrev"].as_bool().unwrap_or(false),
            can_next: queue["canNext"].as_bool().unwrap_or(false),
        };
        if force_session
            || state
                .last_session
                .as_ref()
                .is_none_or(|old| !old.current(&clock))
        {
            out.push(PlatformCommand::MediaSessionState {
                title: clock.title.clone(),
                artist: clock.artist.clone(),
                cover_url: clock.cover.clone(),
                position_ms: clock.position.min(i64::MAX as u64) as i64,
                duration_ms: clock.duration.min(i64::MAX as u64) as i64,
                speed: clock.speed,
                playing: clock.playing,
                loading: clock.loading,
                live: clock.live,
                can_prev: clock.can_prev,
                can_next: clock.can_next,
            });
            state.last_session = Some(clock);
        }

        if app.media.cover != state.last_artwork_cover {
            state.last_artwork_cover.clone_from(&app.media.cover);
            state.artwork_sent = false;
        }
        if !state.artwork_sent
            && !state.last_artwork_cover.is_empty()
            && let Some(cover) = app.images.request_for_role(
                &state.last_artwork_cover,
                ImageRole::Artwork,
                ImageTier::Medium,
            )
            && let Some(png_bytes) = encode_artwork_256(&cover)
        {
            out.push(PlatformCommand::MediaArtwork {
                cover_url: state.last_artwork_cover.clone(),
                png_bytes,
            });
            state.artwork_sent = true;
        }
    }

    Ok(())
}

fn serialize_commands(commands: Vec<PlatformCommand>) -> (String, Vec<Vec<u8>>) {
    let mut items = Vec::with_capacity(commands.len());
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    for cmd in commands {
        let obj = match cmd {
            PlatformCommand::PresentWindow {
                video_rect,
                back,
                hand,
                fullscreen,
                keep_screen_on,
                in_stage,
                auto_rotate_fullscreen,
                portrait_video,
                screen_locked,
                light_status_bar,
                light_nav_bar,
            } => json!({
                "op": "present",
                "rect": video_rect,
                "back": back,
                "hand": hand,
                "fullscreen": fullscreen,
                "keepScreenOn": keep_screen_on,
                "inStage": in_stage,
                "autoRotateFullscreen": auto_rotate_fullscreen,
                "portraitVideo": portrait_video,
                "screenLocked": screen_locked,
                "lightStatusBar": light_status_bar,
                "lightNavBar": light_nav_bar,
            }),
            PlatformCommand::PositionEditor {
                id,
                initial,
                hint,
                bounds,
                top,
                alpha,
                size,
                ink,
                muted,
                active,
                search,
                multiline,
                comment,
                grid,
                sending,
                caret,
            } => json!({
                "op": "editor",
                "id": id,
                "initial": initial,
                "hint": hint,
                "bounds": bounds,
                "top": top,
                "alpha": alpha,
                "size": size,
                "ink": ink,
                "muted": muted,
                "active": active,
                "search": search,
                "multiline": multiline,
                "comment": comment,
                "grid": grid,
                "sending": sending,
                "caret": caret,
            }),
            PlatformCommand::CorrectEditor {
                id,
                revision,
                text,
                base,
                extent,
                comp_start,
                comp_end,
            } => json!({
                "op": "correctEditor",
                "id": id,
                "revision": revision,
                "text": text,
                "base": base,
                "extent": extent,
                "compStart": comp_start,
                "compEnd": comp_end,
            }),
            PlatformCommand::DecorateComment {
                id,
                token,
                png_bytes,
            } => {
                let idx = blobs.len();
                blobs.push(png_bytes);
                json!({
                    "op": "decorateComment",
                    "id": id,
                    "token": token,
                    "blob": idx,
                })
            }
            PlatformCommand::MediaOpen {
                epoch,
                video_url,
                audio_url,
                hls,
                start_ms,
                paused,
                volume,
                speed,
                audio_only,
                live,
            } => json!({
                "op": "mediaOpen",
                "epoch": epoch,
                "video": video_url,
                "audio": audio_url,
                "hls": hls,
                "startMs": start_ms,
                "paused": paused,
                "volume": volume,
                "speed": speed,
                "audioOnly": audio_only,
                "live": live,
            }),
            PlatformCommand::MediaStop { epoch } => json!({
                "op": "mediaStop",
                "epoch": epoch,
            }),
            PlatformCommand::MediaSetPaused { epoch, paused } => json!({
                "op": "mediaPaused",
                "epoch": epoch,
                "paused": paused,
            }),
            PlatformCommand::MediaSeek { epoch, position_ms } => json!({
                "op": "mediaSeek",
                "epoch": epoch,
                "positionMs": position_ms,
            }),
            PlatformCommand::MediaSetVolume { epoch, volume } => json!({
                "op": "mediaVolume",
                "epoch": epoch,
                "volume": volume,
            }),
            PlatformCommand::MediaSetSpeed { epoch, speed } => json!({
                "op": "mediaSpeed",
                "epoch": epoch,
                "speed": speed,
            }),
            PlatformCommand::MediaSetAudioOnly { epoch, audio_only } => json!({
                "op": "mediaAudioOnly",
                "epoch": epoch,
                "audioOnly": audio_only,
            }),
            PlatformCommand::MediaTraceResolve {
                queue,
                settings,
                history,
                resolve,
                poll,
            } => json!({
                "op": "mediaTraceResolve",
                "queue": queue,
                "settings": settings,
                "history": history,
                "resolve": resolve,
                "poll": poll,
            }),
            PlatformCommand::MediaSessionState {
                title,
                artist,
                cover_url,
                position_ms,
                duration_ms,
                speed,
                playing,
                loading,
                live,
                can_prev,
                can_next,
            } => json!({
                "op": "mediaSession",
                "title": title,
                "artist": artist,
                "cover": cover_url,
                "positionMs": position_ms,
                "durationMs": duration_ms,
                "speed": speed,
                "playing": playing,
                "loading": loading,
                "live": live,
                "canPrev": can_prev,
                "canNext": can_next,
            }),
            PlatformCommand::MediaSessionStopped => json!({
                "op": "mediaStopped",
            }),
            PlatformCommand::MediaArtwork {
                cover_url,
                png_bytes,
            } => {
                let idx = blobs.len();
                blobs.push(png_bytes);
                json!({
                    "op": "mediaArtwork",
                    "cover": cover_url,
                    "blob": idx,
                })
            }
            PlatformCommand::CopyText(text) => json!({
                "op": "copyText",
                "text": text,
            }),
            PlatformCommand::OpenExternalUrl(url) => json!({
                "op": "openUrl",
                "url": url,
            }),
            PlatformCommand::OpenDocument { request_id, kind } => json!({
                "op": "docOpen",
                "id": request_id,
                "kind": kind,
            }),
            PlatformCommand::SaveDocument {
                request_id,
                source_path,
                display_name,
            } => json!({
                "op": "docSave",
                "id": request_id,
                "path": source_path.to_string_lossy(),
                "name": display_name,
            }),
            PlatformCommand::InstallApk {
                request_id,
                apk_path,
            } => json!({
                "op": "installApk",
                "id": request_id,
                "path": apk_path.to_string_lossy(),
            }),
            PlatformCommand::ExtensionCommand {
                seq,
                method,
                payload,
            } => json!({
                "op": "extCmd",
                "seq": seq,
                "method": method,
                "payload": payload,
            }),
        };
        items.push(obj);
    }
    (Value::Array(items).to_string(), blobs)
}

fn flush_commands(
    env: &mut JNIEnv,
    state: &mut AndroidHostState,
    after_paint: bool,
    force_session: bool,
) -> Result<()> {
    let mut commands = state
        .driver
        .driver_mut()
        .app_mut()
        .drain_platform_commands();
    collect_presentation_and_session(state, after_paint, force_session, &mut commands)?;
    if commands.is_empty() {
        return Ok(());
    }
    let (json_str, blobs) = serialize_commands(commands);
    let bridge = state.bridge.clone();
    let frame_cap = 16i32.saturating_add((blobs.len() as i32).saturating_mul(2));
    env.with_local_frame(frame_cap, |env| -> jni::errors::Result<()> {
        let byte_array_class = env.find_class("[B")?;
        let blobs_array =
            env.new_object_array(blobs.len() as i32, byte_array_class, JObject::null())?;
        for (idx, bytes) in blobs.iter().enumerate() {
            let arr = env.byte_array_from_slice(bytes)?;
            env.set_object_array_element(&blobs_array, idx as i32, arr)?;
        }
        let jjson = env.new_string(&json_str)?;
        env.call_method(
            bridge.as_obj(),
            "postCommands",
            "(Ljava/lang/String;[[B)V",
            &[JValue::Object(&jjson), JValue::Object(&blobs_array)],
        )?;
        Ok(())
    })
    .map_err(|e| anyhow!("LimHostBridge.postCommands failed: {e}"))
}

fn pack_status(state: &AndroidHostState) -> jlong {
    let driver = state.driver.driver();
    if !driver.is_initialized() {
        return 0;
    }
    let hint = state.driver.schedule_hint();
    let host_app = driver.app();
    let surface_attached = driver.active_token().is_some();
    let needs_redraw = surface_attached && (hint.continuous_redraw || hint.has_ready_work);
    let owns_back = driver.owns_back_navigation();
    let wants_text = host_app.wants_text();
    let fullscreen = host_app.fullscreen();
    let playing = host_app.playing();

    let mut bits: u64 = 0;
    if needs_redraw {
        bits |= 1 << 0;
    }
    if owns_back {
        bits |= 1 << 1;
    }
    if wants_text {
        bits |= 1 << 2;
    }
    if fullscreen {
        bits |= 1 << 3;
    }
    if playing {
        bits |= 1 << 4;
    }

    let wakeup_delay_ms = if surface_attached {
        // When a redraw is already requested, VsyncClock / requestRender drives the next frame;
        // do not also schedule a 0ms Handler wakeup timer.
        if needs_redraw {
            None
        } else {
            state.driver.next_wakeup_delay_ms()
        }
    } else if playing {
        // Background audio mode: keep advancing queue, sleep timer, history & MediaSession
        // at a calm cadence with zero GPU wakeups and zero 0ms spin.
        let base_ms = host_app.app().map_or(500u64, |app| {
            let s = &app.player.status;
            if s.loading {
                250
            } else if s.paused && !s.ended {
                1_000
            } else {
                500
            }
        });
        let deadline_ms = host_app
            .app()
            .and_then(App::next_deadline)
            .map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u64);
        let delay = deadline_ms.map_or(base_ms, |d| d.min(base_ms)).max(50);
        Some(delay)
    } else {
        None
    };

    if let Some(delay_ms) = wakeup_delay_ms {
        let encoded = delay_ms.saturating_add(1).min(0x7FFF_FFFF_FFFF);
        bits |= encoded << 16;
    }
    bits as jlong
}

fn modifiers_from_mask(mask: jint) -> Modifiers {
    let mut bits = 0u8;
    if (mask & (1 << 0)) != 0 {
        bits |= Modifiers::SHIFT.bits();
    }
    if (mask & (1 << 1)) != 0 {
        bits |= Modifiers::CONTROL.bits();
    }
    if (mask & (1 << 2)) != 0 {
        bits |= Modifiers::ALT.bits();
    }
    if (mask & (1 << 3)) != 0 {
        bits |= Modifiers::META.bits();
    }
    Modifiers::from_bits_truncate(bits)
}

fn key_event_from_android(
    key_code: jint,
    action: jint,
    modifiers_mask: jint,
    unicode_char: jint,
    timestamp_ns: u64,
) -> Option<KeyEvent> {
    let phase = match action {
        0 => KeyPhase::Down,
        1 => KeyPhase::Up,
        2 => KeyPhase::Repeat,
        _ => return None,
    };
    let modifiers = modifiers_from_mask(modifiers_mask);
    let unicode = if unicode_char > 0 {
        char::from_u32(unicode_char as u32).filter(|ch| !ch.is_control())
    } else {
        None
    };
    let (physical, logical) = match key_code {
        4 => (
            PhysicalKey::from_android_unknown(4),
            vendor_keys::BROWSER_BACK,
        ),
        23 => (PhysicalKey::ENTER, LogicalKey::ENTER),
        84 => (
            PhysicalKey::from_android_unknown(84),
            vendor_keys::BROWSER_SEARCH,
        ),
        285 => (
            PhysicalKey::from_android_unknown(285),
            vendor_keys::BROWSER_REFRESH,
        ),
        other => {
            let mut ev = android_keycode_to_key_event(
                other,
                unicode_char,
                0,
                if phase == KeyPhase::Up { 1 } else { 0 },
                i32::from(phase == KeyPhase::Repeat),
                timestamp_ns,
            )?;
            ev.modifiers = modifiers;
            if unicode.is_none() {
                if (29..=54).contains(&other) {
                    // Ensure Ctrl+A / Ctrl+F / Ctrl+R work even when Android reports unicodeChar == 0.
                    let ch = (b'a' + (other - 29) as u8) as char;
                    ev.logical = LogicalKey::from_char(ch);
                } else if (7..=16).contains(&other) {
                    let ch = (b'0' + (other - 7) as u8) as char;
                    ev.logical = LogicalKey::from_char(ch);
                }
            }
            return Some(ev);
        }
    };
    let text = if phase == KeyPhase::Up {
        None
    } else {
        unicode.map(|ch| ch.to_string())
    };
    Some(KeyEvent {
        timestamp_ns,
        device: 0,
        physical,
        logical,
        phase,
        modifiers,
        text,
        synthesized: false,
    })
}

fn build_android_avif_decoder(env: &mut JNIEnv, vm: &Arc<JavaVM>) -> Option<AvifDecoder> {
    let class = env.find_class("com/miaobili/lim/LimImageDecoder").ok()?;
    let supported = env
        .call_static_method(&class, "supportsAvif", "()Z", &[])
        .ok()
        .and_then(|v| v.z().ok())
        .unwrap_or(false);
    if !supported {
        return None;
    }
    let class_ref = env.new_global_ref(class).ok()?;
    let vm = Arc::clone(vm);
    Some(AvifDecoder::new(move |bytes, max_edge| {
        let mut env = vm
            .attach_current_thread_as_daemon()
            .map_err(|e| anyhow!("attach JVM for AVIF decode failed: {e}"))?;
        let packed = env.with_local_frame(16, |env| -> Result<Vec<u8>> {
            let input = env
                .byte_array_from_slice(bytes)
                .map_err(|e| anyhow!("JNI byte array alloc failed: {e}"))?;
            let jclass: &JClass = class_ref.as_obj().into();
            let res = env
                .call_static_method(
                    jclass,
                    "decodeAvif",
                    "([BI)[B",
                    &[JValue::Object(&input), JValue::Int(max_edge as jint)],
                )
                .map_err(|e| {
                    let _ = env.exception_clear();
                    anyhow!("LimImageDecoder.decodeAvif failed: {e}")
                })?
                .l()
                .map_err(|e| anyhow!("LimImageDecoder.decodeAvif returned non-object: {e}"))?;
            ensure!(!res.is_null(), "LimImageDecoder.decodeAvif returned null");
            let out_arr = JByteArray::from(res);
            env.convert_byte_array(out_arr)
                .map_err(|e| anyhow!("convert AVIF RGBA array failed: {e}"))
        })?;
        ensure!(packed.len() > 8, "truncated AVIF pixel payload");
        let width = u32::from_be_bytes([packed[0], packed[1], packed[2], packed[3]]);
        let height = u32::from_be_bytes([packed[4], packed[5], packed[6], packed[7]]);
        let rgba = &packed[8..];
        Ok(lim_image::image_from_rgba8888(width, height, true, rgba)?)
    }))
}

// --- 1. 生命周期与表面 ---

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeInit(
    env: JNIEnv,
    _: JClass,
    data_dir: JString,
    fixtures: jboolean,
    trace_frames: jboolean,
    package_name: JString,
    version_name: JString,
    version_code: jlong,
    debuggable: jboolean,
    bridge: JObject,
) {
    entry(env, |env| {
        let want_fixtures = fixtures != 0;
        ensure!(
            want_fixtures == cfg!(feature = "fixtures"),
            "Native build variant mismatch"
        );
        let dir = PathBuf::from(String::from(env.get_string(&data_dir)?));
        let pkg = jstring_opt(env, &package_name)?.unwrap_or_default();
        let ver_name = jstring_opt(env, &version_name)?.unwrap_or_default();
        let ver_code = version_code.max(0) as u64;
        let is_debuggable = debuggable != 0;
        ensure!(!bridge.is_null(), "LimHostBridge must not be null");
        let vm = Arc::new(env.get_java_vm()?);
        let bridge_ref = env.new_global_ref(&bridge)?;
        let avif_decoder = build_android_avif_decoder(env, &vm);

        // Drop any prior state cleanly before re-initializing.
        // Abandon DirectContext BEFORE dropping gl_importer's Skia GPU staging_surface.
        if let Some(mut old) = HOST.take() {
            old.driver.destroy(false);
            old.gl_importer.on_gpu_context_lost();
        }
        set_native_clipboard_bridge(None);

        let options = LaunchOptions {
            data_dir: dir,
            fixture: want_fixtures,
            coarse: true,
            reduced_motion: false,
            force_dark: false,
            initial_route: None,
            import_mbx: None,
            raster_color_type: None,
            renderer_is_gpu: true,
            avif_decoder,
            build_info: BuildInfo::android(&pkg, &ver_name, ver_code, is_debuggable),
        };
        let host_app = MiaoBiliHostApp::new(options, Box::new(AndroidBridgePlatform::new()));
        // use_offscreen_fallback = false avoids GLSurfaceView unconditional eglSwapBuffers()
        // presenting stale swapchain buffers when FramePump skips an empty damage frame.
        let driver = AndroidAppDriver::new(ViewportId(0), false, host_app);

        HOST.set(Some(AndroidHostState {
            driver,
            gl_importer: AndroidGlTextureImporter::new(),
            bridge: bridge_ref,
            vm,
            trace_frames: trace_frames != 0,
            vsync_base_ns: None,
            last_clock_ns: 0,
            last_video_gen: 0,
            last_window: None,
            last_editor: None,
            last_session: None,
            last_artwork_cover: String::new(),
            artwork_sent: false,
            pending_extensions_state: None,
        }));
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeSurfaceCreated(
    env: JNIEnv,
    _: JClass,
) {
    entry(env, |_| {
        with_host(|state| {
            // Abandon old DirectContext BEFORE dropping gl_importer's Skia GPU staging_surface
            // so zero GLES destructors run against a newly created EGLContext.
            state.last_video_gen = 0;
            if state.driver.driver().is_initialized() {
                state.driver.on_gpu_context_lost()?;
            } else {
                state.driver.gl_host_mut().abandon_gpu_resources();
            }
            state.gl_importer.on_gpu_context_lost();
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeResize(
    env: JNIEnv,
    _: JClass,
    w: jint,
    h: jint,
    dpr: jfloat,
    dark: jboolean,
    reduced: jboolean,
    pad_top: jfloat,
    pad_right: jfloat,
    pad_bottom: jfloat,
    pad_left: jfloat,
    ime_bottom: jfloat,
    gest_top: jfloat,
    gest_right: jfloat,
    gest_bottom: jfloat,
    gest_left: jfloat,
) {
    entry(env, |env| {
        with_host(|state| {
            let dpr = if dpr.is_finite() && dpr > 0.0 {
                dpr
            } else {
                1.0
            };
            let mut metrics = ViewMetrics::new([w.max(1) as u32, h.max(1) as u32], dpr);
            metrics.view_padding = Insets::new(
                pad_top.max(0.0),
                pad_right.max(0.0),
                pad_bottom.max(0.0),
                pad_left.max(0.0),
            );
            metrics.view_insets = Insets::new(0.0, 0.0, ime_bottom.max(0.0), 0.0);
            metrics.system_gesture_insets = Insets::new(
                gest_top.max(0.0),
                gest_right.max(0.0),
                gest_bottom.max(0.0),
                gest_left.max(0.0),
            );
            let settings = PlatformSettings {
                brightness: Some(if dark != 0 {
                    Brightness::Dark
                } else {
                    Brightness::Light
                }),
                reduced_motion: Some(reduced != 0),
                ..Default::default()
            };

            if state.driver.driver().active_token().is_some() {
                state.driver.on_surface_changed(metrics)?;
                state
                    .driver
                    .driver_mut()
                    .on_platform_settings_changed(settings)?;
            } else {
                let first_init = !state.driver.driver().is_initialized();
                state.driver.on_surface_created(metrics, &settings)?;
                state.install_wakeup_hook();
                let _ = state
                    .driver
                    .driver_mut()
                    .engine_mut()
                    .set_viewport_round_pixels(ViewportId(0), false);
                if first_init {
                    let trace = state.trace_frames;
                    if let Some(app) = state.driver.driver_mut().app_mut().app_mut() {
                        app.player.set_trace_frames(trace);
                    }
                    if let Some(ext_state) = state.pending_extensions_state.take() {
                        let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
                        app.push_platform_event(engine, PlatformEvent::ExtensionsState(ext_state));
                    }
                    // Clear any wakeup signal raised during on_init before install_wakeup_hook()
                    // attached the bridge callback; subsequent wakes always route to nativeAsyncTick.
                    let clock = state.driver.driver().clock_ns();
                    let _ = state.driver.step_async_at(clock)?;
                } else {
                    state
                        .driver
                        .driver_mut()
                        .on_platform_settings_changed(settings)?;
                }
            }
            flush_commands(env, state, false, false)?;
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeSetInsets(
    env: JNIEnv,
    _: JClass,
    pad_top: jfloat,
    pad_right: jfloat,
    pad_bottom: jfloat,
    pad_left: jfloat,
    ime_bottom: jfloat,
    gest_top: jfloat,
    gest_right: jfloat,
    gest_bottom: jfloat,
    gest_left: jfloat,
) {
    entry(env, |env| {
        with_host(|state| {
            let Some(mut metrics) = state.driver.driver().metrics() else {
                return Ok(());
            };
            metrics.view_padding = Insets::new(
                pad_top.max(0.0),
                pad_right.max(0.0),
                pad_bottom.max(0.0),
                pad_left.max(0.0),
            );
            metrics.view_insets = Insets::new(0.0, 0.0, ime_bottom.max(0.0), 0.0);
            metrics.system_gesture_insets = Insets::new(
                gest_top.max(0.0),
                gest_right.max(0.0),
                gest_bottom.max(0.0),
                gest_left.max(0.0),
            );
            if state.driver.driver().active_token().is_some() {
                state.driver.on_surface_changed(metrics)?;
                flush_commands(env, state, false, false)?;
            }
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeSetSettings(
    env: JNIEnv,
    _: JClass,
    dark: jboolean,
    reduced: jboolean,
) {
    entry(env, |env| {
        with_host(|state| {
            let settings = PlatformSettings {
                brightness: Some(if dark != 0 {
                    Brightness::Dark
                } else {
                    Brightness::Light
                }),
                reduced_motion: Some(reduced != 0),
                ..Default::default()
            };
            state
                .driver
                .driver_mut()
                .on_platform_settings_changed(settings)?;
            flush_commands(env, state, false, false)?;
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeOnPause(env: JNIEnv, _: JClass) {
    entry(env, |env| {
        with_host(|state| {
            // Abandon DirectContext BEFORE dropping gl_importer's Skia GPU staging_surface so
            // pause/teardown never issues dangling GLES calls if the context was already lost.
            state.last_video_gen = 0;
            if state.driver.driver().is_initialized() {
                let _ = state
                    .driver
                    .driver_mut()
                    .on_event(HostEvent::Occluded(true));
                state.driver.on_gpu_context_lost()?;
                state.gl_importer.on_gpu_context_lost();
                flush_commands(env, state, false, true)?;
            } else {
                state.driver.gl_host_mut().abandon_gpu_resources();
                state.gl_importer.on_gpu_context_lost();
            }
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeReset(
    env: JNIEnv,
    _: JClass,
    close: jboolean,
) {
    entry(env, |_| {
        if close != 0 {
            if let Some(mut state) = HOST.take() {
                // Abandon DirectContext BEFORE dropping gl_importer's staging_surface.
                state.driver.destroy(false);
                state.gl_importer.on_gpu_context_lost();
            }
            set_native_clipboard_bridge(None);
        } else {
            let res = HOST.with_borrow_mut(|slot| {
                slot.as_mut().map(|s| {
                    s.last_video_gen = 0;
                    let out = s.driver.on_gpu_context_lost();
                    s.gl_importer.on_gpu_context_lost();
                    out
                })
            });
            if let Some(state) = res {
                state?;
            }
        }
        Ok(())
    });
}

// --- 2. 帧绘制与异步唤醒 ---

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeDraw(
    env: JNIEnv,
    _: JClass,
    vsync_ns: jlong,
    video_tex_id: jint,
    video_w: jint,
    video_h: jint,
    video_gen: jint,
    video_updated: jboolean,
    gl_state_dirty: jboolean,
    tracing: jboolean,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized()
                || state.driver.driver().active_token().is_none()
            {
                return Ok(0);
            }

            #[cfg(feature = "profiling")]
            let recording = (tracing != 0)
                .then(lim_ui_core::profile::Recording::start)
                .flatten();
            let begin = (tracing != 0).then(Instant::now);

            // Advance authoritative monotonic clock directly; on_draw_frame -> step_frame ->
            // tick_frame runs tick_async exactly once per rendered frame (avoiding double drain).
            let now_ns = state.monotonic_ns(vsync_ns);
            state.driver.driver_mut().set_clock_ns(now_ns);

            // Route B GPU video import: OES -> Java GL_TEXTURE_2D -> Skia-owned immutable sk::Image.
            let need_import = video_tex_id > 0
                && video_w > 0
                && video_h > 0
                && (video_updated != 0 || state.last_video_gen != video_gen);
            let must_reset_gl = gl_state_dirty != 0 || video_updated != 0;
            if need_import {
                let imported = state.driver.gl_host_mut().with_gpu_import_context(|gpu| {
                    let Some(ctx) = gpu.direct_context_mut() else {
                        return Err("missing Android GL DirectContext".to_owned());
                    };
                    // VideoGlImporter modified GL bindings/FBO/viewport before nativeDraw.
                    ctx.reset(None);
                    state
                        .gl_importer
                        .import_gl_texture(
                            ctx,
                            video_tex_id as u32,
                            GL_TEXTURE_2D,
                            GL_RGBA8,
                            video_w,
                            video_h,
                            IDENTITY_TRANSFORM_MATRIX,
                            None,
                            false,
                        )
                        .map_err(|e| e.to_string())
                });
                match imported {
                    Ok(Ok(img)) => {
                        state.last_video_gen = video_gen;
                        state
                            .driver
                            .driver_mut()
                            .app_mut()
                            .stage_external_video_frame(img);
                    }
                    Ok(Err(err)) => {
                        eprintln!("LIM Android video import failed: {err}");
                    }
                    Err(err) => {
                        eprintln!("LIM Android GPU import scope failed: {err}");
                    }
                }
            } else {
                if must_reset_gl {
                    let _ = state.driver.gl_host_mut().with_gpu_import_context(|gpu| {
                        if let Some(ctx) = gpu.direct_context_mut() {
                            ctx.reset(None);
                        }
                    });
                }
                if video_tex_id == 0
                    && let Some(app) = state.driver.driver_mut().app_mut().app_mut()
                    && app.media.frame.is_some()
                {
                    app.media.frame = None;
                    app.dirty = true;
                }
            }
            let tick_ns = begin.map_or(0, |t| t.elapsed().as_nanos());

            // Standard 3-phase FramePump directly to FBO 0 (buffer_age = 0).
            let _stats = state.driver.on_draw_frame(0, 0, 0.0)?;
            let paint_ns = begin.map_or(0, |t| t.elapsed().as_nanos().saturating_sub(tick_ns));

            {
                let _bridge_scope = lim_ui_core::profile::scope("Bridge");
                flush_commands(env, state, true, false)?;
            }

            if let Some(t) = begin {
                let other_ns = t
                    .elapsed()
                    .as_nanos()
                    .saturating_sub(tick_ns)
                    .saturating_sub(paint_ns);
                let report = format!("tick_ns={tick_ns} paint_ns={paint_ns} bridge_ns={other_ns}");
                #[cfg(feature = "profiling")]
                let report = {
                    use std::fmt::Write;
                    let mut report = report;
                    if let Some(recording) = recording {
                        let profile = recording.finish();
                        let _ = write!(report, " lim_cut={}", u8::from(profile.truncated));
                        for node in profile.nodes {
                            let name = if node.name.len() <= 20
                                && node.name.bytes().all(|b| b.is_ascii_alphanumeric())
                            {
                                node.name
                            } else {
                                "Other"
                            };
                            let _ = write!(
                                report,
                                " L={}:{}:{}:{}",
                                node.parent, name, node.calls, node.inclusive_ns
                            );
                        }
                    }
                    report
                };
                let _ = env.with_local_frame(4, |env| -> jni::errors::Result<()> {
                    let tag = env.new_string("MiaoBiliLIM")?;
                    let detail = env.new_string(&report)?;
                    env.call_static_method(
                        "android/util/Log",
                        "i",
                        "(Ljava/lang/String;Ljava/lang/String;)I",
                        &[JValue::Object(&tag), JValue::Object(&detail)],
                    )?;
                    Ok(())
                });
            }

            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeAsyncTick(
    env: JNIEnv,
    _: JClass,
    now_ns: jlong,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let clock_ns = state.monotonic_ns(now_ns);
            let _redraw = state.driver.step_async_at(clock_ns)?;
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

// --- 3. 输入与返回键 ---

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativePointer(
    env: JNIEnv,
    _: JClass,
    phase: jint,
    kind: jint,
    id: jint,
    x: jdouble,
    y: jdouble,
    time_ms: jdouble,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let phase = match phase {
                0 => PointerPhase::Down,
                1 => PointerPhase::Up,
                2 => PointerPhase::Move,
                3 => PointerPhase::Cancel,
                4 => PointerPhase::Hover,
                5 => PointerPhase::Remove,
                _ => return Ok(pack_status(state)),
            };
            let kind = match kind {
                1 => PointerKind::Mouse,
                2 => PointerKind::Stylus,
                _ => PointerKind::Touch,
            };
            let buttons = if matches!(phase, PointerPhase::Down | PointerPhase::Move) {
                pointer_buttons::PRIMARY
            } else {
                0
            };
            let timestamp_ns = if time_ms.is_finite() && time_ms >= 0.0 {
                (time_ms * 1_000_000.0) as u64
            } else {
                state.driver.driver().clock_ns()
            };
            let datum = PointerData::new(timestamp_ns, 1, id as u64, kind, phase, [x, y], buttons);
            let _ = state.driver.driver_mut().push_pointer_data(datum)?;
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeWheel(
    env: JNIEnv,
    _: JClass,
    delta: jfloat,
    x: jdouble,
    y: jdouble,
    time_ms: jdouble,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() || !delta.is_finite() {
                return Ok(0);
            }
            let timestamp_ns = if time_ms.is_finite() && time_ms >= 0.0 {
                (time_ms * 1_000_000.0) as u64
            } else {
                state.driver.driver().clock_ns()
            };
            let mut datum = PointerData::new(
                timestamp_ns,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Hover,
                [x, y],
                0,
            );
            datum.signal = PointerSignal::Scroll {
                delta: [0.0, f64::from(delta)],
                unit: ScrollUnit::LogicalPixel,
            };
            let _ = state.driver.driver_mut().push_pointer_data(datum)?;
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeKey(
    env: JNIEnv,
    _: JClass,
    key_code: jint,
    action: jint,
    modifiers: jint,
    unicode_char: jint,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let ts = state.driver.driver().clock_ns();
            if let Some(kev) = key_event_from_android(key_code, action, modifiers, unicode_char, ts)
            {
                let _ = state.driver.driver_mut().push_raw_key_event(kev)?;
                flush_commands(env, state, false, false)?;
            }
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeBackRequested(
    env: JNIEnv,
    _: JClass,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let _ = state.driver.driver_mut().push_back_requested()?;
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeFocused(
    env: JNIEnv,
    _: JClass,
    focused: jboolean,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let _ = state
                .driver
                .driver_mut()
                .on_event(HostEvent::Focused(focused != 0))?;
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeSetFullscreen(
    env: JNIEnv,
    _: JClass,
    fullscreen: jboolean,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let want = fullscreen != 0;
            let host_app = state.driver.driver_mut().app_mut();
            if let Some(app) = host_app.app_mut()
                && app.in_stage()
                && app.media.playing()
                && !app.media.locked
                && !app.portrait_video()
                && app.settings["autoRotateFullscreen"] != false
                && !app.player.status.audio_only
                && app.modal.is_none()
                && !app.editor.active
            {
                app.set_fullscreen(want);
            }
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

// --- 4. IME（LimEditText 异步快照与焦点） ---

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeImeSnapshot(
    env: JNIEnv,
    _: JClass,
    id: jlong,
    revision: jlong,
    text: JString,
    base: jint,
    extent: jint,
    comp_start: jint,
    comp_end: jint,
) -> jlong {
    entry(env, |env| {
        let text = jstring_opt(env, &text)?.unwrap_or_default();
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(
                engine,
                PlatformEvent::EditorSnapshot {
                    id: id as u64,
                    revision: revision as u64,
                    text,
                    base,
                    extent,
                    comp_start,
                    comp_end,
                },
            );
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeEditorFocus(
    env: JNIEnv,
    _: JClass,
    id: jlong,
    focused: jboolean,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(
                engine,
                PlatformEvent::EditorFocus {
                    id: id as u64,
                    focused: focused != 0,
                },
            );
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

// --- 5. Media3 / MBX 3 / SAF / 内存压力异步推送 ---

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeMediaSnapshot(
    env: JNIEnv,
    _: JClass,
    epoch: jlong,
    base_pos_ms: jlong,
    base_elapsed_ms: jlong,
    duration_ms: jlong,
    speed: jfloat,
    flags: jint,
    error_code: jint,
    video_w: jint,
    video_h: jint,
    stream_info_json: JString,
) -> jlong {
    entry(env, |env| {
        let stream_info = match jstring_opt(env, &stream_info_json)? {
            Some(raw) if !raw.is_empty() => serde_json::from_str(&raw).unwrap_or(Value::Null),
            _ => Value::Null,
        };
        let snap = AndroidMediaSnapshot {
            epoch: epoch as u64,
            base_position_ms: base_pos_ms,
            base_elapsed_ms,
            duration_ms,
            speed,
            flags,
            error_code,
            video_width: video_w,
            video_height: video_h,
            stream_info,
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(engine, PlatformEvent::MediaSnapshot(snap));
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeMediaCommand(
    env: JNIEnv,
    _: JClass,
    command: JString,
    position_ms: jlong,
) -> jlong {
    entry(env, |env| {
        let Some(command) = jstring_opt(env, &command)? else {
            return Ok(0);
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(
                engine,
                PlatformEvent::MediaSessionAction {
                    command,
                    position_ms,
                },
            );
            flush_commands(env, state, false, true)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeVideoColorMatrix(
    env: JNIEnv,
    _: JClass,
    matrix: JFloatArray,
) -> jlong {
    entry(env, |env| {
        let parsed = if matrix.is_null() {
            None
        } else {
            let len = env.get_array_length(&matrix)?;
            if len == 20 {
                let mut buf = [0.0f32; 20];
                env.get_float_array_region(&matrix, 0, &mut buf)?;
                if buf.iter().all(|v| v.is_finite()) {
                    Some(buf)
                } else {
                    None
                }
            } else {
                None
            }
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(engine, PlatformEvent::VideoColorMatrix(parsed));
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeExtensionsState(
    env: JNIEnv,
    _: JClass,
    json_str: JString,
) -> jlong {
    entry(env, |env| {
        let Some(raw) = jstring_opt(env, &json_str)? else {
            return Ok(0);
        };
        let value: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => return Ok(0),
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                state.pending_extensions_state = Some(value);
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(engine, PlatformEvent::ExtensionsState(value));
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeExtensionReply(
    env: JNIEnv,
    _: JClass,
    seq: jlong,
    method: JString,
    json_str: JString,
    error: JString,
) -> jlong {
    entry(env, |env| {
        let method = jstring_opt(env, &method)?.unwrap_or_default();
        let reply = if let Some(err) = jstring_opt(env, &error)? {
            Err(err)
        } else if let Some(raw) = jstring_opt(env, &json_str)? {
            serde_json::from_str(&raw).map_err(|_| "无法读取插件状态".to_owned())
        } else {
            Err("无法读取插件状态".to_owned())
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(
                engine,
                PlatformEvent::ExtensionReply {
                    seq: seq as u64,
                    method,
                    reply,
                },
            );
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeDocumentResult(
    env: JNIEnv,
    _: JClass,
    request_id: jlong,
    path_or_null: JString,
    error_or_null: JString,
) -> jlong {
    entry(env, |env| {
        let result = if let Some(err) = jstring_opt(env, &error_or_null)? {
            Err(err)
        } else {
            Ok(jstring_opt(env, &path_or_null)?.map(PathBuf::from))
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                if let Ok(Some(path)) = &result {
                    documents::cleanup_stale_import(path);
                }
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app
                .push_platform_event(engine, PlatformEvent::DocumentResult { request_id, result });
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeInstallApkResult(
    env: JNIEnv,
    _: JClass,
    request_id: jlong,
    status: jint,
    message_or_null: JString,
) -> jlong {
    entry(env, |env| {
        let status = match status {
            0 => InstallApkStatus::Launched,
            1 => InstallApkStatus::NeedsPermission,
            2 => InstallApkStatus::Cancelled,
            _ => InstallApkStatus::Failed,
        };
        let message = jstring_opt(env, &message_or_null)?;
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(
                engine,
                PlatformEvent::InstallApkResult {
                    request_id: request_id.max(0) as u64,
                    status,
                    message,
                },
            );
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeImageMemory(
    env: JNIEnv,
    _: JClass,
    pressure: jint,
) {
    use lim_image::ImageCachePressure;
    entry(env, |_| {
        let pressure = match pressure {
            0 => ImageCachePressure::Normal,
            1 => ImageCachePressure::Reduced,
            2 => ImageCachePressure::Background,
            3 => ImageCachePressure::Critical,
            _ => anyhow::bail!("invalid image cache pressure"),
        };
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(());
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(engine, PlatformEvent::ImageMemoryPressure(pressure));
            Ok(())
        })
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeNetworkChanged(
    env: JNIEnv,
    _: JClass,
    available: jboolean,
    unmetered: jboolean,
    initial: jboolean,
) -> jlong {
    entry(env, |env| {
        with_host(|state| {
            if !state.driver.driver().is_initialized() {
                return Ok(0);
            }
            let (engine, app) = state.driver.driver_mut().engine_and_app_mut();
            let _ = app.push_platform_event(
                engine,
                PlatformEvent::NetworkChanged {
                    available: available != 0,
                    unmetered: unmetered != 0,
                    initial: initial != 0,
                },
            );
            flush_commands(env, state, false, false)?;
            Ok(pack_status(state))
        })
    })
}

// --- 6. Fixtures 专用只读检查 ---

#[cfg(feature = "fixtures")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGlView_nativeFixtureSnapshot(
    env: JNIEnv,
    _: JClass,
) -> jstring {
    entry(env, |env| {
        let json_str = with_host(|state| {
            let (engine, host_app) = state.driver.driver_mut().engine_and_app_mut();
            let Some(app) = host_app.app_mut() else {
                return Ok("{}".to_owned());
            };
            Ok(inspect::snapshot(engine, app).to_string())
        })?;
        Ok(env.new_string(json_str)?.into_raw())
    })
}
