//! Desktop Winit + Softbuffer host shell implementing `lim_host::RenderSurface`,
//! `HostDriver<MiaoBiliHostApp>`, `FramePump` (`age = 1` incremental partial repaint),
//! `EventLoopProxy` wakeup, and `ControlFlow::Wait` idle sleep.
#![forbid(unsafe_code)]

use std::{
    num::NonZeroU32,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use lim_host::{
    Brightness, FramePump, GpuImportContext, HostCursor, HostDriver, HostError, HostEvent,
    HostImeCommand, HostWindowCommand, PlatformSettings, RenderSurface, SurfaceTarget, ViewMetrics,
    ViewToken, WindowStateSnapshot,
};
use lim_input::{
    ImeConnectionId, ImeEvent, ImeSession, InputViewToken, KeyEvent as LimKeyEvent, KeyPhase,
    LogicalKey, Modifiers, PhysicalKey as LimPhysicalKey, PointerData, PointerKind, PointerPhase,
    PointerSignal, ScrollUnit, Utf16Range, pointer_buttons, utf8_to_utf16,
};
use lim_ui_core::{ViewportId, skia_safe as sk};
use sk::ColorType;
use softbuffer::Surface;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle},
    keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey as WinitPhysical},
    window::{CursorIcon, Fullscreen, Icon, ResizeDirection, Theme, Window, WindowId, WindowLevel},
};

use crate::{
    app::{LaunchOptions, MiaoBiliHostApp, vendor_keys},
    platform::DesktopPlatform,
};

const WINDOW_MIN: LogicalSize<u32> = LogicalSize::new(320, 240);
const PIP_MIN: LogicalSize<u32> = LogicalSize::new(360, 240);
const PIP_SIZE: LogicalSize<f64> = LogicalSize::new(420., 276.);
const PIP_MARGIN: f64 = 24.;

#[derive(Debug, Clone, Copy)]
struct WinitWake;

fn window_icon(test_branding: bool) -> Result<Icon> {
    use resvg::{tiny_skia, usvg};

    const SIZE: u32 = 128;
    let svg: &[u8] = if test_branding {
        include_bytes!("../assets/brand/miaobbmusic-test-icon.svg")
    } else {
        include_bytes!("../assets/brand/miaobbmusic-app-icon.svg")
    };
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default())?;
    let scale = SIZE as f32 / tree.size().width();
    let mut pixmap = tiny_skia::Pixmap::new(SIZE, SIZE).context("allocate window icon")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // Winit takes straight RGBA, while tiny-skia stores premultiplied pixels.
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let c = pixel.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Ok(Icon::from_rgba(rgba, SIZE, SIZE)?)
}

pub fn run(options: LaunchOptions) -> Result<()> {
    let events = EventLoop::<WinitWake>::with_user_event()
        .build()
        .context("open the desktop display")?;
    let proxy = events.create_proxy();
    let platform = Box::new(DesktopPlatform::new(&options.data_dir));
    let fixture = options.fixture;
    let mut opts = options;
    opts.raster_color_type = Some(ColorType::N32);
    opts.renderer_is_gpu = false;
    let host_app = MiaoBiliHostApp::new(opts, platform);
    let mut runner = WinitHostRunner {
        fixture,
        viewport: ViewportId(0),
        driver: HostDriver::new(ViewportId(0), host_app),
        pump: FramePump::new(),
        proxy,
        clock_start: Instant::now(),
        view: None,
        error: None,
    };
    let result = events.run_app(&mut runner);
    // An OS event-loop failure may bypass the normal exiting callback.
    runner.teardown();
    if let Some(error) = runner.error {
        return Err(error);
    }
    result.context("run the desktop event loop")
}

/// Persistent CPU `sk::Surface` (`age = 1`) backed by `softbuffer::Surface`.
/// Supports exact incremental dirty-rect replay and skips `acquire`/`present`
/// completely on `Damage::Empty`.
struct WinitSoftbufferSurface {
    window: Rc<Window>,
    softbuffer: Surface<OwnedDisplayHandle, Rc<Window>>,
    backing: Option<sk::Surface>,
    size: [u32; 2],
    valid: bool,
}

impl WinitSoftbufferSurface {
    fn new(
        window: Rc<Window>,
        softbuffer: Surface<OwnedDisplayHandle, Rc<Window>>,
        size: PhysicalSize<u32>,
    ) -> Result<Self> {
        let mut s = Self {
            window,
            softbuffer,
            backing: None,
            size: [0, 0],
            valid: false,
        };
        s.resize(size)?;
        Ok(s)
    }

    fn resize(&mut self, size: PhysicalSize<u32>) -> Result<()> {
        let next = [size.width, size.height];
        if next == self.size && (next[0] == 0 || self.backing.is_some()) {
            return Ok(());
        }
        self.size = next;
        self.valid = false;
        if size.width == 0 || size.height == 0 {
            self.backing = None;
            return Ok(());
        }
        let w = i32::try_from(size.width)?;
        let h = i32::try_from(size.height)?;
        let info = sk::ImageInfo::new_n32_premul((w, h), None);
        self.backing = Some(
            sk::surfaces::raster(&info, None, Some(&crate::surface_props()))
                .context("allocate persistent desktop raster surface")?,
        );
        Ok(())
    }
}

struct WinitSoftbufferTarget<'a> {
    window: &'a Window,
    softbuffer: &'a mut Surface<OwnedDisplayHandle, Rc<Window>>,
    backing: &'a mut sk::Surface,
    size: [u32; 2],
    age: u8,
}

impl SurfaceTarget for WinitSoftbufferTarget<'_> {
    fn buffer_age(&self) -> u8 {
        self.age
    }

    fn canvas(&mut self) -> &sk::Canvas {
        self.backing.canvas()
    }

    fn flush_and_submit(&mut self) -> std::result::Result<(), HostError> {
        Ok(())
    }

    fn present(&mut self) -> std::result::Result<(), HostError> {
        let (Some(w), Some(h)) = (NonZeroU32::new(self.size[0]), NonZeroU32::new(self.size[1]))
        else {
            return Err(HostError::TransientUnavailable(
                "zero-sized desktop surface".into(),
            ));
        };
        self.softbuffer
            .resize(w, h)
            .map_err(|err| HostError::SurfaceCreation(format!("resize softbuffer: {err}")))?;
        let mut buffer = self
            .softbuffer
            .buffer_mut()
            .map_err(|err| HostError::PresentFailed(format!("acquire softbuffer: {err}")))?;
        let iw = i32::try_from(self.size[0])
            .map_err(|_| HostError::InvalidConfig("surface width exceeds i32::MAX"))?;
        let ih = i32::try_from(self.size[1])
            .map_err(|_| HostError::InvalidConfig("surface height exceeds i32::MAX"))?;
        let info = sk::ImageInfo::new_n32_premul((iw, ih), None);
        let row_bytes = (self.size[0] as usize)
            .checked_mul(4)
            .ok_or(HostError::InvalidConfig("desktop row_bytes overflow"))?;
        let dst = bytemuck::cast_slice_mut::<u32, u8>(&mut buffer);
        if !self.backing.read_pixels(&info, dst, row_bytes, (0, 0)) {
            return Err(HostError::PresentFailed(
                "read pixels from persistent desktop surface".into(),
            ));
        }
        to_xrgb(&mut buffer);
        self.window.pre_present_notify();
        buffer
            .present()
            .map_err(|err| HostError::PresentFailed(format!("present softbuffer: {err}")))
    }
}

