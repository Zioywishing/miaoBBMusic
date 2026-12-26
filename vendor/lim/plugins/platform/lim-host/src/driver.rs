//! Platform-agnostic event-driven [`HostApp`] lifecycle driver shared by Android, Web, and
//! headless/embedded hosts.
//!
//! Manages the single-owner [`UiEngine`], [`ViewToken`] / [`ViewMetrics`] lifecycle, monotonic
//! [`FrameTiming`] clock, [`PointerNormalizer`], [`KeyboardState`], [`HostEvent`] dispatch,
//! IME/text-menu command draining, and optional `a11y` tree bridging without pulling in any
//! platform-specific GPU, JNI, or Emscripten dependencies.

#![forbid(unsafe_code)]

use std::sync::Arc;

use lim_input::{
    ImeEvent, KeyEvent, KeyPhase, KeyboardState, PointerData, PointerNormalizer,
};
use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk};

use crate::codec::{serialize_ime_commands_json, serialize_text_menu_commands_json};
use crate::gpu_scope::GpuImportContext;
use crate::schedule::{HostScheduleHint, HostWakeup, HostWakeupController};
use crate::types::{
    EventResult, FrameTiming, HostApp, HostCursor, HostError, HostEvent, HostImeCommand,
    HostTextMenuCommand, HostWindowCommand, PlatformSettings, PredictiveBackPhase, TextMenuEvent,
    ViewMetrics, ViewToken,
};

/// Event-driven [`HostApp`] orchestrator owning [`UiEngine`], input normalizers, view metrics, and
/// monotonic frame clock.
///
/// Embedded directly inside platform GPU wrappers such as `AndroidAppDriver` and `WebAppDriver`
/// (and usable directly in unit tests on any host OS).
pub struct HostDriver<A: HostApp> {
    viewport: ViewportId,
    engine: UiEngine,
    app: A,
    active_token: Option<ViewToken>,
    metrics: Option<ViewMetrics>,
    initialized: bool,
    clock_ns: u64,
    pointer_normalizer: PointerNormalizer,
    keyboard: KeyboardState,
    wakeup: Option<HostWakeupController>,
}

impl<A: HostApp> HostDriver<A> {
    /// Creates an uninitialized [`HostDriver`] bound to `viewport`.
    #[must_use]
    pub fn new(viewport: ViewportId, app: A) -> Self {
        Self {
            viewport,
            engine: UiEngine::new(),
            app,
            active_token: None,
            metrics: None,
            initialized: false,
            clock_ns: 0,
            pointer_normalizer: PointerNormalizer::new(),
            keyboard: KeyboardState::new(),
            wakeup: None,
        }
    }

    /// Target [`ViewportId`] managed by this driver.
    #[inline]
    #[must_use]
    pub const fn viewport(&self) -> ViewportId {
        self.viewport
    }

    /// Whether [`HostApp::on_init`] has completed successfully.
    #[inline]
    #[must_use]
    pub const fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Currently active [`ViewToken`], if attached to a live surface.
    #[inline]
    #[must_use]
    pub const fn active_token(&self) -> Option<ViewToken> {
        self.active_token
    }

    /// Last validated [`ViewMetrics`], if any.
    #[inline]
    #[must_use]
    pub const fn metrics(&self) -> Option<ViewMetrics> {
        self.metrics
    }

    /// Current DPR (`1.0` before initialization).
    #[inline]
    #[must_use]
    pub fn dpr(&self) -> f32 {
        self.metrics.map_or(1.0, |m| m.device_pixel_ratio)
    }

    /// Monotonic driver clock in nanoseconds.
    #[inline]
    #[must_use]
    pub const fn clock_ns(&self) -> u64 {
        self.clock_ns
    }

    /// Sets the monotonic driver clock in nanoseconds (ignoring backward steps).
    #[inline]
    pub fn set_clock_ns(&mut self, now_ns: u64) {
        self.clock_ns = self.clock_ns.max(now_ns);
    }

    /// Read-only access to the owned [`UiEngine`].
    #[inline]
    #[must_use]
    pub fn engine(&self) -> &UiEngine {
        &self.engine
    }

    /// Mutable access to the owned [`UiEngine`].
    #[inline]
    pub fn engine_mut(&mut self) -> &mut UiEngine {
        &mut self.engine
    }

