//! Static application assembly. Platform runners own the engine between callbacks.
use lim_a11y::{A11yTree, accesskit::TreeUpdate};
use lim_a11y_rquickjs::A11yAdapterStore;
use lim_app_interaction::{
    A11yTreeAccess, AppInteraction, EngineAccess, InteractionConfig, InteractionIntent,
    InteractionSink,
};
#[cfg(feature = "clipboard")]
use lim_clipboard::ClipboardBackend;
use lim_host::{
    EventResult, FrameTiming, HostApp, HostCursor, HostError, HostEvent, HostImeCommand, HostIo,
    HostTextMenuCommand, PlatformSettings, ViewMetrics, ViewToken,
};
use lim_host_rquickjs::{HostIoHooks, with_swapped_engine};
#[cfg(feature = "motion")]
use lim_motion_rquickjs::MotionAdapterStore;
use lim_rquickjs::rquickjs::{Ctx, Function, Object};
use lim_rquickjs::{BindingError, EngineHandle, EnginePhase, LimJsRuntime};
use lim_scroll_rquickjs::ScrollAdapterStore;
use lim_ui_core::{EngineError, NodeId, UiEngine, skia_safe as sk, taffy};
#[cfg(feature = "video")]
use lim_video_rquickjs::VideoAdapterStore;
use std::{cell::RefCell, rc::Rc};

fn fail(e: impl std::fmt::Display) -> HostError {
    HostError::Window(e.to_string())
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
}

impl InteractionSink for Script {
    type Error = BindingError;
    fn dispatch(&mut self, intent: InteractionIntent<'_>) -> Result<bool, BindingError> {
        match intent {
            InteractionIntent::PointerMotion { pos, pressed, .. } => {
                self.call(|_, app| {
                    let hook: Function = app.get("pointer")?;
                    let _: () = hook.call((pos[0], pos[1], pressed))?;
                    Ok(())
                })?;
                Ok(false)
            }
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
    #[cfg(feature = "video")]
    videos: Rc<RefCell<VideoAdapterStore>>,
    last: Option<u64>,
    active: bool,
}

impl Session {
    fn new(view: ViewToken, metrics: &ViewMetrics) -> Result<Self, HostError> {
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
        let io = Rc::new(RefCell::new(HostIo::new(input.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollAdapterStore::new()));
        let a11y = Rc::new(RefCell::new(A11yAdapterStore::new(view.viewport, "LIM")));
        #[cfg(feature = "motion")]
        let motions = Rc::new(RefCell::new(MotionAdapterStore::new()));
        #[cfg(feature = "video")]
        let videos = Rc::new(RefCell::new(VideoAdapterStore::new()));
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
                #[cfg(feature = "video")]
                lim_video_rquickjs::install(&ctx, engine.clone(), videos.clone())?;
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
        Ok(Self {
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
            #[cfg(feature = "video")]
            videos,
            last: None,
            active: false,
        })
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
            HostEvent::Focused(false) | HostEvent::Occluded(true) | HostEvent::CloseRequested => {
                input.cancel_all_inputs(e, io, scrolls, tree, sink, self.last.unwrap_or_default());
                if matches!(event, HostEvent::CloseRequested) {
                    sink.run("unmount").map_err(fail)?;
                }
                Ok(EventResult::IGNORED)
            }
            _ => Ok(EventResult::IGNORED),
        }
        .map_err(fail)
    }
}

#[derive(Default)]
pub struct App(Option<Session>);

impl App {
    fn session(&mut self) -> Result<&mut Session, HostError> {
        self.0
            .as_mut()
            .ok_or(HostError::InvalidConfig("application not initialized"))
    }
}

impl HostApp for App {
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
        let s = Session::new(view, m)?;
        with_swapped_engine(&s.script.engine, engine, || {
            s.script.mount(
                view,
                root,
                m.logical_size(),
                s.dpr,
                settings.reduced_motion.unwrap_or(false),
            )
        })?;
        self.0 = Some(s);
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
        s.input.set_view_token(view.to_input_view_token());
        s.io.borrow_mut().set_view_token(view.to_input_view_token());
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
    fn on_frame(
        &mut self,
        engine: &mut UiEngine,
        _: ViewToken,
        t: FrameTiming,
    ) -> Result<(), HostError> {
        let s = self.session()?;
        let now = t.frame_time_ns;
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
        #[cfg(feature = "video")]
        {
            s.active |= s
                .videos
                .borrow_mut()
                .step_all(engine, dt.into())
                .map_err(fail)?;
        }
        Ok(())
    }
    fn wants_continuous_redraw(&self) -> bool {
        self.0.as_ref().is_some_and(|s| s.active)
    }
    fn background(&self) -> sk::Color4f {
        sk::Color4f::new(0.027, 0.031, 0.043, 1.)
    }
    fn cursor(&self) -> HostCursor {
        self.0
            .as_ref()
            .map_or(HostCursor::Default, |s| s.io.borrow().cursor())
    }
    fn take_ime_commands(&mut self) -> Vec<HostImeCommand> {
        self.0
            .as_ref()
            .map(|s| s.io.borrow_mut().take_ime_commands())
            .unwrap_or_default()
    }
    fn take_text_menu_commands(&mut self) -> Vec<HostTextMenuCommand> {
        self.0
            .as_ref()
            .map(|s| s.io.borrow_mut().take_text_menu_commands())
            .unwrap_or_default()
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

#[cfg(any(target_os = "android", target_os = "emscripten"))]
pub fn touch(
    driver: &mut lim_host::HostDriver<App>,
    phase: i32,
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
        _ => return Err(HostError::InvalidConfig("invalid pointer phase")),
    };
    let pressed = matches!(phase, PointerPhase::Down | PointerPhase::Move);
    driver.push_pointer_data(PointerData::new(
        (ms * 1e6) as u64,
        1,
        id as u64,
        PointerKind::Touch,
        phase,
        [x, y],
        pressed as u64,
    ))?;
    Ok(())
}