impl RenderSurface for WinitSoftbufferSurface {
    type Target<'a> = WinitSoftbufferTarget<'a>;

    fn can_skip_empty_damage(&self) -> bool {
        self.valid && self.backing.is_some()
    }

    fn acquire(&mut self) -> std::result::Result<Self::Target<'_>, HostError> {
        if self.size[0] == 0 || self.size[1] == 0 {
            return Err(HostError::TransientUnavailable(
                "minimized desktop window".into(),
            ));
        }
        let Some(backing) = self.backing.as_mut() else {
            return Err(HostError::TransientUnavailable(
                "desktop backing surface not allocated".into(),
            ));
        };
        let age = if self.valid { 1 } else { 0 };
        Ok(WinitSoftbufferTarget {
            window: &self.window,
            softbuffer: &mut self.softbuffer,
            backing,
            size: self.size,
            age,
        })
    }

    fn invalidate_current_target(&mut self) {
        self.valid = false;
    }

    fn on_present_committed(&mut self) {
        self.valid = true;
    }
}

/// Bridges `HostImeCommand`s and Winit `WindowEvent::Ime` into `lim_input::ImeEvent`.
struct WinitImeMirror {
    session: ImeSession,
    active_conn: Option<ImeConnectionId>,
    ime_allowed: bool,
    ime_area: Option<(f32, f32)>,
    composing: bool,
}

impl WinitImeMirror {
    fn new(token: InputViewToken) -> Self {
        Self {
            session: ImeSession::new(token),
            active_conn: None,
            ime_allowed: false,
            ime_area: None,
            composing: false,
        }
    }

    fn apply_commands(&mut self, window: &Window, cmds: Vec<HostImeCommand>) {
        for cmd in cmds {
            match cmd {
                HostImeCommand::Open {
                    connection,
                    config,
                    state,
                    geometry,
                } => {
                    self.active_conn = Some(connection);
                    let _ = self.session.open(config, state);
                    self.composing = self
                        .session
                        .state()
                        .is_some_and(|s| s.composing.is_some());
                    if let Some(geom) = geometry {
                        self.apply_geometry(window, geom);
                    }
                }
                HostImeCommand::SetState { connection, state }
                    if self.active_conn == Some(connection) =>
                {
                    if let Some(local) = self.session.active_connection() {
                        let _ = self.session.set_state(local, state);
                        self.composing = self
                            .session
                            .state()
                            .is_some_and(|s| s.composing.is_some());
                    }
                }
                HostImeCommand::SetGeometry {
                    connection,
                    geometry,
                } if self.active_conn == Some(connection) => {
                    self.apply_geometry(window, geometry);
                }
                HostImeCommand::Close { connection }
                    if self.active_conn == Some(connection) =>
                {
                    self.active_conn = None;
                    let _ = self.session.close(lim_input::ImeCloseReason::AppClosed);
                    self.composing = false;
                    self.ime_area = None;
                }
                _ => {}
            }
        }
        self.sync_allowed(window);
    }

    fn sync_allowed(&mut self, window: &Window) {
        let allow = self.active_conn.is_some() && window.has_focus();
        if allow != self.ime_allowed {
            self.ime_allowed = allow;
            self.ime_area = None;
            window.set_ime_allowed(allow);
        }
    }

    fn apply_geometry(&mut self, window: &Window, geom: lim_input::ImeGeometry) {
        if let Ok(Some(rect)) = geom.candidate_anchor_in_view() {
            let pos = (rect.x, rect.y);
            if self.ime_area != Some(pos) {
                window.set_ime_cursor_area(
                    LogicalPosition::new(pos.0, pos.1),
                    LogicalSize::new(rect.width.max(1.0), rect.height.max(22.0)),
                );
                self.ime_area = Some(pos);
            }
        }
    }

    fn handle_preedit(
        &mut self,
        text: &str,
        cursor: Option<(usize, usize)>,
    ) -> Option<ImeEvent> {
        let conn = self.active_conn?;
        let rel = match cursor {
            Some((start, end)) => {
                let s = utf8_to_utf16(text, start.min(text.len())).unwrap_or(0);
                let e = utf8_to_utf16(text, end.min(text.len())).unwrap_or(s);
                Utf16Range::new(s.min(e), s.max(e))
            }
            None => {
                let end = lim_input::utf16_len(text);
                Utf16Range::collapsed(end)
            }
        };
        let ev = self.session.apply_marked_text(text, rel, None).ok()?;
        self.composing = !text.is_empty();
        Some(remap_ime_connection(ev, conn))
    }

    fn handle_commit(&mut self, text: &str) -> Option<ImeEvent> {
        let conn = self.active_conn?;
        self.composing = false;
        let ev = self.session.apply_insert_text(text, None).ok()?;
        Some(remap_ime_connection(ev, conn))
    }

    fn clear_preedit(&mut self) -> Option<ImeEvent> {
        if !self.composing {
            return None;
        }
        self.handle_preedit("", Some((0, 0)))
    }
}

fn remap_ime_connection(ev: ImeEvent, connection: ImeConnectionId) -> ImeEvent {
    match ev {
        ImeEvent::StateChanged { state, .. } => ImeEvent::StateChanged { connection, state },
        ImeEvent::Action { action, .. } => ImeEvent::Action { connection, action },
        ImeEvent::Command { command, .. } => ImeEvent::Command { connection, command },
        ImeEvent::Closed { reason, .. } => ImeEvent::Closed { connection, reason },
    }
}

struct WinitHostRunner {
    fixture: bool,
    viewport: ViewportId,
    driver: HostDriver<MiaoBiliHostApp>,
    pump: FramePump,
    proxy: EventLoopProxy<WinitWake>,
    clock_start: Instant,
    view: Option<WinitView>,
    error: Option<anyhow::Error>,
}

impl WinitHostRunner {
    fn now_ns(&self) -> u64 {
        self.clock_start.elapsed().as_nanos().min(u64::MAX as u128) as u64
    }

    fn teardown(&mut self) {
        self.driver.on_close_requested();
        self.view = None;
    }

    fn fail(&mut self, events: &ActiveEventLoop, err: anyhow::Error) {
        self.error = Some(err);
        self.teardown();
        events.exit();
    }
}