    /// Read-only access to the owned [`HostApp`].
    #[inline]
    #[must_use]
    pub fn app(&self) -> &A {
        &self.app
    }

    /// Mutable access to the owned [`HostApp`].
    #[inline]
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    /// Simultaneous mutable access to both the owned [`UiEngine`] and [`HostApp`].
    #[inline]
    pub fn engine_and_app_mut(&mut self) -> (&mut UiEngine, &mut A) {
        (&mut self.engine, &mut self.app)
    }

    /// Initializes the [`HostApp`] on first surface attachment, or updates metrics on subsequent
    /// re-attachments.
    pub fn attach_view(
        &mut self,
        token: ViewToken,
        metrics: ViewMetrics,
        settings: &PlatformSettings,
    ) -> Result<(), HostError> {
        self.attach_view_with_wakeup(token, metrics, settings, None)
    }

    /// Initializes or re-attaches a view while wiring an optional platform wakeup signal hook.
    pub fn attach_view_with_wakeup(
        &mut self,
        token: ViewToken,
        metrics: ViewMetrics,
        settings: &PlatformSettings,
        on_wakeup: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<(), HostError> {
        metrics.validate()?;
        self.active_token = Some(token);
        self.metrics = Some(metrics);
        let handle = match &mut self.wakeup {
            Some(ctrl) => {
                if let Some(hook) = on_wakeup {
                    ctrl.set_signal_hook(Some(hook));
                }
                ctrl.rebind(token)
            }
            None => {
                let ctrl = HostWakeupController::new(token, on_wakeup);
                let h = ctrl.handle();
                self.wakeup = Some(ctrl);
                h
            }
        };
        if !self.initialized {
            self.app.on_wakeup_attached(token, handle);
            self.app
                .on_init(&mut self.engine, token, &metrics, settings)?;
            self.initialized = true;
            Ok(())
        } else {
            self.app.on_wakeup_attached(token, handle);
            self.app
                .on_metrics_changed(&mut self.engine, token, &metrics)
        }
    }

    /// Installs or replaces the platform wakeup signal hook on the active wakeup controller.
    pub fn set_wakeup_signal_hook(&mut self, on_wakeup: Option<Arc<dyn Fn() + Send + Sync>>) {
        if let Some(ctrl) = &self.wakeup {
            ctrl.set_signal_hook(on_wakeup);
        }
    }

    /// Returns a cloneable [`HostWakeup`] handle bound to the active view generation, if attached.
    #[must_use]
    pub fn wakeup_handle(&self) -> Option<HostWakeup> {
        self.wakeup.as_ref().map(HostWakeupController::handle)
    }

    /// Advances the driver's monotonic clock to `now_ns` (**unclamped**) and runs
    /// [`HostApp::on_async_tick`] under the clear-and-recheck wakeup protocol without requiring
    /// a GPU drawable.
    ///
    /// Returns `Ok(true)` if UI state changed and the host should schedule a redraw.
    pub fn step_async_at(&mut self, now_ns: u64) -> Result<bool, HostError> {
        self.clock_ns = self.clock_ns.max(now_ns);
        if !self.initialized {
            return Ok(false);
        }
        if let Some(ctrl) = &self.wakeup {
            ctrl.clear_signal();
        }
        let token = self.current_or_default_token();
        self.app
            .on_async_tick(&mut self.engine, token, self.clock_ns)
    }

    /// Advances the driver's monotonic clock by `dt_secs` (**unclamped**, ignoring non-finite or
    /// negative values) and runs [`HostApp::on_async_tick`].
    pub fn step_async_by(&mut self, dt_secs: f64) -> Result<bool, HostError> {
        let dt_ns = if dt_secs.is_finite() && dt_secs > 0.0 {
            (dt_secs * 1_000_000_000.0) as u64
        } else {
            0
        };
        let next = self.clock_ns.saturating_add(dt_ns);
        self.step_async_at(next)
    }

    /// Invokes [`HostApp::on_gpu_import`] with a scoped [`GpuImportContext`] immediately before
    /// frame preparation.
    pub fn run_gpu_import(&mut self, gpu: &mut GpuImportContext<'_>) -> Result<(), HostError> {
        if !self.initialized {
            return Ok(());
        }
        let token = self.current_or_default_token();
        self.app.on_gpu_import(&mut self.engine, token, gpu)
    }

    /// Updates [`ViewMetrics`] (physical size, DPR, safe area padding, IME insets) and notifies
    /// [`HostApp::on_metrics_changed`].
    pub fn on_metrics_changed(&mut self, metrics: ViewMetrics) -> Result<(), HostError> {
        metrics.validate()?;
        let token = self
            .active_token
            .ok_or(HostError::InvalidConfig("HostDriver has no active view token"))?;
        self.metrics = Some(metrics);
        if self.initialized {
            self.app
                .on_metrics_changed(&mut self.engine, token, &metrics)?;
        }
        Ok(())
    }

    /// Delivers updated [`PlatformSettings`] to [`HostApp::on_platform_settings_changed`].
    pub fn on_platform_settings_changed(
        &mut self,
        settings: PlatformSettings,
    ) -> Result<(), HostError> {
        if !self.initialized {
            return Ok(());
        }
        let token = self.current_or_default_token();
        self.app
            .on_platform_settings_changed(&mut self.engine, token, &settings)
    }

    /// Advances the monotonic frame clock to the unclamped timestamp `now_ns` and invokes
    /// [`HostApp::on_frame`].
    pub fn step_frame_at(&mut self, now_ns: u64) -> Result<FrameTiming, HostError> {
        self.clock_ns = self.clock_ns.max(now_ns);
        let timing = FrameTiming {
            frame_time_ns: self.clock_ns,
            target_time_ns: self.clock_ns.saturating_add(16_666_667),
        };
        if self.initialized {
            let token = self.current_or_default_token();
            self.app.on_frame(&mut self.engine, token, timing)?;
        }
        Ok(timing)
    }

    /// Advances the monotonic frame clock by `dt_secs` (clamped to `[0.0, 0.1]`) and invokes
    /// [`HostApp::on_frame`].
    pub fn step_frame(&mut self, dt_secs: f32) -> Result<FrameTiming, HostError> {
        let clamped_dt = if dt_secs.is_finite() && dt_secs >= 0.0 {
            dt_secs.min(0.1)
        } else {
            0.0
        };
        let dt_ns = (f64::from(clamped_dt) * 1_000_000_000.0) as u64;
        self.clock_ns = self.clock_ns.saturating_add(dt_ns.max(1));
        let timing = FrameTiming {
            frame_time_ns: self.clock_ns,
            target_time_ns: self.clock_ns.saturating_add(16_666_667),
        };
        if self.initialized {
            let token = self.current_or_default_token();
            self.app.on_frame(&mut self.engine, token, timing)?;
        }
        Ok(timing)
    }

    /// Normalizes a raw physical [`PointerData`] sample through [`PointerNormalizer`] and feeds
    /// each emitted [`lim_input::PointerEvent`] into [`HostApp::on_event`].
    pub fn push_pointer_data(&mut self, datum: PointerData) -> Result<EventResult, HostError> {
        if !self.initialized {
            return Ok(EventResult::IGNORED);
        }
        let token = self.current_or_default_token();
        let dpr = f64::from(self.dpr());
        let mut events = Vec::with_capacity(2);
        self.pointer_normalizer
            .push(token.to_input_view_token(), dpr, datum, &mut events)
            .map_err(|e| HostError::Window(format!("PointerNormalizer::push: {e}")))?;
        let mut combined = EventResult::IGNORED;
        for ev in events {
            let res = self
                .app
                .on_event(&mut self.engine, token, HostEvent::Pointer(ev))?;
            combined.handled |= res.handled;
            combined.needs_redraw |= res.needs_redraw;
        }
        Ok(combined)
    }

    /// Normalizes a raw hardware [`KeyEvent`] through [`KeyboardState`] and feeds each emitted
    /// [`KeyEvent`] into [`HostApp::on_event`].
    pub fn push_raw_key_event(&mut self, mut raw: KeyEvent) -> Result<EventResult, HostError> {
        if !self.initialized {
            return Ok(EventResult::IGNORED);
        }
        if raw.phase == KeyPhase::Repeat && !self.keyboard.is_physical_pressed(raw.physical) {
            raw.phase = KeyPhase::Down;
        }
        let events = self
            .keyboard
            .process(raw)
            .map_err(|e| HostError::Window(format!("KeyboardState::process: {e}")))?;
        let token = self.current_or_default_token();
        let mut combined = EventResult::IGNORED;
        for kev in events {
            let res = self
                .app
                .on_event(&mut self.engine, token, HostEvent::Key(kev))?;
            combined.handled |= res.handled;
            combined.needs_redraw |= res.needs_redraw;
        }
        Ok(combined)
    }

    /// Dispatches a [`HostEvent`] directly to [`HostApp::on_event`].
    pub fn on_event(&mut self, event: HostEvent) -> Result<EventResult, HostError> {
        if !self.initialized {
            return Ok(EventResult::IGNORED);
        }
        let token = self.current_or_default_token();
        self.app.on_event(&mut self.engine, token, event)
    }

    /// Dispatches a normalized [`ImeEvent`] to [`HostApp::on_event`].
    pub fn on_ime_event(&mut self, event: ImeEvent) -> Result<EventResult, HostError> {
        self.on_event(HostEvent::Ime(event))
    }

    /// Dispatches a [`TextMenuEvent`] to [`HostApp::on_event`].
    pub fn on_text_menu_event(&mut self, event: TextMenuEvent) -> Result<EventResult, HostError> {
        self.on_event(HostEvent::TextMenu(event))
    }

    /// Marks the active surface detached (keeping the initialized [`HostApp`] alive).
    pub fn detach_view(&mut self) {
        self.active_token = None;
    }

    /// Notifies [`HostApp::on_gpu_context_lost`] after GPU context invalidation/rebuild.
    pub fn on_gpu_context_lost(&mut self, gpu_generation: u64) -> Result<(), HostError> {
        if !self.initialized {
            return Ok(());
        }
        let token = self.current_or_default_token();
        self.app
            .on_gpu_context_lost(&mut self.engine, token, gpu_generation)
    }

    /// Sends [`HostEvent::CloseRequested`] during teardown so the app unmounts cleanly.
    pub fn on_close_requested(&mut self) {
        if let Some(ctrl) = &self.wakeup {
            ctrl.invalidate();
        }
        if self.initialized {
            let token = self.current_or_default_token();
            let _ = self
                .app
                .on_event(&mut self.engine, token, HostEvent::CloseRequested);
            self.initialized = false;
        }
        self.active_token = None;
    }

    /// Drains pending [`HostImeCommand`]s from the app.
    pub fn take_ime_commands(&mut self) -> Vec<HostImeCommand> {
        self.app.take_ime_commands()
    }

    /// Drains pending [`HostImeCommand`]s serialized as a JSON array (`None` when empty).
    pub fn drain_ime_commands_json(&mut self) -> Option<String> {
        let cmds = self.app.take_ime_commands();
        if cmds.is_empty() {
            None
        } else {
            Some(serialize_ime_commands_json(&cmds))
        }
    }

    /// Drains pending [`HostTextMenuCommand`]s from the app.
    pub fn take_text_menu_commands(&mut self) -> Vec<HostTextMenuCommand> {
        self.app.take_text_menu_commands()
    }

    /// Drains pending [`HostTextMenuCommand`]s serialized as a JSON array (`None` when empty).
    pub fn drain_text_menu_commands_json(&mut self) -> Option<String> {
        let cmds = self.app.take_text_menu_commands();
        if cmds.is_empty() {
            None
        } else {
            Some(serialize_text_menu_commands_json(&cmds))
        }
    }

    /// Drains pending [`HostWindowCommand`]s from the app.
    pub fn take_window_commands(&mut self) -> Vec<HostWindowCommand> {
        self.app.take_window_commands()
    }

    /// Returns whether the app currently intercepts platform back navigation.
    #[inline]
    #[must_use]
    pub fn owns_back_navigation(&self) -> bool {
        self.initialized && self.app.owns_back_navigation()
    }

    /// Dispatches a platform back-navigation request (`HostEvent::BackRequested`).
    pub fn push_back_requested(&mut self) -> Result<EventResult, HostError> {
        self.on_event(HostEvent::BackRequested)
    }

    /// Dispatches a predictive back gesture update (`HostEvent::PredictiveBack`).
    pub fn push_predictive_back(
        &mut self,
        phase: PredictiveBackPhase,
    ) -> Result<EventResult, HostError> {
        self.on_event(HostEvent::PredictiveBack(phase))
    }

    /// Returns whether the app requests continuous vsync ticks.
    #[inline]
    #[must_use]
    pub fn wants_continuous_redraw(&self) -> bool {
        self.initialized && self.app.wants_continuous_redraw()
    }

    /// Returns the combined [`HostScheduleHint`] merging the app's scheduling hint with any
    /// pending cross-thread [`HostWakeup`] signal.
    #[inline]
    #[must_use]
    pub fn schedule_hint(&self) -> HostScheduleHint {
        if !self.initialized {
            return HostScheduleHint::IDLE;
        }
        let mut hint = self.app.schedule_hint();
        if self.wakeup.as_ref().is_some_and(HostWakeupController::is_signalled) {
            hint.has_ready_work = true;
        }
        hint
    }

    /// Returns the delay in milliseconds until the next wakeup relative to the driver's monotonic
    /// clock (`Some(0)` if immediately due, `None` when completely idle).
    #[inline]
    #[must_use]
    pub fn next_wakeup_delay_ms(&self) -> Option<u64> {
        self.schedule_hint().delay_until_wakeup_ms(self.clock_ns)
    }

    /// Returns the native pointer cursor currently requested by the app.
    #[inline]
    #[must_use]
    pub fn cursor(&self) -> HostCursor {
        if self.initialized {
            self.app.cursor()
        } else {
            HostCursor::Default
        }
    }

    /// Returns the explicit clear color requested by the app.
    #[inline]
    #[must_use]
    pub fn background(&self) -> sk::Color4f {
        self.app.background()
    }

    /// Activates accessibility tree projection on the app.
    #[cfg(feature = "a11y")]
    pub fn activate_a11y(
        &mut self,
    ) -> Result<Option<lim_a11y::accesskit::TreeUpdate>, HostError> {
        if !self.initialized {
            return Ok(None);
        }
        let token = self.current_or_default_token();
        self.app.on_a11y_activate(&mut self.engine, token)
    }

    /// Pulls any pending incremental accessibility tree diff from the app.
    #[cfg(feature = "a11y")]
    pub fn take_a11y_update(
        &mut self,
    ) -> Result<Option<lim_a11y::accesskit::TreeUpdate>, HostError> {
        if !self.initialized {
            return Ok(None);
        }
        let token = self.current_or_default_token();
        self.app.take_a11y_update(&mut self.engine, token)
    }

    /// Dispatches an accessibility [`lim_a11y::accesskit::ActionRequest`] into the app.
    #[cfg(feature = "a11y")]
    pub fn on_a11y_action(
        &mut self,
        request: lim_a11y::accesskit::ActionRequest,
    ) -> Result<EventResult, HostError> {
        self.on_event(HostEvent::A11yAction(request))
    }

    #[inline]
    fn current_or_default_token(&self) -> ViewToken {
        self.active_token
            .unwrap_or_else(|| ViewToken::new(self.viewport, 1))
    }
}

#[cfg(test)]
mod tests {
    use lim_input::{
        LogicalKey, Modifiers, PhysicalKey, PointerKind, PointerPhase, PointerSignal,
    };

