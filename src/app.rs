//! Native host and input lifecycle for the mounted TS Signals application.
//! I/O runs on Tokio. Only the single UI/Engine owner thread may touch QuickJS
//! or retained `UiEngine` nodes (owned exclusively by `lim_host::HostDriver`).
#[cfg(target_os = "android")]
#[path = "android.rs"]
pub(crate) mod android;
mod commands;
mod cover;
#[cfg(not(target_os = "android"))]
pub(crate) mod desktop_store;
mod discussion;
mod documents;
mod extension_controllers;
mod extensions;
mod following;
mod gpu_warmup;
#[cfg(all(feature = "fixtures", not(target_os = "android")))]
#[path = "test_driver.rs"]
pub mod test_driver;
pub(crate) use discussion::{Discussion, FocusedComment};
pub(crate) use following::Following;
#[cfg(test)]
pub(crate) use navigation::detail_later_button;
mod gesture;
mod ime;
mod inbox;
mod input;
mod media;
mod navigation;
mod overlay_motion;
mod overlays;
mod platform_view;
mod reactions;
mod relations;
mod render;
mod router;
pub(crate) mod session;
pub(crate) mod shortcuts;
pub(crate) mod transition_motion;
mod update;
mod writes;

use crate::{
    catalog,
    images::Images,
    library,
    model::{Action, Button, Host, Page, Route, call},
    platform::{PlatformBridge, PlatformCommand, PlatformEvent},
    playback::Playback,
    queue::Queue,
    scene::{CoverAnchor, Offsets, Scene, Target, media_key},
    tracks::Tracks,
    ui::{Palette, Ui},
    wakeup::WakeupHub,
};
use anyhow::Result;
pub use input::Key;
use input::{Editor, Pointer};
use lim_host::{
    Brightness, EventResult, FrameTiming, GpuImportContext, HostApp, HostCursor, HostError,
    HostEvent, HostImeCommand, HostIo, HostScheduleHint, HostTextMenuCommand, HostWakeup,
    HostWindowCommand, PlatformSettings, ViewMetrics, ViewToken,
};
use lim_ui_core::{NodeId, UiEngine};
use media::Media;
use miaobb_native_host::HostConfig;
#[cfg(not(target_os = "android"))]
use miaobb_native_host::NativeHost;
use navigation::{Event, Modal, Screen};
use serde_json::{Value, json};
pub use shortcuts::vendor_keys;
use skia_safe::{self as sk, Rect};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use tokio::{runtime::Runtime, task::AbortHandle};

#[derive(Clone)]
struct UiSender {
    send: Sender<Event>,
    wake: WakeupHub,
}
impl UiSender {
    fn send(&self, event: Event) -> bool {
        if self.send.send(event).is_ok() {
            self.wake.wake();
            true
        } else {
            false
        }
    }
}

struct Notice {
    ticket: u64,
    text: String,
    label: &'static str,
    action: Action,
    expires: Instant,
}

/// First-stage launch configuration handed to [`MiaoBiliHostApp`] before
/// `HostApp::on_init` attaches the view and `UiEngine`.
#[derive(Clone, Debug)]
pub struct LaunchOptions {
    pub data_dir: PathBuf,
    pub fixture: bool,
    pub coarse: bool,
    pub reduced_motion: bool,
    pub force_dark: bool,
    pub initial_route: Option<(&'static str, Value)>,
    pub import_mbx: Option<PathBuf>,
    pub raster_color_type: Option<sk::ColorType>,
    pub renderer_is_gpu: bool,
    pub avif_decoder: Option<crate::images::AvifDecoder>,
    pub build_info: crate::updater::BuildInfo,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::new(),
            fixture: false,
            coarse: cfg!(target_os = "android"),
            reduced_motion: false,
            force_dark: false,
            initial_route: None,
            import_mbx: None,
            raster_color_type: Some(sk::ColorType::N32),
            renderer_is_gpu: false,
            avif_decoder: None,
            build_info: crate::updater::BuildInfo::desktop(),
        }
    }
}

/// Standard `lim_host::HostApp` adapter owning MiaoBili's two-stage mount
/// (`LaunchOptions` -> `on_init` -> `CloseRequested` teardown) with zero
/// duplicate `UiEngine` ownership.
pub struct MiaoBiliHostApp {
    options: Option<LaunchOptions>,
    platform: Option<Box<dyn PlatformBridge>>,
    wakeup: WakeupHub,
    app: Option<App>,
}

impl MiaoBiliHostApp {
    #[must_use]
    pub fn new(options: LaunchOptions, platform: Box<dyn PlatformBridge>) -> Self {
        Self {
            options: Some(options),
            platform: Some(platform),
            wakeup: WakeupHub::new(),
            app: None,
        }
    }

    #[must_use]
    pub fn app(&self) -> Option<&App> {
        self.app.as_ref()
    }

    #[must_use]
    pub fn app_mut(&mut self) -> Option<&mut App> {
        self.app.as_mut()
    }

    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.app.as_ref().is_some_and(App::settled)
    }

    #[must_use]
    pub fn pip(&self) -> bool {
        self.app.as_ref().is_some_and(App::pip)
    }

    pub fn set_pip(&mut self, on: bool) {
        if let Some(app) = self.app.as_mut() {
            app.set_pip(on);
        }
    }

    #[must_use]
    pub fn fullscreen(&self) -> bool {
        self.app.as_ref().is_some_and(App::fullscreen)
    }

    #[must_use]
    pub fn wants_text(&self) -> bool {
        self.app.as_ref().is_some_and(App::wants_text)
    }

    #[must_use]
    pub fn playing(&self) -> bool {
        self.app.as_ref().is_some_and(|a| a.media.playing())
    }

    #[must_use]
    pub fn video_rect(&self) -> Option<[f32; 4]> {
        self.app.as_ref().and_then(App::video_rect)
    }

    #[must_use]
    pub fn pointer_active(&self) -> bool {
        self.app.as_ref().is_some_and(App::pointer_active)
    }

    /// Returns or opens the active IME connection metadata `(connection_id, is_search, multiline)`
    /// for native editable view hosts (Commit 3 Android bridge).
    pub fn input_connection(&mut self) -> Result<Option<(u64, bool, bool)>> {
        match self.app.as_mut() {
            Some(app) if app.wants_text() => Ok(Some(app.input_connection()?)),
            _ => Ok(None),
        }
    }

    /// Delivers a host-to-engine asynchronous [`PlatformEvent`] (Commit 3 Android bridge).
    pub fn push_platform_event(&mut self, engine: &mut UiEngine, event: PlatformEvent) -> bool {
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        let now = app.event_instant();
        let _frame = crate::motion::Frame::at(now);
        let changed = app.handle_platform_event(engine, event);
        app.sync_host_outputs(engine);
        changed
    }

    /// Drains all outbound [`PlatformCommand`]s enqueued for the native shell (Commit 3 Android bridge).
    pub fn drain_platform_commands(&mut self) -> Vec<PlatformCommand> {
        let Some(app) = self.app.as_mut() else {
            return Vec::new();
        };
        app.flush_playback_commands();
        app.platform.drain_commands()
    }

    /// Supplies an externally imported GPU/CPU video frame `sk::Image` (Android Route B in Commit 3).
    pub fn set_external_video_frame(&mut self, frame: sk::Image) {
        if let Some(app) = self.app.as_mut() {
            app.pending_external_video = Some(frame);
            app.dirty = true;
            app.wake.wake();
        }
    }

    /// Stages an externally imported video frame during an active `on_draw_frame` without
    /// triggering a redundant cross-thread wakeup signal.
    pub fn stage_external_video_frame(&mut self, frame: sk::Image) {
        if let Some(app) = self.app.as_mut() {
            app.pending_external_video = Some(frame);
            app.dirty = true;
        }
    }

    /// Serializes a compact route/playback/settled diagnostic JSON snapshot for host inspection.
    #[must_use]
    pub fn fixture_snapshot_json(&self) -> Option<String> {
        let app = self.app.as_ref()?;
        Some(
            json!({
                "route": app.screen.route.name,
                "params": app.screen.route.params,
                "settled": app.settled(),
                "loading": app.loading,
                "modal": app.has_active_modal(),
                "fullscreen": app.fullscreen(),
                "pip": app.pip(),
                "playing": app.media.playing(),
                "canBack": app.can_back(),
                "wantsText": app.wants_text(),
                "videoRect": app.video_rect(),
                "size": [app.w, app.h],
                "dpr": app.dpr,
            })
            .to_string(),
        )
    }
}

