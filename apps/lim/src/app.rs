//! Native host and input lifecycle for the mounted TS Signals application.
//! I/O runs on Tokio. Only the window thread may touch QuickJS or retained nodes.
#[cfg(target_os = "android")]
#[path = "android.rs"]
pub(crate) mod android;
mod cover;
#[cfg(target_os = "android")]
mod documents;
#[cfg(target_os = "android")]
mod extensions;
mod gesture;
#[cfg(any(test, target_os = "android"))]
mod ime;
mod input;
mod media;
mod navigation;
mod overlay_motion;
pub(crate) mod popup;
mod render;
#[cfg(not(target_os = "android"))]
mod shortcuts;

use crate::{
    catalog,
    images::Images,
    library,
    model::{Action, Block, Button, Host, Page, Route, call},
    playback::Playback,
    queue::Queue,
    scene::{Offsets, Scene, Target, VP, media_key},
    tracks::Tracks,
    ui::{Palette, Ui},
};
use anyhow::Result;
pub use input::Key;
use input::{Editor, Pointer};
use media::Media;
use miaobb_native_host::HostConfig;
#[cfg(not(target_os = "android"))]
use miaobb_native_host::NativeHost;
use navigation::{Event, Modal, Screen};
use serde_json::{Value, json};
use skia_safe::{self as sk, Rect};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use tokio::{runtime::Runtime, task::AbortHandle};

#[cfg(not(target_os = "android"))]
type UiSender = Sender<Event>;

#[cfg(target_os = "android")]
#[derive(Clone)]
struct UiSender {
    send: Sender<Event>,
    wake: lim_host::HostWakeup,
}
#[cfg(target_os = "android")]
impl UiSender {
    fn send(&self, event: Event) -> std::result::Result<(), mpsc::SendError<Event>> {
        self.send.send(event)?;
        self.wake.wake();
        Ok(())
    }
}

struct Notice {
    text: String,
    label: &'static str,
    action: Action,
    expires: Instant,
}

