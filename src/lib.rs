//! Static application assembly. Platform runners own the engine between callbacks.
use lim_a11y::{A11yTree, accesskit::TreeUpdate};
use lim_a11y_rquickjs::A11yAdapterStore;
use lim_app_interaction::{
    A11yTreeAccess, AppInteraction, EngineAccess, InteractionConfig, InteractionIntent,
    InteractionSink,
};
#[cfg(feature = "clipboard")]
use lim_clipboard::ClipboardBackend;
#[cfg(feature = "codecs")]
use lim_codecs_rquickjs::CodecsAdapterStore;
#[cfg(feature = "fetch")]
use lim_fetch_rquickjs::{FetchAdapterStore, FetchDrainBudget};
#[cfg(feature = "fs")]
use lim_fs_rquickjs::FsAdapterStore;
use lim_host::{
    EventResult, FrameTiming, GpuImportContext, HostApp, HostCursor, HostError, HostEvent,
    HostImeCommand, HostIo, HostScheduleHint, HostTextMenuCommand, HostWakeup, HostWindowCommand,
    PlatformSettings, ViewMetrics, ViewToken,
};
use lim_host_rquickjs::{HostIoHooks, with_swapped_engine};
#[cfg(feature = "image")]
use lim_image_rquickjs::ImageAdapterStore;
#[cfg(feature = "motion")]
use lim_motion_rquickjs::MotionAdapterStore;
#[cfg(feature = "router")]
use lim_router_rquickjs::RouterAdapterStore;
use lim_rquickjs::rquickjs::{Ctx, Function, Object};
use lim_rquickjs::{BindingError, EngineHandle, EnginePhase, LimJsRuntime};
use lim_scroll_rquickjs::ScrollAdapterStore;
#[cfg(feature = "storage")]
use lim_storage_rquickjs::StorageAdapterStore;
#[cfg(feature = "timer")]
use lim_timer_rquickjs::TimerAdapterStore;
use lim_ui_core::{EngineError, NodeId, UiEngine, skia_safe as sk, taffy};
#[cfg(any(
    feature = "codecs",
    feature = "fetch",
    feature = "fs",
    feature = "image",
    feature = "storage"
))]
use std::sync::Arc;
use std::{cell::RefCell, rc::Rc};

#[cfg(any(feature = "storage", feature = "fs"))]
const APP_ID: &str = "com.lim.starter";

fn fail(e: impl std::fmt::Display) -> HostError {
    HostError::Window(e.to_string())
}

#[cfg(feature = "codecs")]
fn create_codecs_store(headless_audio: bool) -> CodecsAdapterStore {
    #[cfg(target_os = "macos")]
    {
        CodecsAdapterStore::with_backend_factory(Arc::new(
            lim_codecs_apple::AppleMediaBackendFactory {
                headless_audio,
                prefer_gpu_import: cfg!(feature = "macos-metal"),
            },
        ))
    }
    #[cfg(target_os = "android")]
    {
        let _ = headless_audio;
        CodecsAdapterStore::with_backend_factory(Arc::new(
            lim_codecs_android::AndroidMediaBackendFactory::new(
                lim_codecs_android::global_android_codec_bridge().clone(),
            ),
        ))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = headless_audio;
        CodecsAdapterStore::with_backend_factory(Arc::new(
            lim_codecs_web::WebMediaBackendFactory::new(
                lim_codecs_web::global_web_codecs_bridge().clone(),
            ),
        ))
    }
    #[cfg(not(any(target_os = "macos", target_os = "android", target_arch = "wasm32")))]
    {
        let _ = headless_audio;
        CodecsAdapterStore::new()
    }
}

struct Script {
    engine: EngineHandle,
    vm: LimJsRuntime,
    #[cfg(feature = "clipboard")]
    clipboard: Rc<RefCell<Box<dyn ClipboardBackend>>>,
}