    use super::*;

    struct RecordingApp {
        inits: usize,
        resizes: usize,
        frames: usize,
        pointers: usize,
        keys: usize,
        closed: bool,
        gpu_losses: Vec<u64>,
    }

    impl RecordingApp {
        fn new() -> Self {
            Self {
                inits: 0,
                resizes: 0,
                frames: 0,
                pointers: 0,
                keys: 0,
                closed: false,
                gpu_losses: Vec::new(),
            }
        }
    }

    impl HostApp for RecordingApp {
        fn on_init(
            &mut self,
            engine: &mut UiEngine,
            view: ViewToken,
            metrics: &ViewMetrics,
            _settings: &PlatformSettings,
        ) -> Result<(), HostError> {
            self.inits += 1;
            let _ = engine.create_viewport(
                view.viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
                lim_ui_core::taffy::Style::default(),
            )?;
            Ok(())
        }

        fn on_metrics_changed(
            &mut self,
            engine: &mut UiEngine,
            view: ViewToken,
            metrics: &ViewMetrics,
        ) -> Result<(), HostError> {
            self.resizes += 1;
            engine.set_viewport_size(
                view.viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
            )?;
            Ok(())
        }

        fn on_event(
            &mut self,
            _engine: &mut UiEngine,
            _view: ViewToken,
            event: HostEvent,
        ) -> Result<EventResult, HostError> {
            match event {
                HostEvent::Pointer(_) => {
                    self.pointers += 1;
                    Ok(EventResult::HANDLED_REDRAW)
                }
                HostEvent::Key(_) => {
                    self.keys += 1;
                    Ok(EventResult::HANDLED)
                }
                HostEvent::CloseRequested => {
                    self.closed = true;
                    Ok(EventResult::IGNORED)
                }
                _ => Ok(EventResult::IGNORED),
            }
        }