pub struct App {
    #[cfg(target_os = "android")]
    document: Option<documents::Pending>,
    #[cfg(target_os = "android")]
    extensions: crate::extensions::Extensions,
    prepared_page: Option<sk::Surface>,
    return_page: Option<cover::ReturnPage>,
    scene: Scene,
    images: Images,
    host: Host,
    tx: UiSender,
    rx: Receiver<Event>,
    path: PathBuf,
    screen: Screen,
    stack: Vec<Screen>,
    previous: Option<(Route, Instant)>,
    leaving_dialog: Option<Screen>,
    dialog_motion: popup::DialogMotion,
    outgoing: Option<sk::Picture>,
    last_leave: Option<Instant>,
    fills: u8,
    generation: u64,
    loading: bool,
    fetching: bool,
    appending: bool,
    mutation: Option<(&'static str, Value)>,
    request: Option<AbortHandle>,
    extras: Option<AbortHandle>,
    refresh: Option<Instant>,
    drawer_parent: Option<(String, Offsets)>,
    notice: Option<Notice>,
    error: Option<String>,
    retry: Option<Action>,
    toast: Option<(String, Instant)>,
    modal: Option<Modal>,
    settings: Value,
    auth: Value,
    unread: u64,
    read_at: Instant,
    pip: bool,
    pub(crate) w: f32,
    pub(crate) h: f32,
    dpr: f32,
    override_dark: bool,
    system_dark: bool,
    reduced: bool,
    coarse: bool,
    popup: popup::Popup,
    overlays: overlay_motion::OverlayMotion,
    menu_id: u64,
    animation: Option<render::Animation>,
    retained: Option<(Palette, f32)>,
    dirty: bool,
    rebuild: bool,
    scan: bool,
    offsets: Option<Offsets>,
    last_tick: Instant,
    pointer: Option<Pointer>,
    mouse: (f32, f32),
    hover: Option<Target>,
    focus: Option<usize>,
    #[cfg(any(test, target_os = "android"))]
    ime: lim_input::ImeSession,
    #[cfg(target_os = "android")]
    wake: lim_host::HostWakeupController,
    #[cfg(target_os = "android")]
    contacts: lim_input::PointerNormalizer,
    editor: Editor,
    pull: f32,
    suggest_at: Option<Instant>,
    last_draw: Instant,
    safe: [f32; 4],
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
    pub fn new(path: PathBuf, fixture: bool) -> Result<Self> {
        anyhow::ensure!(
            !fixture || cfg!(any(test, feature = "fixtures")),
            "fixture support was not compiled in"
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();
        let config = HostConfig {
            data_dir: path.clone(),
            platform: if cfg!(target_os = "android") {
                "android"
            } else {
                "desktop"
            }
            .into(),
            source_mode: fixture.then(|| "fixture".into()),
        };
        #[cfg(target_os = "android")]
        let host = runtime.block_on(android::new_host(config))?;
        #[cfg(not(target_os = "android"))]
        let host = runtime.block_on(NativeHost::new(config))?;
        let snapshot = runtime.block_on(host.dispatch("app.getCoreSnapshot", json!({})))?;
        let settings = snapshot["settings"].clone();
        let mut home = Route::root("home");
        if settings["showHomeCategories"] == true && settings["lastFeedCategory"].is_string() {
            home.params = json!({"category":settings["lastFeedCategory"]});
        }
        let (tx, rx) = mpsc::channel();
        #[cfg(target_os = "android")]
        let wake = lim_host::HostWakeupController::new(lim_host::ViewToken::new(VP, 1), None);
        #[cfg(target_os = "android")]
        let tx = UiSender {
            send: tx,
            wake: wake.handle(),
        };
        let now = Instant::now();
        let mut scene = Scene::new()?;
        let mut app = Self {
            #[cfg(target_os = "android")]
            document: None,
            #[cfg(target_os = "android")]
            extensions: Default::default(),
            popup: popup::Popup::new(&mut scene.engine),
            dialog_motion: popup::DialogMotion::new(&mut scene.engine),
            overlays: overlay_motion::OverlayMotion::new(&mut scene.engine),
            menu_id: 0,
            animation: None,
            prepared_page: None,
            return_page: None,
            scene,
            images: Images::new(handle.clone())?,
            screen: Screen::new(home),
            stack: vec![],
            previous: None,
            leaving_dialog: None,
            outgoing: None,
            last_leave: None,
            fills: 0,
            generation: 0,
            loading: true,
            fetching: false,
            appending: false,
            mutation: None,
            request: None,
            extras: None,
            refresh: None,
            drawer_parent: None,
            notice: None,
            error: None,
            retry: None,
            toast: None,
            modal: None,
            settings,
            auth: snapshot["auth"].clone(),
            unread: 0,
            read_at: now,
            pip: false,
            w: 1.,
            h: 1.,
            dpr: 1.,
            override_dark: false,
            system_dark: false,
            reduced: false,
            coarse: cfg!(target_os = "android"),
            retained: None,
            dirty: true,
            rebuild: true,
            scan: true,
            offsets: None,
            last_tick: now,
            pointer: None,
            mouse: (-1., -1.),
            hover: None,
            focus: None,
            #[cfg(any(test, target_os = "android"))]
            ime: lim_input::ImeSession::new(lim_input::InputViewToken::new(1, 1)),
            #[cfg(target_os = "android")]
            contacts: Default::default(),
            #[cfg(target_os = "android")]
            wake,
            editor: Editor::default(),
            pull: 0.,
            suggest_at: None,
            last_draw: now,
            safe: [0.; 4],
            live_chat: Default::default(),
            player: Playback::new(host.clone(), handle.clone()),
            tracks: Tracks::new(host.clone(), handle.clone()),
            queue: Queue::new(host.clone(), handle),
            media: Media::new(&path),
            runtime,
            host,
            tx,
            rx,
            path,
        };
        #[cfg(any(test, feature = "fixtures"))]
        if fixture && app.path.join("fixture-cover.jpg").is_file() {
            app.images
                .set_fixture_cover(&app.path.join("fixture-cover.jpg"))?;
        }
        app.load(false);
        Ok(app)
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
        self.toast = None;
        self.notice = Some(Notice {
            text: text.into(),
            label,
            action,
            expires: Instant::now() + Duration::from_millis(lifetime),
        });
        self.invalidate()
    }
    fn notify(&mut self, text: impl Into<String>) {
        self.notice = None;
        self.toast = Some((text.into(), Instant::now() + Duration::from_secs(3)));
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
    pub fn resize(&mut self, w: f32, h: f32, dpr: f32) {
        if w < 1. || h < 1. || dpr <= 0. || !(w + h + dpr).is_finite() {
            return;
        }
        if (self.w, self.h, self.dpr) == (w, h, dpr) {
            return;
        }
        self.w = w;
        self.h = h;
        self.dpr = dpr;
        self.return_page = None;
        self.outgoing = None;
        self.previous = None;
        self.leaving_dialog = None;
        self.animation = None;
        self.pointer_cancel();
        self.media.transition = None;
        if let Err(e) = self
            .scene
            .engine
            .set_viewport_size(VP, sk::Size::new(w, h), dpr)
        {
            self.scene.error = Some(e.into())
        }
        self.invalidate();
    }
    pub fn set_safe_area(&mut self, top: f32, right: f32, bottom: f32, left: f32) {
        let safe = [top, right, bottom, left].map(|x| x.max(0.).min(256.));
        if safe != self.safe {
            self.safe = safe;
            self.return_page = None;
            self.invalidate()
        }
    }
    pub fn settled(&self) -> bool {
        !self.popup.active()
            && !self.overlays.active()
            && !self.fetching
            && !self.appending
            && self.extras.is_none()
            && !self.scene.script.animating()
            && self.media.transition.is_none()
            && !self.images.pending()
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
            || on && (!self.in_stage() || self.player.status.live || cfg!(target_os = "android"))
        {
            return;
        }
        self.pip = on;
        self.media.fullscreen = false;
        self.media.transition = None;
        self.modal = None;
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
            self.return_page = None;
            self.leaving_dialog = None;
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
            || self.modal.is_some()
            || self.editor.active
            || !self.stack.is_empty()
    }
    pub fn next_tick(&self) -> Duration {
        let fast = self.popup.active()
            || self.scene.clock.active()
            || self.overlays.active()
            || self.scene.script.animating()
            || self.scene.lanes.values().any(|l| l.state.is_animating())
            || self.media.transition.is_some()
            || self.previous.is_some();
        let status = &self.player.status;
        let playing = self.media.playing() && !status.paused && !status.ended;
        let continuous = playing
            && self.in_stage()
            && (self.media.moving_comments || (!cfg!(target_os = "android") && status.video_ready));
        #[cfg(target_os = "android")]
        if self.wake.is_signalled() {
            return Duration::from_millis(1);
        }
        let poll = Duration::from_millis(if self.dirty {
            1
        } else if fast || continuous {
            16
        } else if self.fetching
            || self.mutation.is_some()
            || self.images.pending()
            || self.pointer.is_some()
            || status.loading
        {
            24
        } else if self.media.playing() {
            80
        } else if cfg!(target_os = "android") {
            240
        } else {
            120
        });
        let now = Instant::now();
        [self.suggest_at, self.refresh]
            .into_iter()
            .flatten()
            .filter(|t| *t > now)
            .fold(poll, |d, t| d.min(t.saturating_duration_since(now)))
    }
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;
        #[cfg(target_os = "android")]
        self.wake.clear_signal();
        #[cfg(target_os = "android")]
        self.poll_extensions(now);
        while let Ok(e) = self.rx.try_recv() {
            self.receive(e)
        }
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
        if self.notice.as_ref().is_some_and(|n| now >= n.expires) {
            self.notice = None;
            self.invalidate()
        }
        if self.toast.as_ref().is_some_and(|t| now >= t.1) {
            self.toast = None;
            self.invalidate()
        }
        if self.overlays.finished() {
            self.invalidate()
        } else if self.overlays.active() {
            self.dirty = true;
        }
        let closing = self.popup.closing().is_some();
        if self.popup.finished() {
            if closing {
                self.invalidate()
            } else {
                // The entering controls are already mounted and hit-testable.
                // Sample the final slots without remounting the whole route.
                self.dirty = true
            }
        } else if self.popup.active() {
            self.dirty = true
        }
        if self.scene.animate(dt) {
            self.moved()
        }
        if self.scene.script.animating() || self.scene.clock.active() {
            self.dirty = true
        }
        if let Some((_, at)) = &self.previous {
            if self.reduced
                || at.elapsed().as_millis()
                    >= if self.media.transition.is_some() {
                        320
                    } else {
                        160
                    }
            {
                self.previous = None;
                self.leaving_dialog = None;
                self.outgoing = None;
                self.animation = None;
                self.invalidate();
            } else {
                self.dirty = true
            }
        }
        if self.refresh.is_some_and(|at| now >= at)
            && !self.fetching
            && self.mutation.is_none()
            && self.modal.is_none()
        {
            self.load(true)
        }
        if self.read_at <= now {
            self.read_at = now + Duration::from_secs(60);
            if self.settings["showMessagesNav"] == true && self.auth["status"] == "authenticated" {
                let (host, tx) = (self.host.clone(), self.tx.clone());
                self.runtime.spawn(async move {
                    if let Ok(v) = call(&host, "messages.unread", json!({})).await {
                        let _ = tx.send(Event::Unread(v));
                    }
                });
            }
        }
        if self.screen.route.name != "live" {
            self.live_chat.disconnect();
        } else if self.live_chat.poll(
            &self.host,
            self.runtime.handle(),
            &self.screen.route,
            std::rc::Rc::make_mut(&mut self.screen.page),
        ) {
            self.invalidate()
        }
        self.poll_input(now);
        self.poll_media(now);
        #[cfg(target_os = "android")]
        self.poll_document();
        if !self.rebuild
            && self.fills < 2
            && self.screen.page.next.is_some()
            && !self.fetching
            && !self.appending
            && self.error.is_none()
            && self.modal.is_none()
            && self
                .scene
                .lanes
                .get("page")
                .is_some_and(|l| l.state.max_offset()[1] - l.state.offset()[1] < 420.)
        {
            self.fills += 1;
            self.append();
        }
        self.dirty
    }
}
impl Drop for App {
    fn drop(&mut self) {
        #[cfg(target_os = "android")]
        self.wake.invalidate();
        if let Some(task) = self.request.take() {
            task.abort()
        }
        if let Some(task) = self.extras.take() {
            task.abort()
        }
        self.save_effects();
        self.player.stop()
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests;