impl Script {
    fn call<T>(
        &self,
        f: impl for<'js> FnOnce(Ctx<'js>, Object<'js>) -> lim_rquickjs::rquickjs::Result<T>,
    ) -> Result<T, BindingError> {
        let _phase = self.engine.enter_phase(EnginePhase::Script)?;
        let value = self.vm.with_ctx(|ctx| {
            ctx.globals()
                .get("__app")
                .and_then(|app| f(ctx.clone(), app))
                .map_err(|e| lim_host_rquickjs::decode_js_error(&ctx, e))
        })?;
        drop(_phase);
        self.vm.drain_jobs()?;
        Ok(value)
    }

    fn mount(
        &self,
        view: ViewToken,
        root: NodeId,
        size: [f32; 2],
        dpr: f32,
        reduced: bool,
    ) -> Result<(), BindingError> {
        self.call(|ctx, app| {
            let mount: Function = app.get("mount")?;
            mount.call((
                view.viewport.0,
                self.engine.wrap_node_id(&ctx, root)?,
                size[0],
                size[1],
                dpr,
                reduced,
            ))
        })
    }

    fn run(&self, name: &str) -> Result<(), BindingError> {
        self.call(|_, app| {
            let hook: Function = app.get(name)?;
            hook.call(())
        })
    }

    fn try_run_bool(&self, name: &str) -> Result<bool, BindingError> {
        self.call(|_, app| {
            let hook: Option<Function> = app.get(name)?;
            match hook {
                Some(f) => Ok(f.call::<_, Option<bool>>(())?.unwrap_or(false)),
                None => Ok(false),
            }
        })
    }
}

impl InteractionSink for Script {
    type Error = BindingError;
    fn dispatch(&mut self, intent: InteractionIntent<'_>) -> Result<bool, BindingError> {
        match intent {
            InteractionIntent::KeyShortcut(_) => Ok(false),
            InteractionIntent::A11yAction(action) => {
                let handled = {
                    let _phase = self.engine.enter_phase(EnginePhase::Script)?;
                    self.vm.with_ctx(|ctx| {
                        lim_a11y_rquickjs::dispatch_resolved_action_in_ctx(
                            &ctx,
                            &self.engine,
                            action,
                        )
                    })?
                };
                self.run("flush")?;
                Ok(handled)
            }
            other => self.call(|ctx, app| {
                let outcome = lim_app_interaction_rquickjs::dispatch_standard_intent_in_ctx(
                    &ctx,
                    &app,
                    &self.engine,
                    &other,
                )?;
                let flush: Function = app.get("flush")?;
                let _: () = flush.call(())?;
                Ok(outcome.is_some_and(|o| o.handled))
            }),
        }
    }
    #[cfg(feature = "clipboard")]
    fn read_clipboard_text(&mut self) -> Option<String> {
        match self.clipboard.borrow().read_text() {
            Ok(text) => text,
            Err(e) => {
                eprintln!("Clipboard read failed: {e}");
                None
            }
        }
    }
}

struct Access<'a>(&'a EngineHandle);

impl EngineAccess for Access<'_> {
    type Error = BindingError;

    fn with_engine<R>(
        &self,
        f: impl FnOnce(&mut UiEngine) -> Result<R, EngineError>,
    ) -> Result<R, Self::Error> {
        self.0.with_engine(f)
    }
}

struct A11yStoreAccess<'a>(&'a Rc<RefCell<A11yAdapterStore>>);

impl A11yTreeAccess for A11yStoreAccess<'_> {
    fn with_a11y_tree<R>(&self, f: impl FnOnce(&A11yTree) -> R) -> R {
        f(self.0.borrow().tree())
    }

    fn with_a11y_tree_mut<R>(&self, f: impl FnOnce(&mut A11yTree) -> R) -> R {
        f(self.0.borrow_mut().tree_mut())
    }
}