impl ApplicationHandler<WinitWake> for WinitHostRunner {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_some() || events.exiting() {
            return;
        }
        let proxy = self.proxy.clone();
        let on_wakeup: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = proxy.send_event(WinitWake);
        });
        match WinitView::open(
            events,
            self.fixture,
            self.viewport,
            &mut self.driver,
            on_wakeup,
        ) {
            Ok(view) => {
                self.pump.on_surface_reset();
                self.view = Some(view);
            }
            Err(err) => self.fail(events, err),
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, _event: WinitWake) {
        if events.exiting() {
            return;
        }
        let now_ns = self.now_ns();
        match self.driver.step_async_at(now_ns) {
            Ok(needs_redraw) => {
                if let Some(view) = self.view.as_mut() {
                    view.sync_from_driver(&mut self.driver);
                    if view.geometry_request == GeometryRequest::Apply
                        && let Err(err) = view.apply_geometry(&mut self.driver, &mut self.pump)
                    {
                        self.fail(events, err);
                        return;
                    }
                    if needs_redraw || self.driver.schedule_hint().continuous_redraw {
                        view.request_redraw();
                    }
                }
            }
            Err(err) => self.fail(events, err.into()),
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let now_ns = self.now_ns();
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if events.exiting() || view.window.id() != id {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
            self.teardown();
            events.exit();
            return;
        }
        self.driver.set_clock_ns(now_ns);
        let res = view.handle(
            &mut self.driver,
            &mut self.pump,
            self.viewport,
            now_ns,
            event,
        );
        if let Err(err) = res {
            self.fail(events, err);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let now_ns = self.now_ns();
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if events.exiting() {
            return;
        }
        let now = Instant::now();
        let mut hint = self.driver.schedule_hint();
        if hint.has_due_async_work(now_ns) {
            match self.driver.step_async_at(now_ns) {
                Ok(needs_redraw) => {
                    view.sync_from_driver(&mut self.driver);
                    if view.geometry_request == GeometryRequest::Apply
                        && let Err(err) = view.apply_geometry(&mut self.driver, &mut self.pump)
                    {
                        self.fail(events, err);
                        return;
                    }
                    if needs_redraw {
                        view.request_redraw();
                    }
                }
                Err(err) => {
                    self.fail(events, err.into());
                    return;
                }
            }
            hint = self.driver.schedule_hint();
        }

        if !view.visible() {
            if let Some(deadline_ns) = hint.next_deadline_ns {
                let delay = Duration::from_nanos(deadline_ns.saturating_sub(now_ns));
                events.set_control_flow(ControlFlow::WaitUntil(now + delay));
            } else {
                events.set_control_flow(ControlFlow::Wait);
            }
            return;
        }

        if hint.continuous_redraw {
            // Softbuffer has no compositor callback. Track the current monitor's
            // refresh rate and preserve phase across late wakeups and monitor moves.
            let mhz = view
                .window
                .current_monitor()
                .and_then(|m| m.refresh_rate_millihertz())
                .filter(|&hz| hz > 0)
                .unwrap_or(60_000);
            let period = Duration::from_secs_f64(1000. / mhz as f64);
            if now >= view.next_vsync {
                view.request_redraw();
                let next = view.next_vsync + period;
                view.next_vsync = if next > now {
                    next.min(now + period)
                } else {
                    now + period
                };
            }
            events.set_control_flow(ControlFlow::WaitUntil(view.next_vsync));
        } else if hint.has_ready_work {
            view.request_redraw();
            events.set_control_flow(ControlFlow::Wait);
        } else if let Some(deadline_ns) = hint.next_deadline_ns {
            let delay_ns = deadline_ns.saturating_sub(now_ns);
            if delay_ns == 0 {
                view.request_redraw();
                events.set_control_flow(ControlFlow::Wait);
            } else {
                events.set_control_flow(ControlFlow::WaitUntil(
                    now + Duration::from_nanos(delay_ns),
                ));
            }
        } else {
            // Completely idle: zero timers, zero polling, woken exclusively by OS events or WakeupHub.
            events.set_control_flow(ControlFlow::Wait);
        }
    }

    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.driver.detach_view();
        self.view = None;
        events.set_control_flow(ControlFlow::Wait);
    }

    fn exiting(&mut self, _events: &ActiveEventLoop) {
        // Drop native buffers and tear down engine nodes/slots cleanly before runtime exit.
        self.teardown();
    }
}

#[derive(PartialEq)]
enum ActivePointer {
    Mouse,
    Touch(std::collections::HashSet<u64>),
}

#[derive(PartialEq)]
enum GeometryRequest {
    Idle,
    Apply,
    AwaitRestore,
}

// Window positions use global physical coordinates, including negative monitor
// origins. Keep the content size logical across changes in monitor scale.
#[derive(Clone, Copy)]
struct Geometry {
    position: Option<PhysicalPosition<i32>>,
    size: LogicalSize<f64>,
    maximized: bool,
}

impl Geometry {
    fn pip(origin: PhysicalPosition<i32>, screen: PhysicalSize<u32>, dpr: f64) -> Self {
        let logical = screen.to_logical::<f64>(dpr);
        let size = LogicalSize::new(
            logical.width.clamp(PIP_MIN.width as f64, PIP_SIZE.width),
            logical.height.clamp(PIP_MIN.height as f64, PIP_SIZE.height),
        );
        let x = ((logical.width - size.width - PIP_MARGIN).max(0.) * dpr).round();
        let y = ((logical.height - size.height - PIP_MARGIN).max(0.) * dpr).round();
        Self {
            position: Some(PhysicalPosition::new(
                origin.x + x as i32,
                origin.y + y as i32,
            )),
            size,
            maximized: false,
        }
    }

    fn visible_on(
        &self,
        origin: PhysicalPosition<i32>,
        screen: PhysicalSize<u32>,
        dpr: f64,
    ) -> bool {
        let Some(position) = self.position else {
            return true;
        };
        let screen = screen.to_logical::<f64>(dpr);
        let x = (f64::from(position.x) - f64::from(origin.x)) / dpr;
        let y = (f64::from(position.y) - f64::from(origin.y)) / dpr;
        (x + self.size.width).min(screen.width) - x.max(0.) >= 120.
            && (y + self.size.height).min(screen.height) - y.max(0.) >= 80.
    }

    fn restored(mut self, window: &Window) -> Self {
        // The original monitor may have been unplugged while PiP was active.
        if self.position.is_none()
            || window
                .available_monitors()
                .any(|m| self.visible_on(m.position(), m.size(), m.scale_factor()))
        {
            return self;
        }
        if let Some(monitor) = window
            .current_monitor()
            .or_else(|| window.available_monitors().next())
        {
            let dpr = monitor.scale_factor();
            let screen = monitor.size().to_logical::<f64>(dpr);
            let origin = monitor.position();
            self.size.width = self.size.width.min(screen.width * 0.9);
            self.size.height = self.size.height.min(screen.height * 0.9);
            self.position = Some(PhysicalPosition::new(
                origin.x + ((screen.width - self.size.width) * dpr / 2.).round() as i32,
                origin.y + ((screen.height - self.size.height) * dpr / 2.).round() as i32,
            ));
        }
        self
    }
}

#[derive(Debug, PartialEq)]
enum PipDrag {
    Move,
    Resize(ResizeDirection),
}