impl HostApp for MiaoBiliHostApp {
    fn on_wakeup_attached(&mut self, _view: ViewToken, wakeup: HostWakeup) {
        self.wakeup.attach(wakeup);
    }

    fn on_init(
        &mut self,
        engine: &mut UiEngine,
        view: ViewToken,
        metrics: &ViewMetrics,
        settings: &PlatformSettings,
    ) -> std::result::Result<(), HostError> {
        let options = self.options.take().ok_or(HostError::InvalidConfig(
            "MiaoBiliHostApp::on_init called twice without fresh LaunchOptions",
        ))?;
        let platform = self.platform.take().ok_or(HostError::InvalidConfig(
            "MiaoBiliHostApp::on_init missing PlatformBridge",
        ))?;
        let mut app = App::mount(
            engine,
            view,
            metrics,
            settings,
            options,
            platform,
            self.wakeup.clone(),
        )
        .map_err(|e| HostError::Window(e.to_string()))?;
        app.sync_host_outputs(engine);
        self.app = Some(app);
        Ok(())
    }

    fn on_metrics_changed(
        &mut self,
        engine: &mut UiEngine,
        view: ViewToken,
        metrics: &ViewMetrics,
    ) -> std::result::Result<(), HostError> {
        engine.set_viewport_size(
            view.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
        )?;
        if let Some(app) = self.app.as_mut() {
            let now = app.event_instant();
            let _frame = crate::motion::Frame::at(now);
            app.apply_metrics(engine, metrics);
            app.sync_host_outputs(engine);
        }
        Ok(())
    }

    fn on_platform_settings_changed(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
        settings: &PlatformSettings,
    ) -> std::result::Result<(), HostError> {
        if let Some(app) = self.app.as_mut() {
            let now = app.event_instant();
            let _frame = crate::motion::Frame::at(now);
            app.apply_platform_settings(settings);
            app.sync_host_outputs(engine);
        }
        Ok(())
    }

    fn on_event(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
        event: HostEvent,
    ) -> std::result::Result<EventResult, HostError> {
        if matches!(event, HostEvent::CloseRequested) {
            self.wakeup.detach();
            if let Some(mut app) = self.app.take() {
                app.teardown(engine);
            }
            return Ok(EventResult::HANDLED);
        }
        let Some(app) = self.app.as_mut() else {
            return Ok(EventResult::IGNORED);
        };
        let now = app.event_instant();
        let _frame = crate::motion::Frame::at(now);
        let result = match event {
            HostEvent::MetricsChanged(metrics) => {
                app.apply_metrics(engine, &metrics);
                EventResult::REDRAW
            }
            HostEvent::PlatformSettingsChanged(settings) => {
                app.apply_platform_settings(&settings);
                EventResult::REDRAW
            }
            HostEvent::Pointer(ev) => app.handle_pointer_event(engine, ev),
            HostEvent::Key(ev) => {
                let mut shortcuts = std::mem::take(&mut app.shortcuts);
                let res = shortcuts.handle_key_event(app, engine, &ev);
                app.shortcuts = shortcuts;
                res
            }
            HostEvent::Ime(ev) => {
                let handled = app
                    .handle_ime_event(engine, ev)
                    .map_err(|e| HostError::Window(e.to_string()))?;
                EventResult {
                    handled,
                    needs_redraw: handled || app.dirty,
                }
            }
            HostEvent::BackRequested => {
                let handled = app.back(engine);
                EventResult {
                    handled,
                    needs_redraw: handled || app.dirty,
                }
            }
            HostEvent::WindowStateChanged(state) => {
                app.host_io.apply_window_state(state);
                app.sync_os_fullscreen(state.fullscreen_actual);
                EventResult {
                    handled: true,
                    needs_redraw: app.dirty,
                }
            }
            HostEvent::WindowCommandResult(outcome) => {
                app.host_io.push_window_outcome(outcome);
                EventResult::HANDLED
            }
            HostEvent::Focused(false) | HostEvent::Occluded(true) => {
                let mut shortcuts = std::mem::take(&mut app.shortcuts);
                shortcuts.release_right(app);
                app.shortcuts = shortcuts;
                app.active_contact = None;
                app.pointer_cancel(engine);
                app.cancel_composition_with_engine(Some(engine));
                EventResult {
                    handled: true,
                    needs_redraw: app.dirty,
                }
            }
            HostEvent::Focused(true) | HostEvent::Occluded(false) => {
                app.dirty = true;
                EventResult::REDRAW
            }
            HostEvent::SurfaceLost { .. } => {
                app.invalidate();
                EventResult::REDRAW
            }
            HostEvent::GpuContextLost { .. } => {
                app.on_gpu_context_lost();
                EventResult::REDRAW
            }
            HostEvent::A11yAction(request) => app.handle_a11y_action(engine, request),
            HostEvent::TextMenu(_)
            | HostEvent::PredictiveBack(_)
            | HostEvent::CloseRequested => EventResult::IGNORED,
        };
        app.sync_host_outputs(engine);
        Ok(result)
    }

    fn on_a11y_activate(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
    ) -> std::result::Result<Option<lim_a11y::accesskit::TreeUpdate>, HostError> {
        let Some(app) = self.app.as_mut() else {
            return Ok(None);
        };
        let update = app
            .scene
            .script
            .a11y_store()
            .borrow_mut()
            .build_initial_tree(engine, app.dpr)
            .map_err(|e| HostError::Window(e.to_string()))?;
        Ok(Some(update))
    }

    fn take_a11y_update(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
    ) -> std::result::Result<Option<lim_a11y::accesskit::TreeUpdate>, HostError> {
        let Some(app) = self.app.as_mut() else {
            return Ok(None);
        };
        let update = app
            .scene
            .script
            .a11y_store()
            .borrow_mut()
            .take_update_at(engine, app.dpr, app.last_clock_ns)
            .map_err(|e| HostError::Window(e.to_string()))?;
        Ok(update)
    }

    fn on_async_tick(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
        now_ns: u64,
    ) -> std::result::Result<bool, HostError> {
        let Some(app) = self.app.as_mut() else {
            return Ok(false);
        };
        let now = app.instant_for_ns(now_ns);
        let _frame = crate::motion::Frame::at(now);
        let needs_redraw = app.tick_async(engine, now);
        app.sync_host_outputs(engine);
        Ok(needs_redraw)
    }

    fn on_frame(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
        timing: FrameTiming,
    ) -> std::result::Result<(), HostError> {
        let Some(app) = self.app.as_mut() else {
            return Ok(());
        };
        let sample = app.instant_for_ns(timing.frame_time_ns);
        let _frame = crate::motion::Frame::at(sample);
        app.tick_frame(engine, sample);
        app.prepare_scene(engine, true)
            .map_err(|e| HostError::Window(e.to_string()))?;
        app.maybe_autofill(engine);
        app.sync_host_outputs(engine);
        Ok(())
    }

    fn on_gpu_import(
        &mut self,
        engine: &mut UiEngine,
        _view: ViewToken,
        gpu: &mut GpuImportContext<'_>,
    ) -> std::result::Result<(), HostError> {
        let Some(app) = self.app.as_mut() else {
            return Ok(());
        };
        let now = app.current_instant();
        let _frame = crate::motion::Frame::at(now);
        app.run_gpu_import(engine, gpu)
            .map_err(|e| HostError::GpuContext(e.to_string()))
    }