struct Session {
    script: Script,
    input: AppInteraction,
    io: Rc<RefCell<HostIo>>,
    scrolls: Rc<RefCell<ScrollAdapterStore>>,
    a11y: Rc<RefCell<A11yAdapterStore>>,
    dpr: f32,
    #[cfg(feature = "motion")]
    motions: Rc<RefCell<MotionAdapterStore>>,
    #[cfg(feature = "codecs")]
    codecs: Rc<RefCell<CodecsAdapterStore>>,
    #[cfg(all(target_os = "macos", feature = "macos-metal", feature = "codecs"))]
    apple_metal_gpu: lim_codecs_apple::AppleMetalGpuBridge,
    #[cfg(feature = "timer")]
    timers: Rc<RefCell<TimerAdapterStore>>,
    #[cfg(feature = "router")]
    _routers: Rc<RefCell<RouterAdapterStore>>,
    #[cfg(feature = "image")]
    images: Rc<RefCell<ImageAdapterStore>>,
    #[cfg(feature = "fetch")]
    fetches: Rc<RefCell<FetchAdapterStore>>,
    #[cfg(feature = "storage")]
    storages: Rc<RefCell<StorageAdapterStore>>,
    #[cfg(feature = "fs")]
    fs_store: Rc<RefCell<FsAdapterStore>>,
    last: Option<u64>,
    active: bool,
}