fn pip_drag(p: LogicalPosition<f64>, size: LogicalSize<f64>) -> Option<PipDrag> {
    use ResizeDirection::*;
    // The PiP expand button starts 44.8 logical pixels from the right, and
    // the bottom controls have 7.2 pixels of padding. Keep both clickable.
    fn edge(value: f64, extent: f64) -> i8 {
        if value < 6. {
            -1
        } else if value >= extent - 6. {
            1
        } else {
            0
        }
    }
    if !(0.0..size.width).contains(&p.x) || !(0.0..size.height).contains(&p.y) {
        return None;
    }
    Some(PipDrag::Resize(
        match (edge(p.x, size.width), edge(p.y, size.height)) {
            (-1, -1) => NorthWest,
            (1, -1) => NorthEast,
            (-1, 1) => SouthWest,
            (1, 1) => SouthEast,
            (-1, 0) => West,
            (1, 0) => East,
            (0, -1) => North,
            (0, 1) => South,
            (0, 0) if p.y < 44. && p.x < size.width - 52. => return Some(PipDrag::Move),
            _ => return None,
        },
    ))
}

struct WinitView {
    surface: WinitSoftbufferSurface,
    window: Rc<Window>,
    size: PhysicalSize<u32>,
    dpr: f64,
    occluded: bool,
    next_vsync: Instant,
    fullscreen: bool,
    fullscreen_pending_since: Option<Instant>,
    windowed: Geometry,
    pip: bool,
    geometry_request: GeometryRequest,
    cursor_icon: CursorIcon,
    cursor: Option<PhysicalPosition<f64>>,
    pointer: Option<ActivePointer>,
    mouse_buttons: u64,
    modifiers: ModifiersState,
    ime: WinitImeMirror,
}