    fn on_gpu_context_lost(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _gpu_generation: u64,
    ) -> std::result::Result<(), HostError> {
        if let Some(app) = self.app.as_mut() {
            app.on_gpu_context_lost();
        }
        Ok(())
    }

    fn wants_continuous_redraw(&self) -> bool {
        self.app.as_ref().is_some_and(App::animated)
    }

    fn schedule_hint(&self) -> HostScheduleHint {
        self.app
            .as_ref()
            .map_or(HostScheduleHint::IDLE, App::schedule_hint)
    }

    fn cursor(&self) -> HostCursor {
        self.app
            .as_ref()
            .map_or(HostCursor::Default, |a| a.host_io.cursor())
    }

    fn background(&self) -> sk::Color4f {
        self.app.as_ref().map_or_else(
            || sk::Color4f::new(1.0, 1.0, 1.0, 1.0),
            App::background_color,
        )
    }

    fn owns_back_navigation(&self) -> bool {
        self.app
            .as_ref()
            .is_some_and(|a| a.host_io.owns_back_navigation())
    }

    fn take_ime_commands(&mut self) -> Vec<HostImeCommand> {
        self.app
            .as_mut()
            .map_or_else(Vec::new, |a| a.host_io.take_ime_commands())
    }

    fn take_text_menu_commands(&mut self) -> Vec<HostTextMenuCommand> {
        self.app
            .as_mut()
            .map_or_else(Vec::new, |a| a.host_io.take_text_menu_commands())
    }

    fn take_window_commands(&mut self) -> Vec<HostWindowCommand> {
        self.app
            .as_mut()
            .map_or_else(Vec::new, |a| a.host_io.take_window_commands())
    }
}