        fn on_frame(
            &mut self,
            _engine: &mut UiEngine,
            _view: ViewToken,
            _timing: FrameTiming,
        ) -> Result<(), HostError> {
            self.frames += 1;
            Ok(())
        }

        fn on_gpu_context_lost(
            &mut self,
            _engine: &mut UiEngine,
            _view: ViewToken,
            gpu_generation: u64,
        ) -> Result<(), HostError> {
            self.gpu_losses.push(gpu_generation);
            Ok(())
        }
    }

    #[test]
    fn host_driver_lifecycle_events_and_clock() {
        let vp = ViewportId(0);
        let mut driver = HostDriver::new(vp, RecordingApp::new());
        assert!(!driver.is_initialized());

        let m1 = ViewMetrics::new([800, 600], 2.0);
        driver
            .attach_view(ViewToken::new(vp, 1), m1, &PlatformSettings::default())
            .expect("init");
        assert!(driver.is_initialized());
        assert_eq!(driver.app().inits, 1);
        assert_eq!(driver.dpr(), 2.0);

        // Re-attaching an existing view dispatches metrics change rather than re-init.
        let m2 = ViewMetrics::new([1000, 700], 2.0);
        driver
            .attach_view(ViewToken::new(vp, 2), m2, &PlatformSettings::default())
            .expect("reattach");
        assert_eq!(driver.app().inits, 1);
        assert_eq!(driver.app().resizes, 1);

        // Pointer normalization + event dispatch.
        let datum = PointerData {
            timestamp_ns: 1_000_000,
            device: 1,
            contact: 1,
            kind: PointerKind::Touch,
            phase: PointerPhase::Down,
            physical_position: [200.0, 300.0],
            physical_delta: [0.0, 0.0],
            buttons: 1,
            pressure: None,
            tilt: None,
            orientation: None,
            radius: None,
            signal: PointerSignal::None,
            pan_zoom: None,
            synthesized: false,
        };
        let res = driver.push_pointer_data(datum).expect("pointer");
        assert!(res.handled && res.needs_redraw);
        // PointerNormalizer synthesizes `Add` before the first `Down` on a new contact.
        assert_eq!(driver.app().pointers, 2);

        // Keyboard normalization + event dispatch.
        let kev = KeyEvent {
            timestamp_ns: 2_000_000,
            device: 1,
            phase: KeyPhase::Down,
            physical: PhysicalKey::KEY_A,
            logical: LogicalKey::from_char('a'),
            modifiers: Modifiers::empty(),
            text: Some("a".into()),
            synthesized: false,
        };
        let kres = driver.push_raw_key_event(kev).expect("key");
        assert!(kres.handled);
        assert_eq!(driver.app().keys, 1);

        // Frame stepping advances monotonic clock.
        let t1 = driver.step_frame(1.0 / 60.0).expect("frame 1");
        let t2 = driver.step_frame(1.0 / 60.0).expect("frame 2");
        assert!(t2.frame_time_ns > t1.frame_time_ns);
        assert_eq!(driver.app().frames, 2);

        driver.on_gpu_context_lost(1).expect("gpu loss");
        assert_eq!(driver.app().gpu_losses, vec![1]);

        driver.on_close_requested();
        assert!(driver.app().closed);
        assert!(!driver.is_initialized());
    }