impl WinitView {
    fn open(
        events: &ActiveEventLoop,
        fixture: bool,
        viewport: ViewportId,
        driver: &mut HostDriver<MiaoBiliHostApp>,
        on_wakeup: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self> {
        let mut initial = LogicalSize::new(1440.0_f64, 940.0);
        if let Some(monitor) = events
            .primary_monitor()
            .or_else(|| events.available_monitors().next())
        {
            let screen = monitor.size().to_logical::<f64>(monitor.scale_factor());
            initial.width = initial.width.min(screen.width * 0.9);
            initial.height = initial.height.min(screen.height * 0.9);
        }
        let attributes = Window::default_attributes()
            .with_title(miaobb_native_host::app_name(fixture))
            .with_window_icon(Some(window_icon(miaobb_native_host::test_branding(fixture))?))
            .with_inner_size(initial)
            .with_min_inner_size(WINDOW_MIN);
        let window = Rc::new(
            events
                .create_window(attributes)
                .context("create the MiaoBili window")?,
        );
        let context = softbuffer::Context::new(events.owned_display_handle())
            .map_err(|err| anyhow!("initialize softbuffer: {err}"))?;
        let softbuffer = Surface::new(&context, window.clone())
            .map_err(|err| anyhow!("create desktop surface: {err}"))?;
        let size = window.inner_size();
        let dpr = window.scale_factor();
        let surface = WinitSoftbufferSurface::new(window.clone(), softbuffer, size)?;
        let token = ViewToken::new(viewport, 1);
        let metrics = ViewMetrics::new([size.width.max(1), size.height.max(1)], dpr as f32);
        let settings = PlatformSettings {
            brightness: window.theme().map(|t| {
                if t == Theme::Dark {
                    Brightness::Dark
                } else {
                    Brightness::Light
                }
            }),
            ..Default::default()
        };
        driver
            .attach_view_with_wakeup(token, metrics, &settings, Some(on_wakeup))
            .map_err(|err| anyhow!("attach desktop view: {err}"))?;

        let mut view = Self {
            surface,
            windowed: Geometry {
                position: window.outer_position().ok(),
                size: initial,
                maximized: window.is_maximized(),
            },
            window,
            size,
            dpr,
            occluded: false,
            next_vsync: Instant::now(),
            fullscreen: false,
            fullscreen_pending_since: None,
            pip: false,
            geometry_request: GeometryRequest::Idle,
            cursor_icon: CursorIcon::Default,
            cursor: None,
            pointer: None,
            mouse_buttons: 0,
            modifiers: ModifiersState::empty(),
            ime: WinitImeMirror::new(token.to_input_view_token()),
        };
        view.sync_from_driver(driver);
        view.request_redraw();
        Ok(view)
    }

    fn visible(&self) -> bool {
        !self.occluded && self.size.width > 0 && self.size.height > 0
    }

    fn request_redraw(&self) {
        if self.visible() {
            self.window.request_redraw();
        }
    }

    fn resize(
        &mut self,
        driver: &mut HostDriver<MiaoBiliHostApp>,
        pump: &mut FramePump,
        size: PhysicalSize<u32>,
        dpr: f64,
    ) -> Result<()> {
        self.size = size;
        self.dpr = dpr;
        self.ime.ime_area = None;
        self.surface.resize(size)?;
        pump.on_surface_reset();
        if size.width > 0 && size.height > 0 {
            let metrics = ViewMetrics::new([size.width, size.height], dpr as f32);
            driver
                .on_metrics_changed(metrics)
                .map_err(|err| anyhow!("update desktop metrics: {err}"))?;
        } else {
            let _ = driver.on_event(HostEvent::Occluded(true));
        }
        Ok(())
    }

    fn reconcile_fullscreen_pending(&mut self) {
        let Some(since) = self.fullscreen_pending_since else {
            return;
        };
        if self.window.fullscreen().is_some() == self.fullscreen
            || since.elapsed() >= Duration::from_millis(500)
        {
            self.fullscreen_pending_since = None;
        }
    }

    fn remember_windowed(&mut self, position: Option<PhysicalPosition<i32>>) {
        self.reconcile_fullscreen_pending();
        if self.pip
            || self.fullscreen
            || self.fullscreen_pending_since.is_some()
            || self.geometry_request != GeometryRequest::Idle
        {
            return;
        }
        self.windowed.maximized = self.window.is_maximized();
        if !self.windowed.maximized && self.size.width > 0 && self.size.height > 0 {
            self.windowed.position = position.or(self.windowed.position);
            self.windowed.size = self.size.to_logical(self.dpr);
        }
    }

    fn set_fullscreen(&mut self, enabled: bool) {
        self.fullscreen = enabled;
        self.fullscreen_pending_since = Some(Instant::now());
        self.window
            .set_fullscreen(enabled.then_some(Fullscreen::Borderless(None)));
    }

    fn apply_geometry(
        &mut self,
        driver: &mut HostDriver<MiaoBiliHostApp>,
        pump: &mut FramePump,
    ) -> Result<()> {
        // Wayland can reject sizing until the compositor leaves fullscreen
        // or maximized mode. Apply once after that so users can resize freely.
        if self.fullscreen || self.window.fullscreen().is_some() || self.window.is_maximized() {
            return Ok(());
        }
        self.geometry_request = GeometryRequest::Idle;
        let target = if self.pip {
            self.window.current_monitor().map_or(
                Geometry {
                    position: None,
                    size: PIP_SIZE,
                    maximized: false,
                },
                |monitor| Geometry::pip(monitor.position(), monitor.size(), self.dpr),
            )
        } else {
            self.windowed = self.windowed.restored(&self.window);
            self.windowed
        };
        if let Some(position) = target.position {
            self.window.set_outer_position(position);
        }
        if let Some(size) = self.window.request_inner_size(target.size) {
            self.resize(driver, pump, size, self.window.scale_factor())?;
            self.request_redraw();
        } else if !self.pip && self.size != target.size.to_physical::<u32>(self.dpr) {
            self.geometry_request = GeometryRequest::AwaitRestore;
        }
        if target.maximized {
            self.window.set_maximized(true);
        }
        Ok(())
    }

    fn sync_from_driver(&mut self, driver: &mut HostDriver<MiaoBiliHostApp>) {
        self.reconcile_fullscreen_pending();
        // Apply window commands queued by the app (fullscreen, etc.).
        let mut target_fullscreen = driver.app().fullscreen();
        for cmd in driver.take_window_commands() {
            if let HostWindowCommand::SetFullscreen { enabled, .. } = cmd {
                target_fullscreen = enabled;
            }
        }
        let target_pip = driver.app().pip();
        if !self.pip && !self.fullscreen && (target_pip || target_fullscreen) {
            self.remember_windowed(self.window.outer_position().ok());
        }
        if self.fullscreen && !target_fullscreen {
            self.set_fullscreen(false);
        }
        if self.pip != target_pip {
            self.pip = target_pip;
            self.pointer = None;
            self.cursor = None;
            self.mouse_buttons = 0;
            if self.window.is_maximized() || (self.pip && self.windowed.maximized) {
                self.window.set_maximized(false);
            }
            self.window.set_decorations(!self.pip);
            self.window
                .set_min_inner_size(Some(if self.pip { PIP_MIN } else { WINDOW_MIN }));
            self.window.set_window_level(if self.pip {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            });
            self.geometry_request = GeometryRequest::Apply;
        }
        if !self.fullscreen && target_fullscreen {
            self.set_fullscreen(true);
        }

        let icon = match self.pip_drag() {
            Some(PipDrag::Move) => CursorIcon::Move,
            Some(PipDrag::Resize(direction)) => direction.into(),
            None => match driver.cursor() {
                HostCursor::Pointer if self.cursor.is_some() => CursorIcon::Pointer,
                HostCursor::IBeam if self.cursor.is_some() => CursorIcon::Text,
                _ => CursorIcon::Default,
            },
        };
        if self.cursor_icon != icon {
            self.cursor_icon = icon;
            self.window.set_cursor(icon);
        }

        let ime_cmds = driver.take_ime_commands();
        self.ime.apply_commands(&self.window, ime_cmds);
    }

    fn pip_drag(&self) -> Option<PipDrag> {
        if !self.pip || self.pointer.is_some() {
            return None;
        }
        pip_drag(
            self.cursor?.to_logical(self.dpr),
            self.size.to_logical(self.dpr),
        )
    }

    fn handle(
        &mut self,
        driver: &mut HostDriver<MiaoBiliHostApp>,
        pump: &mut FramePump,
        viewport: ViewportId,
        now_ns: u64,
        event: WindowEvent,
    ) -> Result<()> {
        let mut request_redraw = false;
        match event {
            WindowEvent::RedrawRequested => {
                if self.visible() {
                    driver
                        .step_frame_at(now_ns)
                        .map_err(|err| anyhow!("step desktop frame: {err}"))?;
                    let mut gpu = GpuImportContext::raster(pump.gpu_generation());
                    driver
                        .run_gpu_import(&mut gpu)
                        .map_err(|err| anyhow!("desktop gpu import: {err}"))?;
                    let bg = driver.background();
                    match pump.draw_frame(driver.engine_mut(), viewport, &mut self.surface, bg) {
                        Ok(_) => {}
                        Err(HostError::TransientUnavailable(_)) => return Ok(()),
                        Err(err) => return Err(anyhow!("draw desktop frame: {err}")),
                    }
                    self.sync_from_driver(driver);
                    if self.geometry_request == GeometryRequest::Apply {
                        self.apply_geometry(driver, pump)?;
                    }
                }
                return Ok(());
            }
            WindowEvent::Resized(size) => {
                self.reconcile_fullscreen_pending();
                let fullscreen = self.window.fullscreen().is_some();
                if fullscreen == self.fullscreen {
                    self.fullscreen_pending_since = None;
                } else if self.fullscreen_pending_since.is_none() {
                    self.fullscreen = fullscreen;
                    let _ = driver.on_event(HostEvent::WindowStateChanged(WindowStateSnapshot {
                        fullscreen_actual: fullscreen,
                        ..Default::default()
                    }));
                }
                self.resize(driver, pump, size, self.window.scale_factor())?;
                if self.geometry_request == GeometryRequest::AwaitRestore {
                    self.geometry_request = GeometryRequest::Idle;
                }
                self.remember_windowed(None);
                request_redraw = true;
            }
            WindowEvent::Moved(position) => {
                self.remember_windowed(Some(position));
                return Ok(());
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.resize(driver, pump, self.window.inner_size(), scale_factor)?;
                self.remember_windowed(None);
                request_redraw = true;
            }
            WindowEvent::ThemeChanged(theme) => {
                let settings = PlatformSettings {
                    brightness: Some(if theme == Theme::Dark {
                        Brightness::Dark
                    } else {
                        Brightness::Light
                    }),
                    ..Default::default()
                };
                driver
                    .on_platform_settings_changed(settings)
                    .map_err(|err| anyhow!("apply theme change: {err}"))?;
                request_redraw = true;
            }
            WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                if hidden {
                    self.modifiers = ModifiersState::empty();
                    self.cursor = None;
                    self.pointer = None;
                    self.mouse_buttons = 0;
                    if let Some(ev) = self.ime.clear_preedit() {
                        let _ = driver.on_ime_event(ev);
                    }
                }
                let res = driver
                    .on_event(HostEvent::Occluded(hidden))
                    .map_err(|err| anyhow!("occluded event: {err}"))?;
                request_redraw = res.needs_redraw;
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.modifiers = ModifiersState::empty();
                    self.cursor = None;
                    self.pointer = None;
                    self.mouse_buttons = 0;
                    if let Some(ev) = self.ime.clear_preedit() {
                        let _ = driver.on_ime_event(ev);
                    }
                } else {
                    self.reconcile_fullscreen_pending();
                    self.ime.ime_area = None;
                }
                let res = driver
                    .on_event(HostEvent::Focused(focused))
                    .map_err(|err| anyhow!("focus event: {err}"))?;
                request_redraw = res.needs_redraw;
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                return Ok(());
            }
            WindowEvent::Ime(Ime::Disabled) => {
                if let Some(ev) = self.ime.clear_preedit() {
                    let res = driver
                        .on_ime_event(ev)
                        .map_err(|err| anyhow!("ime disabled: {err}"))?;
                    request_redraw = res.needs_redraw;
                }
            }
            WindowEvent::Ime(Ime::Enabled) => {
                self.ime.ime_area = None;
                return Ok(());
            }
            WindowEvent::Ime(Ime::Preedit(text, cursor)) if self.ime.ime_allowed => {
                if let Some(ev) = self.ime.handle_preedit(&text, cursor) {
                    let res = driver
                        .on_ime_event(ev)
                        .map_err(|err| anyhow!("ime preedit: {err}"))?;
                    request_redraw = res.needs_redraw;
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) if self.ime.ime_allowed => {
                if let Some(ev) = self.ime.handle_commit(&text) {
                    let res = driver
                        .on_ime_event(ev)
                        .map_err(|err| anyhow!("ime commit: {err}"))?;
                    request_redraw = res.needs_redraw;
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                // Always deliver key release so held Right-arrow 2x boost unwinds
                // even if synthetic after focus loss or during IME composition.
                let is_release = !event.state.is_pressed();
                if is_release || (!is_synthetic && !self.ime.composing) {
                    let lim_ev = winit_key_to_lim(&event, self.modifiers, now_ns, is_synthetic);
                    let res = driver
                        .push_raw_key_event(lim_ev)
                        .map_err(|err| anyhow!("key event: {err}"))?;
                    request_redraw = res.needs_redraw;
                }
            }
            WindowEvent::CursorMoved { position, .. }
                if !matches!(self.pointer, Some(ActivePointer::Touch(_))) =>
            {
                self.cursor = Some(position);
                let phase = if self.mouse_buttons != 0 {
                    PointerPhase::Move
                } else {
                    PointerPhase::Hover
                };
                let datum = PointerData::new(
                    now_ns,
                    1,
                    0,
                    PointerKind::Mouse,
                    phase,
                    [position.x, position.y],
                    self.mouse_buttons,
                );
                let res = driver
                    .push_pointer_data(datum)
                    .map_err(|err| anyhow!("cursor move: {err}"))?;
                request_redraw = res.needs_redraw;
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                if !matches!(self.pointer, Some(ActivePointer::Touch(_))) {
                    self.pointer = None;
                    self.mouse_buttons = 0;
                    let datum = PointerData::new(
                        now_ns,
                        1,
                        0,
                        PointerKind::Mouse,
                        PointerPhase::Remove,
                        [0.0, 0.0],
                        0,
                    );
                    let res = driver
                        .push_pointer_data(datum)
                        .map_err(|err| anyhow!("cursor left: {err}"))?;
                    request_redraw = res.needs_redraw;
                }
            }
            WindowEvent::MouseInput {
                state,
                button: button @ (MouseButton::Left | MouseButton::Right),
                ..
            } => {
                let Some(position) = self.cursor else {
                    return Ok(());
                };
                match state {
                    ElementState::Pressed if self.pointer.is_none() => {
                        if button == MouseButton::Left
                            && let Some(drag) = self.pip_drag()
                        {
                            let result = match drag {
                                PipDrag::Move => self.window.drag_window(),
                                PipDrag::Resize(direction) => {
                                    self.window.drag_resize_window(direction)
                                }
                            };
                            if let Err(error) = result {
                                eprintln!("MiaoBili PiP window drag: {error}");
                            }
                            return Ok(());
                        }
                        self.pointer = Some(ActivePointer::Mouse);
                        self.mouse_buttons = if button == MouseButton::Right {
                            pointer_buttons::SECONDARY
                        } else {
                            pointer_buttons::PRIMARY
                        };
                        let datum = PointerData::new(
                            now_ns,
                            1,
                            0,
                            PointerKind::Mouse,
                            PointerPhase::Down,
                            [position.x, position.y],
                            self.mouse_buttons,
                        );
                        let res = driver
                            .push_pointer_data(datum)
                            .map_err(|err| anyhow!("mouse down: {err}"))?;
                        request_redraw = res.needs_redraw;
                    }
                    ElementState::Released if self.pointer == Some(ActivePointer::Mouse) => {
                        self.pointer = None;
                        self.mouse_buttons = 0;
                        let datum = PointerData::new(
                            now_ns,
                            1,
                            0,
                            PointerKind::Mouse,
                            PointerPhase::Up,
                            [position.x, position.y],
                            0,
                        );
                        let res = driver
                            .push_pointer_data(datum)
                            .map_err(|err| anyhow!("mouse up: {err}"))?;
                        request_redraw = res.needs_redraw;
                    }
                    _ => return Ok(()),
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Back,
                ..
            } => {
                let res = driver
                    .push_back_requested()
                    .map_err(|err| anyhow!("mouse back: {err}"))?;
                request_redraw = res.needs_redraw;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let signal = scroll_signal(delta);
                let pos = self
                    .cursor
                    .map_or([0.0, 0.0], |p| [p.x, p.y]);
                let mut datum = PointerData::new(
                    now_ns,
                    1,
                    0,
                    PointerKind::Mouse,
                    PointerPhase::Hover,
                    pos,
                    self.mouse_buttons,
                );
                datum.signal = signal;
                let res = driver
                    .push_pointer_data(datum)
                    .map_err(|err| anyhow!("mouse wheel: {err}"))?;
                request_redraw = res.needs_redraw;
            }
            WindowEvent::Touch(touch) => {
                // Forward every contact. The app chooses single-contact routing
                // or the gallery arena, while emulated mouse events stay gated.
                if self.pointer.is_none() && touch.phase == TouchPhase::Started {
                    self.pointer = Some(ActivePointer::Touch(Default::default()));
                }
                let Some(ActivePointer::Touch(ids)) = self.pointer.as_mut() else {
                    return Ok(());
                };
                let (phase, buttons) = match touch.phase {
                    TouchPhase::Started if ids.insert(touch.id) => {
                        self.cursor = None;
                        (PointerPhase::Down, pointer_buttons::PRIMARY)
                    }
                    _ if !ids.contains(&touch.id) => return Ok(()),
                    TouchPhase::Moved => (PointerPhase::Move, pointer_buttons::PRIMARY),
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        ids.remove(&touch.id);
                        if ids.is_empty() {
                            self.pointer = None;
                        }
                        (
                            if touch.phase == TouchPhase::Ended {
                                PointerPhase::Up
                            } else {
                                PointerPhase::Cancel
                            },
                            0,
                        )
                    }
                    _ => return Ok(()),
                };
                let datum = PointerData::new(
                    now_ns,
                    2,
                    touch.id,
                    PointerKind::Touch,
                    phase,
                    [touch.location.x, touch.location.y],
                    buttons,
                );
                let res = driver
                    .push_pointer_data(datum)
                    .map_err(|err| anyhow!("touch event: {err}"))?;
                request_redraw = res.needs_redraw;
            }
            _ => return Ok(()),
        }
        self.sync_from_driver(driver);
        if self.geometry_request == GeometryRequest::Apply {
            self.apply_geometry(driver, pump)?;
        }
        if request_redraw || driver.schedule_hint().has_ready_work {
            self.request_redraw();
        }
        Ok(())
    }
}

fn scroll_signal(delta: MouseScrollDelta) -> PointerSignal {
    // winit reports content movement; lim-input uses positive delta[1] for
    // scrolling the viewport down the page (matching macOS/Android/Web).
    match delta {
        MouseScrollDelta::LineDelta(x, y) => PointerSignal::Scroll {
            delta: [f64::from(-x), f64::from(-y)],
            unit: ScrollUnit::Line,
        },
        MouseScrollDelta::PixelDelta(p) => PointerSignal::Scroll {
            delta: [-p.x, -p.y],
            unit: ScrollUnit::PhysicalPixel,
        },
    }
}

fn winit_modifiers(mods: ModifiersState) -> Modifiers {
    let mut out = Modifiers::empty();
    if mods.shift_key() {
        out |= Modifiers::SHIFT;
    }
    if mods.control_key() {
        out |= Modifiers::CONTROL;
    }
    if mods.alt_key() {
        out |= Modifiers::ALT;
    }
    if mods.super_key() {
        out |= Modifiers::META;
    }
    out
}

fn winit_physical_key(physical: WinitPhysical) -> LimPhysicalKey {
    use KeyCode as C;
    use LimPhysicalKey as P;
    match physical {
        WinitPhysical::Code(code) => match code {
            C::KeyA => P::KEY_A,
            C::KeyB => P::KEY_B,
            C::KeyC => P::KEY_C,
            C::KeyD => P::KEY_D,
            C::KeyE => P::KEY_E,
            C::KeyF => P::KEY_F,
            C::KeyG => P::KEY_G,
            C::KeyH => P::KEY_H,
            C::KeyI => P::KEY_I,
            C::KeyJ => P::KEY_J,
            C::KeyK => P::KEY_K,
            C::KeyL => P::KEY_L,
            C::KeyM => P::KEY_M,
            C::KeyN => P::KEY_N,
            C::KeyO => P::KEY_O,
            C::KeyP => P::KEY_P,
            C::KeyQ => P::KEY_Q,
            C::KeyR => P::KEY_R,
            C::KeyS => P::KEY_S,
            C::KeyT => P::KEY_T,
            C::KeyU => P::KEY_U,
            C::KeyV => P::KEY_V,
            C::KeyW => P::KEY_W,
            C::KeyX => P::KEY_X,
            C::KeyY => P::KEY_Y,
            C::KeyZ => P::KEY_Z,
            C::Digit1 => P::DIGIT_1,
            C::Digit2 => P::DIGIT_2,
            C::Digit3 => P::DIGIT_3,
            C::Digit4 => P::DIGIT_4,
            C::Digit5 => P::DIGIT_5,
            C::Digit6 => P::DIGIT_6,
            C::Digit7 => P::DIGIT_7,
            C::Digit8 => P::DIGIT_8,
            C::Digit9 => P::DIGIT_9,
            C::Digit0 => P::DIGIT_0,
            C::Enter | C::NumpadEnter => P::ENTER,
            C::Escape => P::ESCAPE,
            C::Backspace => P::BACKSPACE,
            C::Tab => P::TAB,
            C::Space => P::SPACE,
            C::Minus => P::MINUS,
            C::Equal => P::EQUAL,
            C::BracketLeft => P::BRACKET_LEFT,
            C::BracketRight => P::BRACKET_RIGHT,
            C::Backslash => P::BACKSLASH,
            C::Semicolon => P::SEMICOLON,
            C::Quote => P::QUOTE,
            C::Backquote => P::BACKQUOTE,
            C::Comma => P::COMMA,
            C::Period => P::PERIOD,
            C::Slash => P::SLASH,
            C::CapsLock => P::CAPS_LOCK,
            C::F1 => P::F1,
            C::F2 => P::F2,
            C::F3 => P::F3,
            C::F4 => P::F4,
            C::F5 => P::F5,
            C::F6 => P::F6,
            C::F7 => P::F7,
            C::F8 => P::F8,
            C::F9 => P::F9,
            C::F10 => P::F10,
            C::F11 => P::F11,
            C::F12 => P::F12,
            C::ScrollLock => P::SCROLL_LOCK,
            C::Insert => P::INSERT,
            C::Home => P::HOME,
            C::PageUp => P::PAGE_UP,
            C::Delete => P::DELETE,
            C::End => P::END,
            C::PageDown => P::PAGE_DOWN,
            C::ArrowRight => P::ARROW_RIGHT,
            C::ArrowLeft => P::ARROW_LEFT,
            C::ArrowDown => P::ARROW_DOWN,
            C::ArrowUp => P::ARROW_UP,
            C::NumLock => P::NUM_LOCK,
            C::ControlLeft => P::CONTROL_LEFT,
            C::ShiftLeft => P::SHIFT_LEFT,
            C::AltLeft => P::ALT_LEFT,
            C::SuperLeft => P::META_LEFT,
            C::ControlRight => P::CONTROL_RIGHT,
            C::ShiftRight => P::SHIFT_RIGHT,
            C::AltRight => P::ALT_RIGHT,
            C::SuperRight => P::META_RIGHT,
            other => P(P::VENDOR_UNKNOWN_FLAG | 0x0400_0000 | ((other as u32) & 0x00FF_FFFF)),
        },
        WinitPhysical::Unidentified(native) => {
            let code = match native {
                winit::keyboard::NativeKeyCode::Unidentified => 0,
                winit::keyboard::NativeKeyCode::Android(n)
                | winit::keyboard::NativeKeyCode::Xkb(n) => n,
                winit::keyboard::NativeKeyCode::MacOS(n)
                | winit::keyboard::NativeKeyCode::Windows(n) => u32::from(n),
            };
            P(P::VENDOR_UNKNOWN_FLAG | 0x0500_0000 | (code & 0x00FF_FFFF))
        }
    }
}

fn winit_logical_key(key: &WinitKey) -> LogicalKey {
    use LogicalKey as L;
    use NamedKey as N;
    match key {
        WinitKey::Character(s) => s
            .chars()
            .next()
            .map_or_else(|| L::from_platform_unknown(b'W', 0), L::from_char),
        WinitKey::Named(named) => match named {
            N::Enter => L::ENTER,
            N::Escape => L::ESCAPE,
            N::Backspace => L::BACKSPACE,
            N::Tab => L::TAB,
            N::Space => L::SPACE,
            N::Delete => L::DELETE,
            N::Insert => L::INSERT,
            N::Home => L::HOME,
            N::End => L::END,
            N::PageUp => L::PAGE_UP,
            N::PageDown => L::PAGE_DOWN,
            N::ArrowLeft => L::ARROW_LEFT,
            N::ArrowRight => L::ARROW_RIGHT,
            N::ArrowUp => L::ARROW_UP,
            N::ArrowDown => L::ARROW_DOWN,
            N::CapsLock => L::CAPS_LOCK,
            N::NumLock => L::NUM_LOCK,
            N::ScrollLock => L::SCROLL_LOCK,
            N::F1 => L::F1,
            N::F2 => L::F2,
            N::F3 => L::F3,
            N::F4 => L::F4,
            N::F5 => L::F5,
            N::F6 => L::F6,
            N::F7 => L::F7,
            N::F8 => L::F8,
            N::F9 => L::F9,
            N::F10 => L::F10,
            N::F11 => L::F11,
            N::F12 => L::F12,
            N::BrowserBack | N::GoBack => vendor_keys::BROWSER_BACK,
            N::BrowserSearch => vendor_keys::BROWSER_SEARCH,
            N::BrowserRefresh => vendor_keys::BROWSER_REFRESH,
            N::MediaPlayPause => vendor_keys::MEDIA_PLAY_PAUSE,
            N::Copy => vendor_keys::COPY,
            N::Paste => vendor_keys::PASTE,
            other => L::from_platform_unknown(b'W', *other as u32),
        },
        WinitKey::Dead(Some(ch)) => L::from_char(*ch),
        WinitKey::Dead(None) | WinitKey::Unidentified(_) => L::from_platform_unknown(b'W', 1),
    }
}

fn winit_key_to_lim(
    event: &KeyEvent,
    modifiers: ModifiersState,
    timestamp_ns: u64,
    synthesized: bool,
) -> LimKeyEvent {
    let phase = if !event.state.is_pressed() {
        KeyPhase::Up
    } else if event.repeat {
        KeyPhase::Repeat
    } else {
        KeyPhase::Down
    };
    LimKeyEvent {
        timestamp_ns,
        device: 1,
        physical: winit_physical_key(event.physical_key),
        logical: winit_logical_key(&event.logical_key),
        phase,
        modifiers: winit_modifiers(modifiers),
        text: event.text.as_deref().map(str::to_owned),
        synthesized,
    }
}

// Skia's native premultiplied format depends on its build. The desktop is
// opaque and softbuffer requires 0x00RRGGBB, including the zero high byte.
fn to_xrgb(pixels: &mut [u32]) {
    if ColorType::N32 == ColorType::RGBA8888 {
        for pixel in pixels {
            *pixel = pixel.to_be() >> 8;
        }
    } else {
        for pixel in pixels {
            *pixel = pixel.to_le() & 0x00ff_ffff;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_launcher_svgs_render_as_window_icons() {
        window_icon(false).unwrap();
        window_icon(true).unwrap();
    }

    #[test]
    fn pip_uses_logical_margins_on_scaled_secondary_monitor() {
        let origin = PhysicalPosition::new(-1920, -20);
        let screen = PhysicalSize::new(1920, 1080);
        let pip = Geometry::pip(origin, screen, 1.5);
        assert_eq!(pip.size, PIP_SIZE);
        assert_eq!(pip.position, Some(PhysicalPosition::new(-666, 610)));
        assert!(pip.visible_on(origin, screen, 1.5));
        assert!(!pip.visible_on(PhysicalPosition::new(0, 0), screen, 1.));
    }

    #[test]
    fn pip_fits_small_displays_without_crossing_their_origin() {
        let origin = PhysicalPosition::new(123, 100);
        let pip = Geometry::pip(origin, PhysicalSize::new(380, 250), 1.);
        assert_eq!(pip.size, LogicalSize::new(380., 250.));
        assert_eq!(pip.position, Some(origin));
    }

    #[test]
    fn pip_drag_regions_leave_player_controls_available() {
        use ResizeDirection::*;
        let hit = |x, y| pip_drag(LogicalPosition::new(x, y), PIP_SIZE);
        assert_eq!(hit(10., 20.), Some(PipDrag::Move));
        assert_eq!(hit(2., 2.), Some(PipDrag::Resize(NorthWest)));
        assert_eq!(hit(418., 275.), Some(PipDrag::Resize(SouthEast)));
        assert_eq!(hit(417., 120.), Some(PipDrag::Resize(East)));
        assert_eq!(hit(394., 24.), None); // Restore button
        assert_eq!(hit(210., 138.), None); // Video
        assert_eq!(hit(30., 250.), None); // Playback controls
    }

    #[test]
    fn skia_native_pixels_reach_softbuffer_with_correct_channels() {
        let mut pixels = [0; 2];
        {
            let canvas = sk::Canvas::from_raster_direct_n32((2, 1), &mut pixels, None).unwrap();
            canvas.clear(sk::Color::from_argb(255, 0x12, 0x34, 0x56));
        }
        to_xrgb(&mut pixels);
        assert_eq!(pixels, [0x0012_3456; 2]);
    }

    #[test]
    fn wheel_and_touchpad_produce_lim_scroll_signals_with_correct_signs() {
        assert_eq!(
            scroll_signal(MouseScrollDelta::LineDelta(0.0, -1.0)),
            PointerSignal::Scroll {
                delta: [0.0, 1.0],
                unit: ScrollUnit::Line,
            }
        );
        let delta = MouseScrollDelta::PixelDelta(PhysicalPosition::new(30.0, 7.5));
        assert_eq!(
            scroll_signal(delta),
            PointerSignal::Scroll {
                delta: [-30.0, -7.5],
                unit: ScrollUnit::PhysicalPixel,
            }
        );
    }

    #[test]
    fn winit_ime_mirror_tracks_preedit_commit_and_focus_clear_without_residue() {
        let view = ViewToken::new(ViewportId(0), 1).to_input_view_token();
        let mut mirror = WinitImeMirror::new(view);
        let conn = ImeConnectionId(7);
        mirror.active_conn = Some(conn);
        let _ = mirror.session.open(
            lim_input::ImeConfig::default(),
            lim_input::ImeState::from_text_end("前缀"),
        );

        // Full-highlighted preedit emits a composing range rather than committing.
        let Some(ImeEvent::StateChanged { connection, state }) =
            mirror.handle_preedit("nihao", Some((0, 5)))
        else {
            panic!("expected StateChanged for preedit");
        };
        assert_eq!(connection, conn);
        assert!(mirror.composing);
        assert_eq!(state.text, "前缀nihao");
        assert_eq!(state.composing, Some(Utf16Range::new(2, 7)));
        assert_eq!(state.selection, Some(lim_input::ImeSelection::new(2, 7)));

        // Focus loss clears preedit cleanly with zero leftover composing bytes.
        let Some(ImeEvent::StateChanged { state, .. }) = mirror.clear_preedit() else {
            panic!("expected StateChanged for clear_preedit");
        };
        assert!(!mirror.composing);
        assert_eq!(state.text, "前缀");
        assert_eq!(state.composing, None);

        // Preedit followed by Commit replaces marked text cleanly.
        let _ = mirror.handle_preedit("zhong", Some((0, 5)));
        assert!(mirror.composing);
        let Some(ImeEvent::StateChanged { state, .. }) = mirror.handle_commit("中") else {
            panic!("expected StateChanged for commit");
        };
        assert!(!mirror.composing);
        assert_eq!(state.text, "前缀中");
        assert_eq!(state.composing, None);
    }
}