impl Session {
    fn new(
        view: ViewToken,
        metrics: &ViewMetrics,
        headless_audio: bool,
        wakeup: Option<&HostWakeup>,
    ) -> Result<Self, HostError> {
        let _ = headless_audio;
        let dpr = metrics.device_pixel_ratio;
        let texts = Rc::new(RefCell::new(lim_text_rquickjs::TextAdapterStore::new()));
        texts
            .borrow_mut()
            .register_font_bytes(include_bytes!("../assets/Inter-Regular.ttf"))
            .map_err(fail)?;
        let engine = EngineHandle::new(UiEngine::new());
        let vm = LimJsRuntime::new(engine.clone()).map_err(fail)?;
        let mut input = AppInteraction::new(
            view.viewport,
            metrics.logical_size(),
            dpr,
            InteractionConfig::default(),
        )
        .map_err(fail)?;
        input.set_view_token(view.to_input_view_token());
        let mut host_io = HostIo::new(input.view_token());
        host_io.set_metrics(*metrics);
        let io = Rc::new(RefCell::new(host_io));
        let scrolls = Rc::new(RefCell::new(ScrollAdapterStore::new()));
        let a11y = Rc::new(RefCell::new(A11yAdapterStore::new(view.viewport, "LIM")));
        #[cfg(feature = "motion")]
        let motions = Rc::new(RefCell::new(MotionAdapterStore::new()));
        #[cfg(feature = "codecs")]
        let codecs = Rc::new(RefCell::new(create_codecs_store(headless_audio)));
        #[cfg(feature = "timer")]
        let timers = Rc::new(RefCell::new(TimerAdapterStore::new(0)));
        #[cfg(feature = "router")]
        let routers = Rc::new(RefCell::new(RouterAdapterStore::new()));
        #[cfg(feature = "image")]
        let images = Rc::new(RefCell::new(ImageAdapterStore::new()));
        #[cfg(feature = "fetch")]
        let fetches = Rc::new(RefCell::new(FetchAdapterStore::new()));
        #[cfg(feature = "storage")]
        let storages = Rc::new(RefCell::new(StorageAdapterStore::new(
            lim_storage::PlatformStorageBackend::new(APP_ID).map_err(fail)?,
        )));
        #[cfg(feature = "fs")]
        let fs_store = Rc::new(RefCell::new(FsAdapterStore::new(
            lim_fs::PlatformFsBackend::for_app(APP_ID).map_err(fail)?,
        )));
        #[cfg(feature = "clipboard")]
        let clipboard: Rc<RefCell<Box<dyn ClipboardBackend>>> = Rc::new(RefCell::new(Box::new(
            lim_clipboard::PlatformClipboard::new(),
        )));
        {
            let _phase = engine.enter_phase(EnginePhase::Script).map_err(fail)?;
            let reg_open = Rc::clone(input.registry());
            let reg_sync = Rc::clone(input.registry());
            let reg_close = Rc::clone(input.registry());
            let host_hooks = HostIoHooks {
                on_ime_open: Some(Rc::new(move || {
                    reg_open.borrow_mut().mark_caret_blink_dirty();
                })),
                on_ime_sync: Some(Rc::new(move || {
                    reg_sync.borrow_mut().mark_caret_blink_dirty();
                })),
                on_ime_close: Some(Rc::new(move || {
                    let mut r = reg_close.borrow_mut();
                    r.mark_caret_blink_dirty();
                    r.clear_auto_scroll();
                })),
            };

            vm.with_ctx(|ctx| -> lim_rquickjs::rquickjs::Result<()> {
                lim_host_rquickjs::install(&ctx, io.clone(), host_hooks)?;
                lim_app_interaction_rquickjs::install(
                    &ctx,
                    engine.clone(),
                    input.registry().clone(),
                )?;
                lim_text_rquickjs::install(&ctx, engine.clone(), texts)?;
                lim_scroll_rquickjs::install(&ctx, engine.clone(), scrolls.clone())?;
                lim_a11y_rquickjs::install(&ctx, engine.clone(), a11y.clone())?;
                #[cfg(feature = "motion")]
                lim_motion_rquickjs::install(&ctx, engine.clone(), motions.clone())?;
                #[cfg(feature = "codecs")]
                lim_codecs_rquickjs::install(&ctx, engine.clone(), codecs.clone())?;
                #[cfg(feature = "timer")]
                lim_timer_rquickjs::install(&ctx, timers.clone())?;
                #[cfg(feature = "router")]
                lim_router_rquickjs::install(&ctx, engine.clone(), routers.clone())?;
                #[cfg(feature = "image")]
                lim_image_rquickjs::install(&ctx, engine.clone(), images.clone())?;
                #[cfg(feature = "fetch")]
                lim_fetch_rquickjs::install(&ctx, fetches.clone())?;
                #[cfg(feature = "storage")]
                lim_storage_rquickjs::install(&ctx, storages.clone())?;
                #[cfg(feature = "fs")]
                lim_fs_rquickjs::install(&ctx, fs_store.clone())?;
                #[cfg(feature = "text-input")]
                lim_text_input_rquickjs::install(
                    &ctx,
                    Rc::new(RefCell::new(
                        lim_text_input_rquickjs::TextInputAdapterStore::new(),
                    )),
                )?;
                #[cfg(feature = "liquid-glass")]
                lim_liquid_glass_rquickjs::install(
                    &ctx,
                    engine.clone(),
                    Rc::new(RefCell::new(
                        lim_liquid_glass_rquickjs::LiquidGlassAdapterStore::new(),
                    )),
                )?;
                #[cfg(feature = "clipboard")]
                lim_clipboard_rquickjs::install(&ctx, clipboard.clone(), None)?;
                #[cfg(feature = "haptics")]
                lim_haptics_rquickjs::install(
                    &ctx,
                    Rc::new(RefCell::new(lim_haptics::PlatformHaptics::new())),
                )?;
                Ok(())
            })
            .map_err(fail)?;
        }
        vm.eval::<()>(include_str!(concat!(env!("OUT_DIR"), "/app.js")))
            .map_err(fail)?;
        vm.drain_jobs().map_err(fail)?;
        let mut session = Self {
            script: Script {
                engine,
                vm,
                #[cfg(feature = "clipboard")]
                clipboard,
            },
            input,
            io,
            scrolls,
            a11y,
            dpr,
            #[cfg(feature = "motion")]
            motions,
            #[cfg(feature = "codecs")]
            codecs,
            #[cfg(all(target_os = "macos", feature = "macos-metal", feature = "codecs"))]
            apple_metal_gpu: lim_codecs_apple::AppleMetalGpuBridge::new(),
            #[cfg(feature = "timer")]
            timers,
            #[cfg(feature = "router")]
            _routers: routers,
            #[cfg(feature = "image")]
            images,
            #[cfg(feature = "fetch")]
            fetches,
            #[cfg(feature = "storage")]
            storages,
            #[cfg(feature = "fs")]
            fs_store,
            last: None,
            active: false,
        };
        if let Some(w) = wakeup {
            session.attach_wakeup(w);
        }
        Ok(session)
    }