pub struct App {
    platform: Box<dyn PlatformBridge>,
    wake: WakeupHub,
    host_io: HostIo,
    shortcuts: shortcuts::Shortcuts,
    document: Option<documents::Pending>,
    ext_bridge: extensions::ExtensionBridgeState,
    extensions: crate::extensions::Extensions,
    controllers: crate::extension_controller::Controllers,
    // Keep any softened home image tied to exactly the same scene and GPU lifetime.
    gpu_warmup: gpu_warmup::GpuWarmup,
    prepared_page: Option<(sk::Surface, Option<sk::Picture>)>,
    return_page: Option<cover::ReturnPage>,
    scene: Scene,
    images: Images,
    host: Host,
    tx: UiSender,
    rx: Receiver<Event>,
    path: PathBuf,
    screen: Screen,
    retained_pages: std::collections::BTreeMap<u64, Screen>,
    previous: Option<(Route, Instant)>,
    leaving_dialog: Option<Screen>,
    outgoing: Option<sk::Picture>,
    search_background: Option<(sk::Picture, bool)>,
    leaving_search_bg: Option<(sk::Picture, bool)>,
    leaving_search_overlay: Option<render::LeavingSearchOverlay>,
    search_bg_draw: render::PictureHandle,
    search_bg_node: Option<NodeId>,
    pending_search_soften: Option<render::PendingSearchSoften>,
    outgoing_draw: render::OutgoingDraw,
    outgoing_node: Option<NodeId>,
    pending_freeze_outgoing: Option<(sk::Picture, f32)>,
    pending_composite: Option<cover::PendingComposite>,
    composite_failed: bool,
    pending_external_video: Option<sk::Image>,
    search_flight: Option<render::SearchFlight>,
    last_leave: Option<Instant>,
    fills: u8,
    tab_cache: router::Resources,
    need_snapshot: bool,
    generation: u64,
    loading: bool,
    fetching: bool,
    appending: bool,
    mutation: Option<(&'static str, Value)>,
    operation: Option<u64>,
    optimistic: Option<u64>,
    request: Option<AbortHandle>,
    extras: Option<AbortHandle>,
    refresh: Option<Instant>,
    tray_stamp: u64,
    tray_view: Value,
    drawer_parent: Option<(String, Offsets)>,
    notice: Option<Notice>,
    toast_ticket: u64,
    closing_notice: Option<Notice>,
    error: Option<String>,
    error_phase: Option<crate::bindings::ui_intents::LoadFailurePhase>,
    retry: Option<Action>,
    toast: Option<(String, Instant)>,
    modal: Option<Modal>,
    pending_ts_overlay_dismiss: bool,
    build_info: crate::updater::BuildInfo,
    fixture: bool,
    updater: update::UpdateController,
    settings: Value,
    auth: Value,
    session_read: Value,
    playback_policy: session::Policy,
    settings_io: std::rc::Rc<session::Writer>,
    reported_rejection: Option<u64>,
    tasks: crate::bindings::Tasks,
    inbox: inbox::Inbox,
    following: Following,
    discussion: Discussion,
    read_at: Instant,
    audio_progress_at: Option<Instant>,
    pip: bool,
    pub(crate) w: f32,
    pub(crate) h: f32,
    dpr: f32,
    renderer_is_gpu: bool,
    raster_color_type: Option<sk::ColorType>,
    override_dark: bool,
    system_dark: bool,
    reduced: bool,
    coarse: bool,
    closing_modal: overlays::ClosingModal,
    overlays: overlay_motion::OverlayMotion,
    menu_id: u64,
    animation: Option<render::Animation>,
    retained: Option<(Palette, f32)>,
    dirty: bool,
    rebuild: bool,
    scan: bool,
    offsets: Option<Offsets>,
    clock_origin: Instant,
    clock_base_ns: Option<u64>,
    last_clock_ns: u64,
    pub(crate) keyboard: crate::motion::Keyboard,
    last_tick: Instant,
    active_contact: Option<(u64, u64)>,
    pointer: Option<Pointer>,
    mouse: (f32, f32),
    hover: Option<Target>,
    ts_hover: Option<NodeId>,
    last_ts_click_node: Option<NodeId>,
    ts_scroll_animating: bool,
    scroll_reset_token: u64,
    focus: Option<NodeId>,
    editor: Editor,
    pending_ts_text_host_sync: Option<u32>,
    pending_ts_text_blur: Option<u32>,
    ts_input_text_cache: Option<String>,
    search_suggest_query: String,
    search_suggest_composing: bool,
    search_suggest_synced: bool,
    search_suggest_direct: bool,
    tile_menu_facts: Option<(u64, Value)>,
    suggestions: Value,
    suggest_at: Option<Instant>,
    safe: [f32; 4],
    gesture_insets: [f32; 4],
    live_chat: crate::live_chat::LiveChat,
    player: Playback,
    tracks: Tracks,
    queue: Queue,
    media: Media,
    // Keep the executor alive until the gateway and playback workers are gone.
    runtime: Runtime,
}
fn run(key: &'static str) -> Action {
    Action::Run(key, Value::Null)
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn merge(base: &mut Value, patch: Value) {
    if let Value::Object(fields) = patch {
        if !base.is_object() {
            *base = json!({})
        }
        let map = base.as_object_mut().unwrap();
        for (k, v) in fields {
            if v.is_null() {
                map.remove(&k);
            } else {
                map.insert(k, v);
            }
        }
    }
}
impl App {
    pub(crate) fn mount(
        engine: &mut UiEngine,
        view: ViewToken,
        metrics: &ViewMetrics,
        platform_settings: &PlatformSettings,
        options: LaunchOptions,
        platform: Box<dyn PlatformBridge>,
        wake: WakeupHub,
    ) -> Result<Self> {
        anyhow::ensure!(
            !options.fixture || cfg!(any(test, feature = "fixtures")),
            "fixture support was not compiled in"
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();
        let config = HostConfig {
            data_dir: options.data_dir.clone(),
            platform: platform.platform_id().into(),
            source_mode: options.fixture.then(|| "fixture".into()),
        };
        #[cfg(target_os = "android")]
        let host = runtime.block_on(android::new_host(config))?;
        #[cfg(not(target_os = "android"))]
        let host = runtime.block_on(NativeHost::new(config))?;
        let snapshot = runtime.block_on(host.dispatch("app.getCoreSnapshot", json!({})))?;
        let settings = snapshot["settings"].clone();
        let (tx, rx) = mpsc::channel();
        let tx = UiSender {
            send: tx,
            wake: wake.clone(),
        };
        let now = Instant::now();
        let mut scene = Scene::new_at(engine, view.viewport, now)?;
        let program = scene.script.program();
        let home = Route::new(
            "home",
            program.navigation(
                &json!({"op":"boot","categories":settings["showHomeCategories"]==true,
            "last":settings["lastFeedCategory"]}),
            )?,
        );
        let playback_policy = session::boot(&program, &snapshot["auth"], &settings, &mut scene)?;
        let settings_io =
            session::Writer::new(program.clone(), handle.clone(), host.clone(), wake.clone());
        let tab_cache = router::Resources::new(program);
        let mut images = Images::new(handle.clone())?;
        images.attach_host(host.clone());
        images.set_avif_decoder(options.avif_decoder.clone());
        images.set_wakeup(wake.clone());
        let mut player = Playback::new(host.clone(), handle.clone());
        player.set_wakeup(wake.clone());
        let mut tracks = Tracks::new(host.clone(), handle.clone(), scene.script.program());
        tracks.set_wakeup(wake.clone());
        let queue = Queue::with_wakeup(
            host.clone(),
            handle,
            wake.clone(),
            scene.script.program(),
            settings_io.clone(),
        );
        let mut live_chat = crate::live_chat::LiveChat::default();
        live_chat.set_wakeup(wake.clone());

        let mut host_io = HostIo::new(view.to_input_view_token());
        host_io.set_metrics(*metrics);
        let mut app = Self {
            platform,
            wake,
            host_io,
            shortcuts: shortcuts::Shortcuts::default(),
            document: None,
            ext_bridge: extensions::ExtensionBridgeState::default(),
            extensions: Default::default(),
            controllers: Default::default(),
            following: Following::new(),
            discussion: Discussion::new(engine),
            closing_modal: overlays::ClosingModal::default(),
            overlays: overlay_motion::OverlayMotion::new(engine),
            menu_id: 0,
            animation: None,
            gpu_warmup: gpu_warmup::GpuWarmup::new(),
            prepared_page: None,
            return_page: None,
            scene,
            images,
            screen: Screen::new(home),
            retained_pages: Default::default(),
            previous: None,
            leaving_dialog: None,
            outgoing: None,
            search_background: None,
            leaving_search_bg: None,
            leaving_search_overlay: None,
            search_bg_draw: render::PictureHandle::default(),
            search_bg_node: None,
            pending_search_soften: None,
            outgoing_draw: render::OutgoingDraw::default(),
            outgoing_node: None,
            pending_freeze_outgoing: None,
            pending_composite: None,
            composite_failed: false,
            pending_external_video: None,
            search_flight: None,
            last_leave: None,
            fills: 0,
            tab_cache,
            need_snapshot: false,
            generation: 0,
            loading: true,
            fetching: false,
            appending: false,
            mutation: None,
            operation: None,
            optimistic: None,
            request: None,
            extras: None,
            refresh: None,
            tray_stamp: 0,
            tray_view: Value::Null,
            drawer_parent: None,
            notice: None,
            toast_ticket: 0,
            closing_notice: None,
            error: None,
            error_phase: None,
            retry: None,
            toast: None,
            modal: None,
            pending_ts_overlay_dismiss: false,
            build_info: options.build_info,
            fixture: options.fixture,
            updater: update::UpdateController::default(),
            settings,
            auth: snapshot["auth"].clone(),
            session_read: Value::Null,
            settings_io,
            playback_policy,
            reported_rejection: None,
            tasks: Default::default(),
            inbox: Default::default(),
            read_at: now,
            audio_progress_at: None,
            pip: false,
            w: 1.,
            h: 1.,
            dpr: 1.,
            renderer_is_gpu: options.renderer_is_gpu,
            raster_color_type: options.raster_color_type,
            override_dark: options.force_dark,
            system_dark: false,
            reduced: options.reduced_motion,
            coarse: options.coarse,
            retained: None,
            dirty: true,
            rebuild: true,
            scan: true,
            offsets: None,
            clock_origin: now,
            clock_base_ns: None,
            last_clock_ns: 0,
            keyboard: Default::default(),
            last_tick: now,
            active_contact: None,
            pointer: None,
            mouse: (-1., -1.),
            hover: None,
            ts_hover: None,
            last_ts_click_node: None,
            ts_scroll_animating: false,
            scroll_reset_token: 0,
            focus: None,
            editor: Editor::default(),
            pending_ts_text_host_sync: None,
            pending_ts_text_blur: None,
            ts_input_text_cache: None,
            search_suggest_query: String::new(),
            search_suggest_composing: false,
            search_suggest_synced: false,
            search_suggest_direct: false,
            tile_menu_facts: None,
            suggestions: Value::Null,
            suggest_at: None,
            safe: [0.; 4],
            gesture_insets: [0.; 4],
            live_chat,
            player,
            tracks,
            queue,
            media: Media::new(&options.data_dir),
            runtime,
            host,
            tx,
            rx,
            path: options.data_dir,
        };
        #[cfg(any(test, feature = "fixtures"))]
        if options.fixture && app.path.join("fixture-covers").is_dir() {
            app.images
                .set_fixture_cover(&app.path.join("fixture-covers"))?;
        } else if options.fixture && app.path.join("fixture-cover.jpg").is_file() {
            app.images
                .set_fixture_cover(&app.path.join("fixture-cover.jpg"))?;
        }
        let imported_mbx = if let Some(mbx) = options.import_mbx.as_deref() {
            app.import_mbx(mbx)?;
            true
        } else {
            if app.platform.platform_id() != "android" {
                app.extensions_changed();
            }
            false
        };
        if !options.fixture {
            let dir = app.path.clone();
            app.runtime.spawn_blocking(move || {
                crate::updater::cleanup_stale_updates(&dir);
            });
        }
        app.apply_platform_settings(platform_settings);
        app.apply_metrics(engine, metrics);
        if let Some((name, params)) = options.initial_route {
            let destination = crate::bindings::routes::route_name(name)?;
            app.navigate(engine, Route::new(destination, params), true);
        } else if imported_mbx {
            app.navigate(engine, Route::root("plugins"), false);
        } else {
            app.load(false);
        }
        Ok(app)
    }

    #[cfg(test)]
    pub(crate) fn new_for_test(
        path: PathBuf,
        fixture: bool,
        engine: &mut UiEngine,
    ) -> Result<Self> {
        let platform = Box::new(crate::platform::HeadlessPlatform::new(&path));
        let options = LaunchOptions {
            data_dir: path,
            fixture,
            coarse: false,
            reduced_motion: false,
            force_dark: false,
            initial_route: None,
            import_mbx: None,
            raster_color_type: Some(sk::ColorType::RGBA8888),
            renderer_is_gpu: false,
            avif_decoder: None,
            build_info: crate::updater::BuildInfo::desktop(),
        };
        Self::mount(
            engine,
            ViewToken::new(lim_ui_core::ViewportId(0), 1),
            &ViewMetrics::new([1280, 800], 1.0),
            &PlatformSettings::default(),
            options,
            platform,
            WakeupHub::new(),
        )
    }

    pub fn import_mbx(&mut self, file: &Path) -> Result<()> {
        self.platform.import_mbx(file)?;
        self.extensions_changed();
        Ok(())
    }

    pub(crate) fn physical_size(&self) -> [u32; 2] {
        [
            (self.w * self.dpr).round().max(1.0) as u32,
            (self.h * self.dpr).round().max(1.0) as u32,
        ]
    }

    pub(super) fn primary_ts_scroll_id(&self, engine: &UiEngine) -> Option<u32> {
        let sid = self.scene.script.primary_scroll_id()?;
        let store = self.scene.script.scroll_store().borrow();
        let binding = store.get(sid)?;
        if !engine.contains_node(binding.node?) {
            return None;
        }
        matches!(
            binding.state.config().axes,
            lim_scroll::ScrollAxes::Vertical | lim_scroll::ScrollAxes::Both
        )
        .then_some(sid)
    }

    pub(super) fn collect_page_offsets(&self, engine: &UiEngine) -> Offsets {
        let mut offsets = self.scene.offsets();
        if !offsets.contains_key("page")
            && let Some(sid) = self.primary_ts_scroll_id(engine)
        {
            let store = self.scene.script.scroll_store().borrow();
            if let Ok(offset) = store.offset(sid) {
                offsets.insert("page", offset);
            }
        }
        offsets
    }

    pub(super) fn scroll_ts_page_to_top(&mut self, engine: &mut UiEngine) -> bool {
        let Some(sid) = self.primary_ts_scroll_id(engine) else {
            return false;
        };
        let moved = {
            let mut store = self.scene.script.scroll_store().borrow_mut();
            let current_y = store.offset(sid).map_or(0.0, |o| o[1]);
            if current_y <= 0.5 {
                false
            } else {
                let _ = store.scroll_to(sid, engine, [0.0, 0.0]);
                true
            }
        };
        if moved {
            self.scroll_reset_token = self.scroll_reset_token.saturating_add(1);
            self.flush_ts_scroll_events(engine);
            self.moved();
            self.invalidate();
        }
        moved
    }

    fn instant_for_ns(&mut self, now_ns: u64) -> Instant {
        let base = match self.clock_base_ns {
            Some(base) => base,
            None => {
                let elapsed_ns =
                    self.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                let base = now_ns.saturating_sub(elapsed_ns);
                self.clock_base_ns = Some(base);
                self.last_clock_ns = now_ns;
                base
            }
        };
        self.last_clock_ns = self.last_clock_ns.max(now_ns);
        self.clock_origin + Duration::from_nanos(self.last_clock_ns.saturating_sub(base))
    }

    fn current_instant(&self) -> Instant {
        match self.clock_base_ns {
            Some(base) => {
                self.clock_origin + Duration::from_nanos(self.last_clock_ns.saturating_sub(base))
            }
            None => self.clock_origin,
        }
    }

    fn event_instant(&self) -> Instant {
        Instant::now()
            .max(self.current_instant())
            .max(self.last_tick)
    }

    fn instant_to_ns(&self, instant: Instant) -> Option<u64> {
        let base = self.clock_base_ns?;
        let delta = instant.saturating_duration_since(self.clock_origin);
        Some(base.saturating_add(delta.as_nanos().min(u64::MAX as u128) as u64))
    }

    pub(crate) fn background_color(&self) -> sk::Color4f {
        self.retained
            .map_or_else(
                || Palette::new(self.override_dark || self.system_dark).bg,
                |v| v.0.bg,
            )
            .into()
    }

    pub(crate) fn flush_playback_commands(&mut self) {
        #[cfg(target_os = "android")]
        for cmd in self.player.drain_commands() {
            self.platform.push_command(cmd);
        }
    }

    pub(crate) fn has_active_modal(&self) -> bool {
        self.modal.is_some() || self.scene.script.ts_overlay_open()
    }

    fn sync_host_outputs(&mut self, engine: &mut UiEngine) {
        if self.pending_ts_overlay_dismiss {
            self.dismiss_ts_overlay(engine, true);
        }
        self.flush_playback_commands();
        let mut shortcuts = std::mem::take(&mut self.shortcuts);
        shortcuts.sync(self, engine);
        self.shortcuts = shortcuts;
        self.sync_ime_host(engine);
        self.host_io.set_owns_back_navigation(self.can_back());
        self.host_io.set_cursor(if self.pointer_active() {
            HostCursor::Pointer
        } else {
            HostCursor::Default
        });
    }

    fn apply_metrics(&mut self, engine: &mut UiEngine, metrics: &ViewMetrics) {
        self.host_io.set_metrics(*metrics);
        let [w, h] = metrics.logical_size();
        #[cfg(target_os = "android")]
        let rotated =
            (self.w - w).abs() > 1e-3 || (self.dpr - metrics.device_pixel_ratio).abs() > 1e-3;
        self.resize(engine, w, h, metrics.device_pixel_ratio);
        let pad = metrics.view_padding;
        self.set_safe_area(engine, pad.top, pad.right, pad.bottom, pad.left);
        let gest = metrics.system_gesture_insets;
        self.set_gesture_insets(gest.top, gest.right, gest.bottom, gest.left);
        #[cfg(target_os = "android")]
        {
            if self.keyboard.update(metrics.view_insets.bottom, h, rotated) {
                if self.screen.route.name == "search" || self.has_active_modal() {
                    self.invalidate();
                } else {
                    self.dirty = true;
                }
            }
            if self.keyboard.height > 0.0 {
                self.discussion.waiting_ime = None;
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let ime_height = metrics.view_insets.bottom.clamp(0.0, h.max(0.0));
            let prev_ime = self.keyboard.height;
            self.keyboard.height = ime_height;
            if ime_height > 0.0 {
                self.keyboard.last = ime_height;
            }
            if (ime_height - prev_ime).abs() > 1e-3 {
                self.discussion.waiting_ime = None;
                if self.screen.route.name == "search" || self.has_active_modal() {
                    self.invalidate();
                } else {
                    self.dirty = true;
                }
            }
        }
    }

    fn apply_platform_settings(&mut self, settings: &PlatformSettings) {
        if let Some(brightness) = settings.brightness {
            self.set_dark(brightness == Brightness::Dark);
        }
        if let Some(reduced) = settings.reduced_motion {
            self.set_reduced_motion(reduced);
        }
    }

    fn handle_platform_event(&mut self, engine: &mut UiEngine, event: PlatformEvent) -> bool {
        match event {
            PlatformEvent::DocumentResult { request_id, result } => {
                self.document_result(engine, request_id, result);
                true
            }
            PlatformEvent::InstallApkResult {
                request_id,
                status,
                message,
            } => {
                self.handle_install_apk_result(request_id, status, message);
                true
            }
            PlatformEvent::MediaSnapshot(snap) => {
                #[cfg(target_os = "android")]
                {
                    self.player.push_snapshot(snap);
                    let now = self.event_instant();
                    self.poll_media(engine, now);
                    self.dirty || self.rebuild
                }
                #[cfg(not(target_os = "android"))]
                {
                    let st = &mut self.player.status;
                    let pos = snap.base_position_ms.max(0) as u64;
                    let dur = snap.duration_ms.max(0) as u64;
                    let speed = f64::from(snap.speed);
                    let paused = snap.paused();
                    let loading = snap.buffering();
                    let ended = snap.ended();
                    let live = snap.live();
                    let video_ready = snap.video_ready();
                    let audio_only = snap.audio_only();
                    let error =
                        (snap.error_code != 0).then(|| format!("播放失败 ({})", snap.error_code));
                    let changed = st.position_ms != pos
                        || st.duration_ms != dur
                        || st.paused != paused
                        || st.loading != loading
                        || st.ended != ended
                        || st.live != live
                        || st.video_ready != video_ready
                        || st.audio_only != audio_only
                        || (st.speed - speed).abs() > 1e-4
                        || st.error != error
                        || (!snap.stream_info.is_null() && st.stream_info != snap.stream_info);
                    if changed {
                        let structural = st.paused != paused
                            || st.loading != loading
                            || st.ended != ended
                            || st.live != live
                            || st.video_ready != video_ready
                            || st.audio_only != audio_only
                            || st.error != error;
                        st.position_ms = pos;
                        st.duration_ms = dur;
                        st.paused = paused;
                        st.loading = loading;
                        st.ended = ended;
                        st.live = live;
                        st.video_ready = video_ready;
                        st.audio_only = audio_only;
                        st.speed = speed;
                        st.error = error;
                        if !snap.stream_info.is_null() {
                            st.stream_info = snap.stream_info;
                        }
                        if structural {
                            self.invalidate();
                        } else {
                            self.dirty = true;
                        }
                    }
                    changed
                }
            }
            PlatformEvent::MediaSessionAction {
                command,
                position_ms,
            } => {
                use commands::Transport;
                let status = &self.player.status;
                let event = json!({"op":"transport","command":command,
                    "playing":self.media.playing(),
                    "paused":status.paused||status.ended||status.error.is_some(),
                    "next":self.queue.can_next(),"prev":self.queue.can_prev(),
                    "seekable":!status.live&&position_ms>=0});
                let Some(Some(intent)) = self.command::<Option<Transport>>(event) else {
                    return false;
                };
                let (key, payload) = match intent {
                    Transport::Toggle => ("player.toggle", Value::Null),
                    Transport::Next => ("player.next", Value::Null),
                    Transport::Prev => ("player.prev", Value::Null),
                    Transport::Seek => ("player.seek", json!(position_ms as u64)),
                    Transport::Close => ("player.close", Value::Null),
                };
                self.run_command(engine, key, payload);
                true
            }
            PlatformEvent::VideoColorMatrix(matrix) => {
                if self.media.color_matrix != matrix {
                    self.media.color_matrix = matrix;
                    self.dirty = true;
                    true
                } else {
                    false
                }
            }
            PlatformEvent::ExtensionsState(state) => {
                self.apply_extension_reply("state", Ok(state));
                true
            }
            PlatformEvent::ExtensionReply { seq, method, reply } => {
                self.on_extension_reply(engine, seq, method, reply);
                true
            }
            PlatformEvent::EditorSnapshot {
                id,
                revision,
                text,
                base,
                extent,
                comp_start,
                comp_end,
            } => {
                if let Ok(Some(correction)) = self.editable_snapshot_with_engine(
                    Some(engine),
                    id,
                    text,
                    [base, extent],
                    [comp_start, comp_end],
                ) {
                    self.platform.push_command(PlatformCommand::CorrectEditor {
                        id,
                        revision,
                        text: correction.text,
                        base: correction.selection.base as i32,
                        extent: correction.selection.extent as i32,
                        comp_start: correction.composing.map_or(-1, |r| r.start as i32),
                        comp_end: correction.composing.map_or(-1, |r| r.end as i32),
                    });
                }
                self.dirty
            }
            PlatformEvent::EditorFocus { id, focused } => {
                self.platform_editor_focus(engine, id, focused)
            }
            PlatformEvent::ImageMemoryPressure(pressure) => {
                self.images.set_pressure(pressure);
                false
            }
            PlatformEvent::NetworkChanged {
                available,
                unmetered,
                initial,
            } => self.on_network_changed(available, unmetered, initial),
        }
    }

    pub(crate) fn teardown(&mut self, engine: &mut UiEngine) {
        self.wake.detach();
        if let Some(task) = self.request.take() {
            task.abort();
        }
        if let Some(task) = self.extras.take() {
            task.abort();
        }
        self.program_event(json!({"type":"close"}));
        self.tasks.close();
        self.updater.abort_all();
        self.player.stop();
        self.live_chat.disconnect();
        self.prepared_page = None;
        self.return_page = None;
        self.animation = None;
        self.outgoing = None;
        self.search_background = None;
        self.leaving_search_bg = None;
        self.leaving_search_overlay = None;
        self.pending_search_soften = None;
        self.pending_freeze_outgoing = None;
        self.pending_composite = None;
        self.pending_external_video = None;
        self.search_bg_draw.set(None);
        self.outgoing_draw.set(None);
        self.extensions
            .clear_panel_host(&mut self.scene.script.extension_panel_host().borrow_mut());
        let _ = self.scene.teardown(engine);
        self.following.clear();
        let _ = self.discussion.teardown(engine);
        self.closing_modal.cancel();
        let _ = self.overlays.teardown(engine);
    }

    fn invalidate(&mut self) {
        self.prepared_page = None;
        self.dirty = true;
        self.rebuild = true;
    }
    fn offer(
        &mut self,
        text: impl Into<String>,
        label: &'static str,
        action: Action,
        lifetime: u64,
    ) {
        let Some(overlays::Message { ticket, lifetime }) =
            self.overlay(json!({"op":"offer","lifetime":lifetime}))
        else {
            return;
        };
        self.toast = None;
        self.closing_notice = None;
        self.notice = Some(Notice {
            ticket,
            text: text.into(),
            label,
            action,
            expires: crate::motion::now() + Duration::from_millis(lifetime),
        });
        self.scene.sync_notice(true);
        self.invalidate()
    }
    fn dismiss_notice(&mut self) {
        if let Some(old) = self.notice.take() {
            self.overlay::<bool>(json!({"op":"dismiss","ticket":old.ticket}));
            if !self.reduced {
                self.closing_notice = Some(old);
            } else {
                self.closing_notice = None;
            }
            self.scene.sync_notice(false);
            self.invalidate();
        }
    }
    fn notify(&mut self, text: impl Into<String>) {
        self.dismiss_notice();
        let Some(overlays::Message { ticket, lifetime }) = self.overlay(json!({"op":"notify"}))
        else {
            return;
        };
        self.toast_ticket = ticket;
        self.toast = Some((
            text.into(),
            crate::motion::now() + Duration::from_millis(lifetime),
        ));
        self.invalidate()
    }
    fn moved(&mut self) {
        self.prepared_page = None;
        if self.scene.needs_window() {
            self.invalidate()
        }
        self.fills = 0;
        self.scan = true;
        self.dirty = true;
        self.hover = None;
    }
    pub fn resize(&mut self, engine: &mut UiEngine, w: f32, h: f32, dpr: f32) {
        if w < 1. || h < 1. || dpr <= 0. || !(w + h + dpr).is_finite() {
            return;
        }
        if (self.w, self.h, self.dpr) == (w, h, dpr) {
            return;
        }
        let keyboard_resize = self.w == w
            && self.dpr == dpr
            && self.previous.as_ref().is_some_and(|(from, _)| {
                (self.screen.route.name == "search"
                    && (from.name == "search" || crate::chrome_metrics::primary(from)))
                    || (from.name == "search" && crate::chrome_metrics::primary(&self.screen.route))
            });
        if self.w != w || self.dpr != dpr {
            self.search_background = None;
            self.leaving_search_bg = None;
            self.leaving_search_overlay = None;
        }
        if self.w != w {
            self.keyboard.last = self.keyboard.height;
            self.discussion.waiting_ime = None;
        }
        self.w = w;
        self.h = h;
        self.dpr = dpr;
        if self.w <= self.h {
            self.media.locked = false;
        }
        self.return_page = None;
        self.outgoing = None;
        // A host resize can coincide with editing or split view. Keep the
        // search and dock clock through height-only changes.
        if !keyboard_resize {
            self.previous = None;
            self.leaving_search_bg = None;
            self.leaving_search_overlay = None;
        }
        self.leaving_dialog = None;
        // Preserve in-flight fullscreen transitions across OS fullscreen /
        // orientation resizes instead of abruptly aborting them.
        if let Some(media::Transition::Full { from, .. }) = &mut self.media.transition {
            if let Some(rect) = self.animation.as_ref().and_then(|a| a.motion.rect) {
                *from = rect;
            }
            if !self.media.fullscreen {
                *from = [0., 0., w, h];
            } else {
                from[0] = from[0].clamp(0., (w - 1.).max(0.));
                from[1] = from[1].clamp(0., (h - 1.).max(0.));
                from[2] = from[2].clamp(1., (w - from[0]).max(1.));
                from[3] = from[3].clamp(1., (h - from[1]).max(1.));
            }
            self.animation = None;
        } else {
            self.animation = None;
            self.media.transition = None;
        }
        self.pointer_cancel(engine);
        if let Err(e) = engine.set_viewport_size(self.scene.viewport, sk::Size::new(w, h), dpr) {
            self.scene.error = Some(e.into())
        }
        self.invalidate();
    }
    pub fn set_gesture_insets(&mut self, top: f32, right: f32, bottom: f32, left: f32) {
        let clamp = |v: f32| if v.is_finite() { v.max(0.) } else { 0. };
        self.gesture_insets = [clamp(top), clamp(right), clamp(bottom), clamp(left)];
    }
    pub fn set_safe_area(
        &mut self,
        engine: &mut UiEngine,
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
    ) {
        let safe = [top, right, bottom, left].map(|x| x.clamp(0., 256.));
        if safe != self.safe {
            self.pointer_cancel(engine);
            self.safe = safe;
            self.return_page = None;
            self.invalidate()
        }
    }
    pub fn settled(&self) -> bool {
        !self.scene.ui_motions_active()
            && !self.discussion.tabs.active()
            && !self.discussion.panel.active()
            && !(self.screen.route.name == "following" && self.following.loading)
            && self.discussion.thread.as_ref().is_none_or(|v| !v.loading)
            && self.discussion.focused.as_ref().is_none_or(|v| !v.loading)
            && !(self.discussion.grid && self.discussion.emotes.pending)
            && !self.discussion.sending
            && !self.inbox.pending
            && self.previous.is_none()
            && self.closing_modal.get().is_none()
            && !self.overlays.active()
            && !self.fetching
            && self.operation.is_none()
            && !self.appending
            && self.extras.is_none()
            && !self.scene.script.animating()
            && !self.ts_scroll_animating
            && !self
                .scene
                .script
                .motion_store()
                .borrow()
                .wants_next_frame()
            && !self.scene.script.media_images().borrow().animating()
            && !self.scene.script.gallery_surface().borrow().animating()
            && self.media.transition.is_none()
            && !self.images.pending()
            && !self.scene.images_animating()
            && !self.rebuild
    }
    pub fn set_coarse(&mut self, value: bool) {
        if self.coarse != value {
            self.coarse = value;
            self.invalidate()
        }
    }
    pub fn pip(&self) -> bool {
        self.pip
    }
    pub fn set_pip(&mut self, on: bool) {
        if self.pip == on
            || on && (!self.in_stage() || self.player.status.live || !self.platform.supports_pip())
        {
            return;
        }
        self.pip = on;
        self.media.fullscreen = false;
        self.media.locked = false;
        self.media.transition = None;
        self.forget_drawer();
        self.close_modal(true);
        self.media.show();
        self.invalidate()
    }
    pub fn force_dark(&mut self) {
        self.override_dark = true;
        self.invalidate()
    }
    pub fn set_dark(&mut self, value: bool) {
        if self.system_dark != value {
            self.system_dark = value;
            self.invalidate()
        }
    }
    pub fn set_reduced_motion(&mut self, value: bool) {
        if self.reduced != value {
            self.reduced = value;
            self.scene.reduced = value;
            self.return_page = None;
            self.leaving_dialog = None;
            self.leaving_search_bg = None;
            self.leaving_search_overlay = None;
            self.closing_notice = None;
            if value {
                self.closing_modal.cancel();
            }
            self.previous = None;
            self.animation = None;
            self.outgoing = None;
            self.media.transition = None;
            self.invalidate()
        }
    }
    pub fn fullscreen(&self) -> bool {
        self.media.fullscreen
    }
    pub fn video_rect(&self) -> Option<[f32; 4]> {
        self.media.rect
    }
    pub fn can_back(&self) -> bool {
        self.fullscreen()
            || self.pip
            || self.has_active_modal()
            || self.discussion.thread.is_some()
            || self.wants_text()
            || !self.retained_pages.is_empty()
    }
    pub(crate) fn animated(&self) -> bool {
        let fast = self.scene.ui_motions_active()
            || self.discussion.tabs.active()
            || self.discussion.panel.active()
            || self.closing_modal.get().is_some()
            || self.scene.clock.active()
            || self.overlays.active()
            || self.scene.script.animating()
            || self.ts_scroll_animating
            || self
                .scene
                .script
                .motion_store()
                .borrow()
                .wants_next_frame()
            || self.scene.script.media_images().borrow().animating()
            || self.scene.script.gallery_surface().borrow().animating()
            || self.scene.lanes.values().any(|l| l.state.is_animating())
            || self.scene.images_animating()
            || self.media.transition.is_some()
            || self.previous.is_some();
        let status = &self.player.status;
        let playing = self.media.playing() && !status.paused && !status.ended;
        // On Android, decoded video frames arrive on demand via VideoGlImporter's
        // SurfaceTexture.OnFrameAvailableListener, so regular 24/30fps playback
        // must not force continuous 120Hz redraws when no UI animation is active.
        let desktop_video = self.platform.platform_id() != "android" && status.video_ready;
        let continuous =
            playing && self.in_stage() && (self.media.moving_comments || desktop_video);
        fast || continuous
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        let continuous = self.animated();
        let status = &self.player.status;
        let playing_non_continuous =
            self.media.playing() && !status.paused && !status.ended && !continuous;
        let hide = self.can_auto_hide_controls().then(|| {
            self.media.last + Duration::from_millis(if status.live { 2500 } else { 2400 })
        });
        let refresh = (!self.fetching && self.mutation.is_none() && !self.has_active_modal())
            .then_some(self.refresh)
            .flatten();
        let unread = (self.auth["status"] == "authenticated").then_some(self.read_at);
        let ext_stats = self
            .pointer
            .is_none()
            .then_some(self.extensions.next_stats)
            .flatten();
        let audio_progress = playing_non_continuous.then(|| {
            self.audio_progress_at
                .unwrap_or_else(|| self.current_instant() + Duration::from_millis(250))
        });

        [
            self.suggest_at,
            refresh,
            self.discussion.waiting_ime,
            self.notice.as_ref().map(|n| n.expires),
            self.toast.as_ref().map(|t| t.1),
            self.pointer_hold_deadline(),
            hide,
            self.media.timer,
            self.controllers.next_due(self.current_instant()),
            ext_stats,
            self.queue.next_deadline(),
            self.live_chat.next_deadline(),
            unread,
            audio_progress,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// 4-concept scheduling hint separating continuous GPU animation, immediately
    /// ready work, and the earliest future monotonic deadline (returns `IDLE`
    /// with `next_deadline_ns: None` when settled and idle — zero polling).
    pub(crate) fn schedule_hint(&self) -> HostScheduleHint {
        let continuous_redraw = self.animated();
        let has_ready_work = self.dirty || self.rebuild;
        let next_deadline_ns = if continuous_redraw || has_ready_work {
            None
        } else {
            self.next_deadline().and_then(|t| self.instant_to_ns(t))
        };
        HostScheduleHint {
            continuous_redraw,
            has_ready_work,
            next_deadline_ns,
        }
    }

    /// Non-visual async queue draining and due timer dispatch (zero GPU access).
    pub(crate) fn tick_async(&mut self, engine: &mut UiEngine, now: Instant) -> bool {
        self.poll_settings(engine);
        self.poll_extensions(engine, now);
        // A worker may enqueue its next owner continuation immediately after
        // receiving the last one. Bound turns so input and deadlines run too.
        const EVENTS_PER_TICK: usize = 32;
        for index in 0..EVENTS_PER_TICK {
            let Ok(event) = self.rx.try_recv() else {
                break;
            };
            self.receive(engine, event);
            if index + 1 == EVENTS_PER_TICK {
                self.wake.wake();
            }
        }
        if self.tasks.ready() {
            let results = self.tasks.drain();
            if !results.is_empty() {
                self.program_event(json!({"type":"complete","results":results}))
            }
            // Keep draining bounded batches even when the surface is detached.
            // Async completions must not suppress a future monotonic deadline.
            if self.tasks.ready() {
                self.wake.wake();
            }
        }
        self.report_rejection(false);
        if self.images.pending() {
            let failed = self.images.failure_stamp();
            if self.images.poll() {
                self.prepared_page = None;
                self.scan = true;
                self.dirty = true;
            }
            if failed != self.images.failure_stamp()
                && matches!(
                    self.screen.route.name,
                    "detail" | "dynamic" | "comments" | "search" | "image"
                )
            {
                self.invalidate()
            }
        }
        if self.discussion.waiting_ime.is_some_and(|end| now >= end) {
            self.discussion.waiting_ime = None;
            self.invalidate();
        }
        if self.notice.as_ref().is_some_and(|n| now >= n.expires) {
            self.dismiss_notice();
        }
        if self.toast.as_ref().is_some_and(|t| now >= t.1)
            && self
                .overlay::<bool>(json!({"op":"expire","ticket":self.toast_ticket}))
                .unwrap_or(false)
        {
            self.toast = None;
            self.invalidate()
        }
        if self.refresh.is_some_and(|at| now >= at)
            && !self.fetching
            && self.mutation.is_none()
            && !self.has_active_modal()
        {
            self.load(true)
        }
        if self.auth["status"] == "authenticated" && self.read_at <= now {
            self.read_at = now + Duration::from_secs(60);
            self.program_event(json!({"type":"poll"}));
        }
        self.poll_live_chat();
        self.poll_input(engine, now);
        self.poll_media(engine, now);
        let playing_non_continuous = {
            let status = &self.player.status;
            self.media.playing() && !status.paused && !status.ended && !self.animated()
        };
        if playing_non_continuous {
            match self.audio_progress_at {
                Some(at) if now >= at => {
                    self.audio_progress_at = Some(now + Duration::from_millis(250));
                    if self.platform.platform_id() == "android" {
                        self.dirty = true;
                    }
                }
                None => {
                    self.audio_progress_at = Some(now + Duration::from_millis(250));
                }
                Some(_) => {}
            }
        } else {
            self.audio_progress_at = None;
        }
        self.page_discussion();
        self.poll_document();
        self.dirty || self.rebuild
    }

    /// Per-frame visual transition and scroll physics tick invoked in `HostApp::on_frame`.
    pub(crate) fn tick_frame(&mut self, engine: &mut UiEngine, sample: Instant) -> bool {
        let sample = sample.max(self.last_tick);
        let dt = sample
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.1);
        self.last_tick = sample;
        self.tick_async(engine, sample);
        if self.scene.finish_ui_motions()
            | self.discussion.tabs.finish()
            | self.discussion.panel.finish()
        {
            if !self.scene.notice_visible() {
                self.closing_notice = None;
            }
            self.invalidate()
        } else if self.scene.ui_motions_active()
            || self.discussion.tabs.active()
            || self.discussion.panel.active()
        {
            self.dirty = true;
        }
        if let Some(message) = self.scene.glass_notice.take() {
            self.scene.glass_warned = true;
            self.notify(message);
        }
        if self.overlays.finished() {
            self.invalidate()
        } else if self.overlays.active() {
            self.dirty = true;
        }
        let motion_step = self
            .scene
            .script
            .motion_store()
            .borrow_mut()
            .step_all_detailed(engine, dt);
        let has_settled = match motion_step {
            Ok(report) => {
                if report.changed || report.wants_next_frame() {
                    self.dirty = true;
                }
                report.has_settled_events
                    || self
                        .scene
                        .script
                        .motion_store()
                        .borrow()
                        .has_pending_settled()
            }
            Err(e) => {
                self.scene.error = Some(e.into());
                false
            }
        };
        if has_settled {
            match self.scene.script.dispatch_motion_settled(engine) {
                Ok(true) => {
                    self.dirty = true;
                    self.flush_ts_intents(engine);
                }
                Ok(false) => {}
                Err(e) => self.scene.error = Some(e),
            }
        }
        if self
            .closing_modal
            .clear_if_done(self.scene.script.overlay_closing())
        {
            self.discussion.closing = None;
            if self.discussion.composer.is_none() {
                self.discussion.grid = false;
            }
            self.invalidate();
        } else if self.closing_modal.get().is_some() || self.scene.script.overlay_active() {
            self.dirty = true;
        }
        if self.scene.animate(engine, dt) {
            self.moved()
        }
        let ts_scroll_active = match self
            .scene
            .script
            .scroll_store()
            .borrow_mut()
            .step_all(engine, dt)
        {
            Ok(active) => active,
            Err(e) => {
                self.scene.error = Some(e.into());
                false
            }
        };
        let was_ts_scrolling = self.ts_scroll_animating;
        self.ts_scroll_animating = ts_scroll_active;
        if ts_scroll_active || was_ts_scrolling {
            self.moved();
        }
        self.flush_ts_scroll_events(engine);
        if self.scene.animate_images(engine, sample) {
            self.dirty = true;
        }
        match self
            .scene
            .script
            .media_images()
            .borrow_mut()
            .animate(engine, sample, self.reduced)
        {
            Ok(true) => self.dirty = true,
            Ok(false) => {}
            Err(e) => self.scene.error = Some(e),
        }
        match self
            .scene
            .script
            .gallery_surface()
            .borrow_mut()
            .animate(engine, sample, self.reduced)
        {
            Ok(true) => self.dirty = true,
            Ok(false) => {}
            Err(e) => self.scene.error = Some(e),
        }
        if !self.scene.script.gallery_surface().borrow().is_empty() {
            match self
                .scene
                .script
                .gallery_surface()
                .borrow_mut()
                .sync_viewer(engine, &self.scene.viewer)
            {
                Ok(true) => self.dirty = true,
                Ok(false) => {}
                Err(e) => self.scene.error = Some(e),
            }
        }
        if self.scene.script.animating() || self.scene.clock.active() {
            self.dirty = true
        }
        if let Some((_, at)) = &self.previous {
            let gallery = router::is_gallery(&self.screen.route)
                || self
                    .leaving_dialog
                    .as_ref()
                    .is_some_and(|v| router::is_gallery(&v.route));
            let done = if gallery && self.scene.viewer.anchored() {
                !self.scene.viewer.transitioning()
            } else if let Some(flight) = &self.search_flight {
                flight.finished() || crate::motion::elapsed(at) > Duration::from_millis(700)
            } else {
                crate::motion::elapsed(at).as_millis()
                    >= if self.media.transition.is_some() {
                        320
                    } else {
                        160
                    }
            };
            if self.reduced || done {
                self.search_flight = None;
                self.previous = None;
                self.leaving_dialog = None;
                self.leaving_search_bg = None;
                self.leaving_search_overlay = None;
                self.outgoing = None;
                self.animation = None;
                self.invalidate();
            } else {
                self.dirty = true
            }
        }
        self.dirty
    }

    pub(crate) fn maybe_autofill(&mut self, engine: &UiEngine) {
        if self.rebuild
            || self.fills >= 2
            || self.screen.page.next.is_none()
            || self.fetching
            || self.appending
            || self.error.is_some()
            || self.has_active_modal()
        {
            return;
        }
        let lane_id = if self.screen.route.name == "space"
            && router::is_drawer(&self.screen.route)
        {
            "space.relations"
        } else {
            "page"
        };
        let near_end = if let Some(lane) = self.scene.lanes.get(lane_id) {
            lane.state.max_offset()[1] - lane.state.offset()[1] < 420.
        } else {
            self.primary_ts_scroll_id(engine).is_some_and(|sid| {
                self.scene
                    .script
                    .scroll_store()
                    .borrow()
                    .get(sid)
                    .is_some_and(|b| b.state.max_offset()[1] - b.state.offset()[1] < 420.)
            })
        };
        if near_end {
            self.fills += 1;
            self.append();
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.wake.detach();
        if let Some(task) = self.request.take() {
            task.abort()
        }
        if let Some(task) = self.extras.take() {
            task.abort()
        }
        self.tasks.close();
        self.updater.abort_all();
        self.player.stop()
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests;