    #[test]
    fn host_driver_idle_wakeup_unclamped_async_deadline_and_gpu_scope() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct AsyncTestApp {
            wakeup: Option<HostWakeup>,
            async_ticks: Vec<u64>,
            gpu_imports: Vec<u64>,
            deadline_ns: Option<u64>,
            redraw_on_tick: bool,
        }

        impl HostApp for AsyncTestApp {
            fn on_init(
                &mut self,
                engine: &mut UiEngine,
                view: ViewToken,
                metrics: &ViewMetrics,
                _settings: &PlatformSettings,
            ) -> Result<(), HostError> {
                let _ = engine.create_viewport(
                    view.viewport,
                    metrics.logical_sk_size(),
                    metrics.device_pixel_ratio,
                    lim_ui_core::taffy::Style::default(),
                )?;
                Ok(())
            }

            fn on_wakeup_attached(&mut self, _view: ViewToken, wakeup: HostWakeup) {
                self.wakeup = Some(wakeup);
            }

            fn on_async_tick(
                &mut self,
                _engine: &mut UiEngine,
                _view: ViewToken,
                now_ns: u64,
            ) -> Result<bool, HostError> {
                self.async_ticks.push(now_ns);
                if let Some(d) = self.deadline_ns
                    && now_ns >= d
                {
                    self.deadline_ns = None;
                }
                Ok(self.redraw_on_tick)
            }