    fn attach_wakeup(&mut self, wakeup: &HostWakeup) {
        #[cfg(any(
            feature = "codecs",
            feature = "fetch",
            feature = "fs",
            feature = "image",
            feature = "storage"
        ))]
        let hook: Arc<dyn Fn() + Send + Sync> = {
            let w = wakeup.clone();
            Arc::new(move || {
                let _ = w.wake();
            })
        };
        #[cfg(not(any(
            feature = "codecs",
            feature = "fetch",
            feature = "fs",
            feature = "image",
            feature = "storage"
        )))]
        let _ = wakeup;
        #[cfg(feature = "image")]
        self.images.borrow_mut().set_wakeup_hook(Some(hook.clone()));
        #[cfg(feature = "fetch")]
        self.fetches
            .borrow_mut()
            .set_wakeup_hook(Some(hook.clone()));
        #[cfg(feature = "storage")]
        self.storages.borrow().set_wakeup_hook(Some(hook.clone()));
        #[cfg(feature = "fs")]
        self.fs_store.borrow().set_wakeup_hook(Some(hook.clone()));
        #[cfg(feature = "codecs")]
        self.codecs.borrow_mut().set_wakeup_hook(Some(hook));
    }

    fn step_async(&mut self, engine: &mut UiEngine, now_ns: u64) -> Result<bool, HostError> {
        let _ = now_ns;
        #[allow(unused_mut)]
        let mut dispatched = 0usize;
        #[cfg(feature = "image")]
        {
            if self.images.borrow_mut().step_all(engine).map_err(fail)? {
                dispatched += 1;
            }
        }
        let handle = self.script.engine.clone();
        let script_events = with_swapped_engine(&handle, engine, || {
            let _phase = self.script.engine.enter_phase(EnginePhase::Script)?;
            let count = self.script.vm.with_ctx(|ctx| {
                #[allow(unused_mut)]
                let mut total = 0usize;
                #[cfg(feature = "timer")]
                {
                    total += lim_timer_rquickjs::step_and_dispatch_in_ctx(
                        &ctx,
                        &self.timers,
                        now_ns,
                        64,
                    )
                    .map_err(|e| lim_host_rquickjs::decode_js_error(&ctx, e))?;
                }
                #[cfg(feature = "image")]
                {
                    total += lim_image_rquickjs::dispatch_events_in_ctx(&ctx, &self.images, 64)
                        .map_err(|e| lim_host_rquickjs::decode_js_error(&ctx, e))?;
                }
                #[cfg(feature = "fetch")]
                {
                    total += lim_fetch_rquickjs::step_and_dispatch_in_ctx(
                        &ctx,
                        &self.fetches,
                        FetchDrainBudget::default(),
                    )
                    .map_err(|e| lim_host_rquickjs::decode_js_error(&ctx, e))?;
                }
                #[cfg(feature = "storage")]
                {
                    total += lim_storage_rquickjs::dispatch_events_in_ctx(&ctx, &self.storages, 64)
                        .map_err(|e| lim_host_rquickjs::decode_js_error(&ctx, e))?;
                }
                #[cfg(feature = "fs")]
                {
                    total += lim_fs_rquickjs::dispatch_events_in_ctx(&ctx, &self.fs_store, 64)
                        .map_err(|e| lim_host_rquickjs::decode_js_error(&ctx, e))?;
                }
                #[cfg(not(any(
                    feature = "timer",
                    feature = "image",
                    feature = "fetch",
                    feature = "storage",
                    feature = "fs"
                )))]
                let _ = ctx;
                Ok::<usize, BindingError>(total)
            })?;
            drop(_phase);
            self.script.vm.drain_jobs()?;
            if count > 0 {
                self.script.run("flush")?;
            }
            Ok::<usize, BindingError>(count)
        })?;
        dispatched += script_events;
        Ok(dispatched > 0)
    }

    fn event(&mut self, event: HostEvent) -> Result<EventResult, HostError> {
        let engine = self.script.engine.clone();
        let e = &Access(&engine);
        let tree = &A11yStoreAccess(&self.a11y);
        let io = &self.io;
        let scrolls = &self.scrolls;
        let sink = &mut self.script;
        let input = &mut self.input;
        let result = |handled| {
            if handled {
                EventResult::HANDLED_REDRAW
            } else {
                EventResult::IGNORED
            }
        };
        match event {
            HostEvent::Pointer(ev) => input.on_pointer_event(e, io, scrolls, sink, &ev),
            HostEvent::Key(ev) => input.on_key_event(e, io, scrolls, tree, sink, &ev),
            HostEvent::Ime(ev) => input.on_ime_event(io, sink, &ev),
            HostEvent::TextMenu(ev) => input.on_text_menu_event(io, sink, &ev).map(result),
            HostEvent::A11yAction(req) => input
                .on_a11y_action(e, scrolls, tree, sink, &req)
                .map(result),
            HostEvent::WindowStateChanged(state) => {
                io.borrow_mut().apply_window_state(state);
                Ok(EventResult::REDRAW)
            }
            HostEvent::WindowCommandResult(outcome) => {
                io.borrow_mut().push_window_outcome(outcome);
                Ok(EventResult::IGNORED)
            }
            HostEvent::BackRequested => Ok(result(sink.try_run_bool("onBack").map_err(fail)?)),
            HostEvent::Focused(false) | HostEvent::Occluded(true) | HostEvent::CloseRequested => {
                input.cancel_all_inputs(e, io, scrolls, tree, sink, self.last.unwrap_or_default());
                if matches!(event, HostEvent::CloseRequested) {
                    #[cfg(feature = "fetch")]
                    self.fetches.borrow_mut().cancel_all();
                    #[cfg(feature = "timer")]
                    self.timers.borrow_mut().clear();
                    #[cfg(feature = "image")]
                    self.images.borrow_mut().clear_all();
                    sink.run("unmount").map_err(fail)?;
                }
                Ok(EventResult::IGNORED)
            }
            _ => Ok(EventResult::IGNORED),
        }
        .map_err(fail)
    }

    fn schedule_hint(&self) -> HostScheduleHint {
        #[allow(unused_mut)]
        let mut has_ready_work = false;
        #[cfg(feature = "image")]
        {
            has_ready_work |= self.images.borrow().has_completed_events();
        }
        #[cfg(feature = "fetch")]
        {
            has_ready_work |= self.fetches.borrow().has_pending();
        }
        #[cfg(feature = "storage")]
        {
            has_ready_work |= self.storages.borrow().has_pending();
        }
        #[cfg(feature = "fs")]
        {
            has_ready_work |= self.fs_store.borrow().has_pending();
        }
        #[cfg(feature = "timer")]
        let next_deadline_ns = self.timers.borrow_mut().next_deadline_ns();
        #[cfg(not(feature = "timer"))]
        let next_deadline_ns = None;

        HostScheduleHint {
            continuous_redraw: self.active,
            has_ready_work,
            next_deadline_ns,
        }
    }
}

/// Top-level LIM [`HostApp`] assembled statically from the Cargo features enabled in this crate.
#[derive(Default)]
pub struct App {
    session: Option<Session>,
    wakeup: Option<HostWakeup>,
    headless_audio: bool,
}

impl App {
    /// Creates an [`App`] configured with optional headless audio mode (for deterministic tests
    /// that exercise hardware video decoding without opening the physical speaker device).
    #[must_use]
    pub fn with_headless_audio(headless_audio: bool) -> Self {
        Self {
            session: None,
            wakeup: None,
            headless_audio,
        }
    }

    fn session(&mut self) -> Result<&mut Session, HostError> {
        self.session
            .as_mut()
            .ok_or(HostError::InvalidConfig("application not initialized"))
    }
}

impl HostApp for App {
    fn on_wakeup_attached(&mut self, _view: ViewToken, wakeup: HostWakeup) {
        if let Some(s) = &mut self.session {
            s.attach_wakeup(&wakeup);
        }
        self.wakeup = Some(wakeup);
    }

    fn on_init(
        &mut self,
        engine: &mut UiEngine,
        view: ViewToken,
        m: &ViewMetrics,
        settings: &PlatformSettings,
    ) -> Result<(), HostError> {
        let root = match engine.viewport_root(view.viewport) {
            Ok(node) => node,
            Err(EngineError::InvalidViewport(_)) => engine.create_viewport(
                view.viewport,
                m.logical_sk_size(),
                m.device_pixel_ratio,
                taffy::Style::default(),
            )?,
            Err(e) => return Err(e.into()),
        };
        let s = Session::new(view, m, self.headless_audio, self.wakeup.as_ref())?;
        with_swapped_engine(&s.script.engine, engine, || {
            s.script.mount(
                view,
                root,
                m.logical_size(),
                s.dpr,
                settings.reduced_motion.unwrap_or(false),
            )
        })?;
        self.session = Some(s);
        Ok(())
    }