            fn on_gpu_import(
                &mut self,
                _engine: &mut UiEngine,
                _view: ViewToken,
                gpu: &mut GpuImportContext<'_>,
            ) -> Result<(), HostError> {
                self.gpu_imports.push(gpu.gpu_generation());
                Ok(())
            }

            fn schedule_hint(&self) -> HostScheduleHint {
                HostScheduleHint {
                    continuous_redraw: false,
                    has_ready_work: false,
                    next_deadline_ns: self.deadline_ns,
                }
            }
        }

        let vp = ViewportId(0);
        let wake_signals = Arc::new(AtomicUsize::new(0));
        let wake_signals_clone = Arc::clone(&wake_signals);
        let mut driver = HostDriver::new(
            vp,
            AsyncTestApp {
                wakeup: None,
                async_ticks: Vec::new(),
                gpu_imports: Vec::new(),
                deadline_ns: Some(30_000_000_000), // 30 seconds in future
                redraw_on_tick: true,
            },
        );
        driver
            .attach_view_with_wakeup(
                ViewToken::new(vp, 1),
                ViewMetrics::new([400, 300], 1.0),
                &PlatformSettings::default(),
                Some(Arc::new(move || {
                    wake_signals_clone.fetch_add(1, Ordering::Relaxed);
                })),
            )
            .expect("attach");