    fn on_metrics_changed(
        &mut self,
        engine: &mut UiEngine,
        view: ViewToken,
        m: &ViewMetrics,
    ) -> Result<(), HostError> {
        let s = self.session()?;
        engine.set_viewport_size(view.viewport, m.logical_sk_size(), m.device_pixel_ratio)?;
        let token = view.to_input_view_token();
        if s.input.view_token() != token {
            s.input.set_view_token(token);
            s.io.borrow_mut().on_view_recreated(token);
        }
        s.io.borrow_mut().set_metrics(*m);
        let size = m.logical_size();
        with_swapped_engine(&s.script.engine, engine, || {
            s.script.call::<()>(|_, app| {
                let update: Function = app.get("resize")?;
                update.call((size[0], size[1], m.device_pixel_ratio))
            })
        })?;
        s.dpr = m.device_pixel_ratio;
        s.input.set_viewport_metrics(size, s.dpr);
        Ok(())
    }

    fn on_platform_settings_changed(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        settings: &PlatformSettings,
    ) -> Result<(), HostError> {
        if let Some(reduced) = settings.reduced_motion {
            let s = self.session()?;
            with_swapped_engine(&s.script.engine, engine, || {
                s.script.call::<()>(|_, app| {
                    let update: Function = app.get("reduceMotion")?;
                    update.call((reduced,))
                })
            })?;
        }
        Ok(())
    }

    fn on_event(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        event: HostEvent,
    ) -> Result<EventResult, HostError> {
        let s = self.session()?;
        with_swapped_engine(&s.script.engine.clone(), engine, || s.event(event))
    }

    fn on_async_tick(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        now_ns: u64,
    ) -> Result<bool, HostError> {
        let s = self.session()?;
        s.step_async(engine, now_ns)
    }

    fn on_frame(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        t: FrameTiming,
    ) -> Result<(), HostError> {
        let s = self.session()?;
        let now = t.frame_time_ns;
        let _ = s.step_async(engine, now)?;
        let dt = (now.saturating_sub(s.last.replace(now).unwrap_or(now)) as f32 * 1e-9).min(0.1);
        let handle = s.script.engine.clone();
        s.active = with_swapped_engine(&handle, engine, || {
            s.input.step(
                &Access(&handle),
                &s.io,
                &s.scrolls,
                &A11yStoreAccess(&s.a11y),
                &mut s.script,
                dt,
            )
        })?
        .wants_next_frame();
        #[cfg(feature = "motion")]
        {
            s.active |= s.motions.borrow_mut().step_all(engine, dt).map_err(fail)?;
        }
        #[cfg(feature = "codecs")]
        {
            s.active |= s
                .codecs
                .borrow_mut()
                .step_all(engine, dt.into())
                .map_err(fail)?;
        }
        Ok(())
    }

    fn on_gpu_import(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        gpu: &mut GpuImportContext<'_>,
    ) -> Result<(), HostError> {
        #[cfg(all(target_os = "macos", feature = "macos-metal", feature = "codecs"))]
        {
            let s = self.session()?;
            match gpu {
                GpuImportContext::Metal {
                    direct_context,
                    command_queue,
                    ..
                } => {
                    let bridge = &mut s.apple_metal_gpu;
                    let _ = s
                        .codecs
                        .borrow_mut()
                        .import_gpu_frames(engine, &mut |payload| {
                            bridge.import_any(direct_context, command_queue, payload)
                        })
                        .map_err(fail)?;
                }
                GpuImportContext::Raster { .. } => {
                    let _ = s
                        .codecs
                        .borrow_mut()
                        .import_gpu_frames(engine, &mut |_| None)
                        .map_err(fail)?;
                }
            }
        }
        #[cfg(not(all(target_os = "macos", feature = "macos-metal", feature = "codecs")))]
        let _ = (engine, gpu);
        Ok(())
    }