        // App is NOT continuously redrawing, yet exposes exact 30s deadline.
        assert!(!driver.wants_continuous_redraw());
        assert_eq!(driver.next_wakeup_delay_ms(), Some(30_000));

        // Background worker signals wakeup -> hint becomes immediately ready (0ms).
        let worker_handle = driver.app().wakeup.clone().expect("wakeup handle");
        assert!(worker_handle.wake());
        assert_eq!(wake_signals.load(Ordering::Relaxed), 1);
        assert!(driver.schedule_hint().has_ready_work);
        assert_eq!(driver.next_wakeup_delay_ms(), Some(0));

        // Unclamped 30-second jump fires deadline cleanly without 100ms animation clamp.
        let needs_redraw = driver.step_async_at(30_000_000_000).expect("async tick");
        assert!(needs_redraw);
        assert_eq!(driver.app().async_ticks, vec![30_000_000_000]);
        assert_eq!(driver.schedule_hint(), HostScheduleHint::IDLE);
        assert_eq!(driver.next_wakeup_delay_ms(), None);

        // Scoped GPU import context executes cleanly and cannot outlive the call.
        let mut gpu = GpuImportContext::raster(3);
        driver.run_gpu_import(&mut gpu).expect("gpu import");
        assert_eq!(driver.app().gpu_imports, vec![3]);

        // Closing invalidates the worker wakeup handle permanently.
        driver.on_close_requested();
        assert!(!worker_handle.wake());
        assert_eq!(wake_signals.load(Ordering::Relaxed), 1);
    }
}