    fn on_gpu_context_lost(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        _gpu_generation: u64,
    ) -> Result<(), HostError> {
        let Some(s) = &mut self.session else {
            return Ok(());
        };
        #[cfg(not(any(feature = "image", feature = "codecs")))]
        let _ = s;
        #[cfg(not(feature = "codecs"))]
        let _ = engine;
        #[cfg(feature = "image")]
        {
            let _ = s.images.borrow_mut().on_gpu_context_lost();
        }
        #[cfg(all(target_os = "macos", feature = "macos-metal", feature = "codecs"))]
        s.apple_metal_gpu.on_gpu_context_lost();
        #[cfg(feature = "codecs")]
        s.codecs.borrow_mut().on_gpu_context_lost(engine);
        Ok(())
    }

    fn wants_continuous_redraw(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.active)
    }

    fn schedule_hint(&self) -> HostScheduleHint {
        self.session
            .as_ref()
            .map_or_else(HostScheduleHint::default, Session::schedule_hint)
    }

    fn background(&self) -> sk::Color4f {
        sk::Color4f::new(0.027, 0.031, 0.043, 1.)
    }

    fn cursor(&self) -> HostCursor {
        self.session
            .as_ref()
            .map_or(HostCursor::Default, |s| s.io.borrow().cursor())
    }

    fn take_ime_commands(&mut self) -> Vec<HostImeCommand> {
        self.session
            .as_ref()
            .map(|s| s.io.borrow_mut().take_ime_commands())
            .unwrap_or_default()
    }

    fn take_text_menu_commands(&mut self) -> Vec<HostTextMenuCommand> {
        self.session
            .as_ref()
            .map(|s| s.io.borrow_mut().take_text_menu_commands())
            .unwrap_or_default()
    }

    fn take_window_commands(&mut self) -> Vec<HostWindowCommand> {
        self.session
            .as_ref()
            .map(|s| s.io.borrow_mut().take_window_commands())
            .unwrap_or_default()
    }

    fn owns_back_navigation(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.io.borrow().owns_back_navigation())
    }

    fn on_a11y_activate(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
    ) -> Result<Option<TreeUpdate>, HostError> {
        let s = self.session()?;
        s.a11y
            .borrow_mut()
            .build_initial_tree(engine, s.dpr)
            .map(Some)
            .map_err(fail)
    }

    fn take_a11y_update(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
    ) -> Result<Option<TreeUpdate>, HostError> {
        let s = self.session()?;
        if !s.a11y.borrow().is_active() {
            return Ok(None);
        }
        s.a11y.borrow_mut().take_update(engine, s.dpr).map_err(fail)
    }
}

#[cfg(all(target_os = "android", feature = "android-gl"))]
mod android;

/// Dispatches a raw platform pointer event sample from Android JNI or Web Emscripten into `driver`.
#[cfg(any(target_os = "android", target_os = "emscripten"))]
pub fn pointer(
    driver: &mut lim_host::HostDriver<App>,
    phase: i32,
    kind: i32,
    id: i32,
    x: f64,
    y: f64,
    ms: f64,
) -> Result<(), HostError> {
    use lim_host::lim_input::{PointerData, PointerKind, PointerPhase};
    let phase = match phase {
        0 => PointerPhase::Down,
        1 => PointerPhase::Up,
        2 => PointerPhase::Move,
        3 => PointerPhase::Cancel,
        4 => PointerPhase::Hover,
        5 => PointerPhase::Remove,
        _ => return Err(HostError::InvalidConfig("invalid pointer phase")),
    };
    let kind = match kind {
        1 => PointerKind::Mouse,
        2 => PointerKind::Stylus,
        _ => PointerKind::Touch,
    };
    let pressed = matches!(phase, PointerPhase::Down | PointerPhase::Move);
    driver.push_pointer_data(PointerData::new(
        (ms * 1e6) as u64,
        1,
        id as u64,
        kind,
        phase,
        [x, y],
        pressed as u64,
    ))?;
    Ok(())
}
