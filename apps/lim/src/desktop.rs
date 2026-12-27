//! Linux window and input adapter for the shared LIM application.
use std::{
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use arboard::Clipboard;
use skia_safe::{Canvas, ColorType};
use softbuffer::Surface;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    keyboard::{Key as WinitKey, ModifiersState, NamedKey},
    window::{CursorIcon, Fullscreen, ResizeDirection, Theme, Window, WindowId, WindowLevel},
};

use crate::app::{App, Key};

const WINDOW_MIN: LogicalSize<u32> = LogicalSize::new(320, 240);
const PIP_MIN: LogicalSize<u32> = LogicalSize::new(360, 240);
const PIP_SIZE: LogicalSize<f64> = LogicalSize::new(420., 276.);
const PIP_MARGIN: f64 = 24.;

pub fn run(app: App) -> Result<()> {
    let events = EventLoop::new().context("open the desktop display")?;
    let mut desktop = Desktop {
        app,
        view: None,
        error: None,
    };
    let result = events.run_app(&mut desktop);
    // An OS event-loop failure may bypass the normal exiting callback.
    desktop.release_view();
    if let Some(error) = desktop.error {
        return Err(error);
    }
    result.context("run the desktop event loop")
}

struct Desktop {
    app: App,
    view: Option<View>,
    error: Option<anyhow::Error>,
}

impl Desktop {
    fn release_view(&mut self) {
        if let Some(mut view) = self.view.take() {
            view.cancel_input(&mut self.app);
            if view.shortcuts.palette.is_some() {
                // A resumed window gets fresh keyboard state.
                self.app.key(Key::Escape);
            }
        }
    }
}

impl ApplicationHandler for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_some() || events.exiting() {
            return;
        }
        match View::open(events, &mut self.app) {
            Ok(view) => self.view = Some(view),
            Err(error) => {
                self.error = Some(error);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else { return };
        if events.exiting() || view.window.id() != id {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
            events.exit();
        } else if let Err(error) = view.handle(&mut self.app, event) {
            self.error = Some(error);
            events.exit();
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(view) = &mut self.view else { return };
        if events.exiting() {
            return;
        }

        // A redraw can wake winit immediately. Keep the app's deadline across
        // those wakes so video stays paced and unrelated events can't starve it.
        let now = Instant::now();
        let due = now >= view.next_tick;
        if due && self.app.tick() {
            view.sync(&mut self.app);
            view.request_redraw();
        }
        let work = self.app.next_tick();
        let deadline = if !view.visible() {
            now + work.max(Duration::from_millis(100))
        } else if work.is_zero() {
            // Softbuffer has no compositor callback. Track the current monitor
            // and preserve phase across late wakeups, including monitor moves.
            let mhz = view
                .window
                .current_monitor()
                .and_then(|m| m.refresh_rate_millihertz())
                .filter(|&hz| hz > 0)
                .unwrap_or(60_000);
            let period = Duration::from_secs_f64(1000. / mhz as f64);
            let due_at = view.next_tick + period;
            if due_at > now {
                due_at.min(now + period)
            } else {
                now + period
            }
        } else {
            now + work
        };
        if due || deadline < view.next_tick {
            view.next_tick = deadline;
        }
        events.set_control_flow(ControlFlow::WaitUntil(view.next_tick));
    }

    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.release_view();
        events.set_control_flow(ControlFlow::Wait);
    }

    fn exiting(&mut self, _events: &ActiveEventLoop) {
        // Drop the native buffer, window and clipboard before the app runtime.
        self.release_view();
    }
}

struct View {
    surface: Surface<OwnedDisplayHandle, Rc<Window>>,
    window: Rc<Window>,
    size: PhysicalSize<u32>,
    dpr: f64,
    occluded: bool,
    next_tick: Instant,
    fullscreen: bool,
    fullscreen_pending: bool,
    windowed: Geometry,
    pip: bool,
    geometry_request: GeometryRequest,
    cursor_icon: CursorIcon,
    cursor: Option<PhysicalPosition<f64>>,
    pointer: Option<Pointer>,
    modifiers: ModifiersState,
    shortcuts: Shortcuts,
    ime_allowed: bool,
    ime_position: Option<(f32, f32)>,
    composing: bool,
    clipboard: Option<Clipboard>,
}

/// Per-window state. The app resolves bindings against its editor, modal,
/// queue and active player in app/shortcuts.rs.
#[derive(Default)]
pub(crate) struct Shortcuts {
    pub(crate) palette: Option<u64>,
    pub(crate) right_held: bool,
    pub(crate) restore_speed: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Key(Key),
    Palette,
    Help,
    Pip,
    RefreshList,
    MoveQueue(i8),
    Seek(i64),
    Jump(u8),
    StepRate(i8),
    Player(&'static str),
}

#[derive(PartialEq)]
enum Pointer {
    Mouse,
    Touch(u64),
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

impl View {
    fn open(events: &ActiveEventLoop, app: &mut App) -> Result<Self> {
        // Preserve the desktop default where it fits. Leave room for window
        // decorations on smaller screens and high-DPI laptop panels.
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
            .with_title("MiaoBili")
            .with_inner_size(initial)
            .with_min_inner_size(WINDOW_MIN);
        let window = Rc::new(
            events
                .create_window(attributes)
                .context("create the MiaoBili window")?,
        );
        let context = softbuffer::Context::new(events.owned_display_handle())
            .map_err(|err| anyhow!("initialize softbuffer: {err}"))?;
        let surface = Surface::new(&context, window.clone())
            .map_err(|err| anyhow!("create desktop surface: {err}"))?;
        let mut view = Self {
            surface,
            size: window.inner_size(),
            dpr: window.scale_factor(),
            windowed: Geometry {
                position: window.outer_position().ok(),
                size: initial,
                maximized: window.is_maximized(),
            },
            window,
            occluded: false,
            next_tick: Instant::now(),
            fullscreen: false,
            fullscreen_pending: false,
            pip: false,
            geometry_request: GeometryRequest::Idle,
            cursor_icon: CursorIcon::Default,
            cursor: None,
            pointer: None,
            modifiers: ModifiersState::empty(),
            shortcuts: Shortcuts::default(),
            ime_allowed: false,
            ime_position: None,
            composing: false,
            clipboard: None,
        };
        if let Some(theme) = view.window.theme() {
            app.set_dark(theme == Theme::Dark);
        }
        view.resize(app, view.size, view.dpr);
        view.sync(app);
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

    fn resize(&mut self, app: &mut App, size: PhysicalSize<u32>, dpr: f64) {
        self.size = size;
        self.dpr = dpr;
        self.ime_position = None;
        if size.width > 0 && size.height > 0 {
            let logical = size.to_logical::<f32>(dpr);
            app.resize(logical.width, logical.height, dpr as f32);
        } else {
            self.cancel_input(app);
        }
    }

    fn draw(&mut self, app: &mut App) -> Result<()> {
        let PhysicalSize { width, height } = self.size;
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        self.surface
            .resize(w, h)
            .map_err(|err| anyhow!("resize desktop buffer to {width}x{height}: {err}"))?;
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|err| anyhow!("acquire desktop buffer: {err}"))?;
        {
            // The app applies its own DPR transform to this physical canvas.
            let info = skia_safe::ImageInfo::new_n32_premul(
                (i32::try_from(width)?, i32::try_from(height)?),
                None,
            );
            let canvas = Canvas::from_raster_direct(
                &info,
                bytemuck::cast_slice_mut::<u32, u8>(&mut buffer),
                None,
                Some(&crate::surface_props()),
            )
            .context("wrap desktop buffer in a Skia raster canvas")?;
            app.draw(&canvas).context("draw the LIM desktop frame")?;
        }
        to_xrgb(&mut buffer);
        self.window.pre_present_notify();
        buffer
            .present()
            .map_err(|err| anyhow!("present desktop frame: {err}"))
    }

    fn remember_windowed(&mut self, position: Option<PhysicalPosition<i32>>) {
        if self.pip
            || self.fullscreen
            || self.fullscreen_pending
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
        self.fullscreen_pending = true;
        self.window
            .set_fullscreen(enabled.then_some(Fullscreen::Borderless(None)));
    }

    fn apply_geometry(&mut self, app: &mut App) {
        // Wayland can reject sizing until the compositor leaves fullscreen
        // or maximized mode. Apply once after that so users can resize freely.
        if self.fullscreen || self.window.fullscreen().is_some() || self.window.is_maximized() {
            return;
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
        // Wayland leaves both absolute placement and stacking to the compositor.
        if let Some(position) = target.position {
            self.window.set_outer_position(position);
        }
        if let Some(size) = self.window.request_inner_size(target.size) {
            // An immediate resize need not generate a Resized event.
            self.resize(app, size, self.window.scale_factor());
            self.request_redraw();
        } else if !self.pip && self.size != target.size.to_physical::<u32>(self.dpr) {
            // On X11 a move or another shortcut can arrive ahead of the
            // restore resize. Don't save the compact size as normal bounds.
            self.geometry_request = GeometryRequest::AwaitRestore;
        }
        if target.maximized {
            self.window.set_maximized(true);
        }
    }

    fn sync_modes(&mut self, app: &mut App) {
        if !self.pip && !self.fullscreen && (app.pip() || app.fullscreen()) {
            self.remember_windowed(self.window.outer_position().ok());
        }
        // Leave fullscreen before shrinking, and restore normal geometry
        // before asking the WM to expand a PiP window to fullscreen.
        if self.fullscreen && !app.fullscreen() {
            self.set_fullscreen(false);
        }
        if self.pip != app.pip() {
            self.pip = app.pip();
            self.pointer = None;
            self.cursor = None;
            app.pointer_cancel();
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
        if self.geometry_request == GeometryRequest::Apply {
            self.apply_geometry(app);
        }
        if !self.fullscreen && app.fullscreen() {
            self.set_fullscreen(true);
        }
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

    fn sync(&mut self, app: &mut App) {
        self.shortcuts.sync(app);
        self.sync_modes(app);
        let icon = match self.pip_drag() {
            Some(PipDrag::Move) => CursorIcon::Move,
            Some(PipDrag::Resize(direction)) => direction.into(),
            None if self.cursor.is_some() && app.pointer_active() => CursorIcon::Pointer,
            None => CursorIcon::Default,
        };
        if self.cursor_icon != icon {
            self.cursor_icon = icon;
            self.window.set_cursor(icon);
        }
        let allow = app.wants_text() && self.window.has_focus();
        if allow != self.ime_allowed {
            self.ime_allowed = allow;
            self.ime_position = None;
            self.window.set_ime_allowed(allow);
            if !allow {
                self.clear_preedit(app);
            }
        }
        if allow {
            let position = self.shortcuts.ime_position(app);
            if self.ime_position != Some(position) {
                self.window.set_ime_cursor_area(
                    LogicalPosition::new(position.0, position.1),
                    LogicalSize::new(1, 22),
                );
                self.ime_position = Some(position);
            }
        }
    }

    fn clear_preedit(&mut self, app: &mut App) {
        if self.composing {
            self.composing = false;
            app.preedit("");
        }
    }

    fn cancel_input(&mut self, app: &mut App) {
        self.shortcuts.release_right(app);
        self.modifiers = ModifiersState::empty();
        self.cursor = None;
        self.pointer = None;
        app.pointer_cancel();
        self.clear_preedit(app);
    }

    fn handle(&mut self, app: &mut App, event: WindowEvent) -> Result<()> {
        match event {
            WindowEvent::RedrawRequested => {
                if self.visible() {
                    self.draw(app)?;
                    self.sync(app);
                }
                return Ok(());
            }
            WindowEvent::Resized(size) => {
                // Accept compositor-initiated changes, but ignore stale
                // configurations while our own fullscreen request is pending.
                let fullscreen = self.window.fullscreen().is_some();
                if fullscreen == self.fullscreen {
                    self.fullscreen_pending = false;
                } else if !self.fullscreen_pending {
                    self.fullscreen = fullscreen;
                    app.set_fullscreen(fullscreen);
                }
                self.resize(app, size, self.window.scale_factor());
                if self.geometry_request == GeometryRequest::AwaitRestore {
                    self.geometry_request = GeometryRequest::Idle;
                }
                self.remember_windowed(None);
            }
            WindowEvent::Moved(position) => {
                self.remember_windowed(Some(position));
                return Ok(());
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.resize(app, self.window.inner_size(), scale_factor);
                self.remember_windowed(None);
            }
            WindowEvent::ThemeChanged(theme) => app.set_dark(theme == Theme::Dark),
            WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                if hidden {
                    self.cancel_input(app);
                }
            }
            WindowEvent::Focused(false) => self.cancel_input(app),
            WindowEvent::Focused(true) => self.ime_position = None,
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                return Ok(());
            }
            WindowEvent::Ime(Ime::Disabled) => self.clear_preedit(app),
            WindowEvent::Ime(Ime::Enabled) => self.ime_position = None,
            WindowEvent::Ime(Ime::Preedit(text, _)) if self.ime_allowed => {
                self.composing = !text.is_empty();
                app.preedit(&text);
            }
            WindowEvent::Ime(Ime::Commit(text)) if self.ime_allowed => {
                self.clear_preedit(app);
                if !text.is_empty() {
                    app.text(&text);
                }
            }
            // A release may be synthetic after focus loss or arrive while
            // the IME owns key presses. Always unwind a held Right arrow.
            WindowEvent::KeyboardInput { ref event, .. }
                if !event.state.is_pressed() && event.logical_key == NamedKey::ArrowRight =>
            {
                if !self.shortcuts.release_right(app) {
                    return Ok(());
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() && !self.composing => {
                if !self.keyboard(app, event) {
                    return Ok(());
                }
            }
            WindowEvent::CursorMoved { position, .. }
                if !matches!(self.pointer, Some(Pointer::Touch(_))) =>
            {
                self.cursor = Some(position);
                let p = position.to_logical(self.dpr);
                app.pointer_move(p.x, p.y);
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                if !matches!(self.pointer, Some(Pointer::Touch(_))) {
                    self.pointer = None;
                    app.pointer_cancel();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let Some(position) = self.cursor else {
                    return Ok(());
                };
                let p = position.to_logical(self.dpr);
                match state {
                    ElementState::Pressed if self.pointer.is_none() => {
                        if let Some(drag) = self.pip_drag() {
                            let result = match drag {
                                PipDrag::Move => self.window.drag_window(),
                                PipDrag::Resize(direction) => {
                                    self.window.drag_resize_window(direction)
                                }
                            };
                            if let Err(error) = result {
                                eprintln!("MiaoBili PiP window drag: {error}");
                            }
                            // The WM owns the press and may consume its release.
                            return Ok(());
                        }
                        self.pointer = Some(Pointer::Mouse);
                        app.pointer_down(p.x, p.y);
                    }
                    ElementState::Released if self.pointer == Some(Pointer::Mouse) => {
                        self.pointer = None;
                        app.pointer_up(p.x, p.y);
                    }
                    _ => return Ok(()),
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Back,
                ..
            } => {
                app.key(Key::Back);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = scroll_delta(delta, self.dpr);
                if dy == 0.0 {
                    return Ok(());
                }
                app.wheel(dy);
            }
            WindowEvent::Touch(touch) => {
                let p = touch.location.to_logical(self.dpr);
                let id = Some(Pointer::Touch(touch.id));
                match touch.phase {
                    TouchPhase::Started if self.pointer.is_none() => {
                        self.cursor = None;
                        self.pointer = id;
                        app.pointer_down(p.x, p.y);
                    }
                    _ if self.pointer != id => return Ok(()),
                    TouchPhase::Moved => app.pointer_move(p.x, p.y),
                    TouchPhase::Ended => {
                        self.pointer = None;
                        app.pointer_up(p.x, p.y);
                    }
                    TouchPhase::Cancelled => {
                        self.pointer = None;
                        app.pointer_cancel();
                    }
                    TouchPhase::Started => return Ok(()),
                }
            }
            _ => return Ok(()),
        }
        self.sync(app);
        self.request_redraw();
        Ok(())
    }

    fn keyboard(&mut self, app: &mut App, event: KeyEvent) -> bool {
        use WinitKey::{Character, Named};
        let key = event.logical_key.as_ref();
        let ctrl = self.modifiers.control_key() || self.modifiers.super_key();
        let shift = self.modifiers.shift_key();
        let editing = app.wants_text();
        if editing && !self.modifiers.alt_key() && !event.repeat {
            let copy = key == NamedKey::Copy
                || (ctrl && matches!(key, Character("c" | "C") | Named(NamedKey::Insert)));
            let paste = key == NamedKey::Paste
                || (ctrl && matches!(key, Character("v" | "V")))
                || (!ctrl && shift && key == NamedKey::Insert);
            if copy || paste {
                if let Err(error) = self.transfer_text(app, paste) {
                    // A clipboard service can disappear or reject non-text data.
                    eprintln!("MiaoBili clipboard: {error}");
                    return false;
                }
                return paste;
            }
        }

        if let Some(binding) = shortcut_binding(key, self.modifiers, editing) {
            return self.shortcuts.press(app, binding, event.repeat);
        }
        if editing
            && !ctrl
            && !self.modifiers.alt_key()
            && let Some(text) = event.text.as_deref()
            && !text.is_empty()
            && !text.chars().any(char::is_control)
        {
            app.text(text);
            return true;
        }
        false
    }

    fn transfer_text(&mut self, app: &mut App, paste: bool) -> Result<(), arboard::Error> {
        // Keep ownership of the X11 selection until the application closes.
        let clipboard = match &mut self.clipboard {
            Some(clipboard) => clipboard,
            None => self.clipboard.insert(Clipboard::new()?),
        };
        if paste {
            app.text(&clipboard.get_text()?);
        } else if let Some(text) = app.input_text() {
            clipboard.set_text(text)?;
        }
        Ok(())
    }
}

fn shortcut_binding(key: WinitKey<&str>, mods: ModifiersState, editing: bool) -> Option<Shortcut> {
    use NamedKey as N;
    use Shortcut::*;
    use WinitKey::{Character, Named};
    let command = mods.control_key() || mods.super_key();
    if mods.alt_key() {
        if command || mods.shift_key() {
            return None;
        }
        return match key {
            Named(N::ArrowLeft) => Some(Key(crate::app::Key::Back)),
            Named(N::ArrowUp) if !editing => Some(MoveQueue(-1)),
            Named(N::ArrowDown) if !editing => Some(MoveQueue(1)),
            _ => None,
        };
    }
    if command {
        match key {
            Character("k" | "K") if !mods.shift_key() => return Some(Palette),
            Character("m" | "M") if mods.shift_key() && !editing => return Some(Pip),
            _ => {}
        }
    } else if !editing && let Character(text) = key {
        let shortcut = match text {
            "k" | "K" => Player("player.toggle"),
            "j" | "J" => Seek(-10_000),
            "l" | "L" => Seek(10_000),
            digit
                if !mods.shift_key()
                    && digit.len() == 1
                    && digit.as_bytes()[0].is_ascii_digit() =>
            {
                Jump(digit.as_bytes()[0] - b'0')
            }
            "[" | "<" => StepRate(-1),
            "]" | ">" => StepRate(1),
            "m" | "M" => Player("player.volume"),
            "d" | "D" => Player("player.danmaku"),
            "c" | "C" => Player("player.subtitles"),
            "s" | "S" => Player("player.screenshot"),
            "a" | "A" => Player("queue.loopA"),
            "b" | "B" => Player("queue.loopB"),
            "x" | "X" => Player("queue.loopClear"),
            "n" | "N" => Player("player.next"),
            "p" | "P" => Player("player.prev"),
            "r" | "R" if !mods.shift_key() => RefreshList,
            "?" => Help,
            _ => return key_binding(key, mods, editing).map(Key),
        };
        return Some(shortcut);
    }
    key_binding(key, mods, editing).map(Key)
}

fn key_binding(key: WinitKey<&str>, mods: ModifiersState, editing: bool) -> Option<Key> {
    use NamedKey as N;
    use WinitKey::{Character, Named};
    if mods.control_key() || mods.super_key() {
        return match key {
            Character("a" | "A") if editing => Some(Key::SelectAll),
            Character("f" | "F") => Some(Key::Search),
            Character("k" | "K") if editing => Some(Key::Search),
            Character("r" | "R") => Some(Key::Refresh),
            _ => None,
        };
    }
    Some(match key {
        Named(N::BrowserBack | N::GoBack) => Key::Back,
        Named(N::Escape) => Key::Escape,
        Named(N::Enter) => Key::Enter,
        Named(N::Space | N::MediaPlayPause) | Character(" ") if !editing => Key::Space,
        Named(N::Tab) if mods.shift_key() => Key::ShiftTab,
        Named(N::Tab) => Key::Tab,
        Named(N::Backspace) if !editing => Key::Back,
        Named(N::Backspace) => Key::Backspace,
        Named(N::Delete) => Key::Delete,
        Named(N::ArrowLeft) => Key::Left,
        Named(N::ArrowRight) => Key::Right,
        Named(N::ArrowUp) => Key::Up,
        Named(N::ArrowDown) => Key::Down,
        Named(N::Home) => Key::Home,
        Named(N::End) => Key::End,
        Named(N::PageUp) => Key::PageUp,
        Named(N::PageDown) => Key::PageDown,
        Named(N::BrowserSearch) => Key::Search,
        Character("/") if !editing => Key::Search,
        Named(N::F5 | N::BrowserRefresh) => Key::Refresh,
        Named(N::F11) => Key::Fullscreen,
        Character("f" | "F") if !editing => Key::Fullscreen,
        _ => return None,
    })
}

fn scroll_delta(delta: MouseScrollDelta, dpr: f64) -> f32 {
    // winit reports content movement. App accepts a positive scroll offset
    // for moving the viewport down the page.
    match delta {
        MouseScrollDelta::LineDelta(_, lines) => -lines * 48.0,
        MouseScrollDelta::PixelDelta(p) => -p.to_logical::<f32>(dpr).y,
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
            let canvas = Canvas::from_raster_direct_n32((2, 1), &mut pixels, None).unwrap();
            canvas.clear(skia_safe::Color::from_argb(255, 0x12, 0x34, 0x56));
        }
        to_xrgb(&mut pixels);
        assert_eq!(pixels, [0x0012_3456; 2]);
    }

    #[test]
    fn wheel_and_touchpad_use_logical_scroll_offsets() {
        assert_eq!(
            scroll_delta(MouseScrollDelta::LineDelta(0.0, -1.0), 2.0),
            48.0
        );
        let delta = MouseScrollDelta::PixelDelta(PhysicalPosition::new(30.0, 7.5));
        assert_eq!(scroll_delta(delta, 1.5), -5.0);
    }

    #[test]
    fn plain_typing_never_triggers_player_or_search_shortcuts() {
        for text in ["f", "K", "/", "中"] {
            assert!(
                key_binding(WinitKey::Character(text), ModifiersState::empty(), true).is_none()
            );
        }
        assert!(matches!(
            key_binding(WinitKey::Character("k"), ModifiersState::CONTROL, true),
            Some(Key::Search)
        ));
        assert!(matches!(
            key_binding(WinitKey::Named(NamedKey::Tab), ModifiersState::SHIFT, false),
            Some(Key::ShiftTab)
        ));
    }

    #[test]
    fn desktop_player_bindings_respect_logical_keys_and_modifier_isolation() {
        use Shortcut as S;
        use WinitKey::{Character, Named};
        let plain = ModifiersState::empty();
        let shift = ModifiersState::SHIFT;
        for (text, action) in [
            (" ", S::Key(Key::Space)),
            ("k", S::Player("player.toggle")),
            ("J", S::Seek(-10_000)),
            ("l", S::Seek(10_000)),
            ("[", S::StepRate(-1)),
            ("]", S::StepRate(1)),
            ("<", S::StepRate(-1)),
            (">", S::StepRate(1)),
            ("M", S::Player("player.volume")),
            ("F", S::Key(Key::Fullscreen)),
            ("D", S::Player("player.danmaku")),
            ("c", S::Player("player.subtitles")),
            ("S", S::Player("player.screenshot")),
            ("a", S::Player("queue.loopA")),
            ("B", S::Player("queue.loopB")),
            ("x", S::Player("queue.loopClear")),
            ("n", S::Player("player.next")),
            ("P", S::Player("player.prev")),
            ("r", S::RefreshList),
            ("?", S::Help),
            ("/", S::Key(Key::Search)),
        ] {
            assert_eq!(
                shortcut_binding(Character(text), plain, false),
                Some(action)
            );
            assert_eq!(shortcut_binding(Character(text), plain, true), None);
            assert_eq!(
                shortcut_binding(Character(text), ModifiersState::ALT, false),
                None
            );
        }
        for digit in 0..10 {
            let text = digit.to_string();
            assert_eq!(
                shortcut_binding(Character(&text), plain, false),
                Some(S::Jump(digit))
            );
            assert_eq!(shortcut_binding(Character(&text), shift, false), None);
            assert_eq!(shortcut_binding(Character(&text), plain, true), None);
        }
        assert_eq!(
            shortcut_binding(Character("?"), shift, false),
            Some(S::Help)
        );
        assert_eq!(shortcut_binding(Character("R"), shift, false), None);
        assert_eq!(shortcut_binding(Named(NamedKey::Space), plain, true), None);
        for (named, key) in [
            (NamedKey::ArrowLeft, Key::Left),
            (NamedKey::ArrowRight, Key::Right),
            (NamedKey::ArrowUp, Key::Up),
            (NamedKey::ArrowDown, Key::Down),
            (NamedKey::Escape, Key::Escape),
            (NamedKey::F11, Key::Fullscreen),
            (NamedKey::BrowserSearch, Key::Search),
            (NamedKey::F5, Key::Refresh),
        ] {
            assert_eq!(
                shortcut_binding(Named(named), plain, false),
                Some(S::Key(key))
            );
        }
    }

    #[test]
    fn command_palette_search_pip_and_queue_have_distinct_chords() {
        use WinitKey::{Character, Named};
        let alt = ModifiersState::ALT;
        for cmd in [ModifiersState::CONTROL, ModifiersState::SUPER] {
            assert_eq!(
                shortcut_binding(Character("k"), cmd, false),
                Some(Shortcut::Palette)
            );
            assert_eq!(
                shortcut_binding(Character("f"), cmd, false),
                Some(Shortcut::Key(Key::Search))
            );
            assert_eq!(
                shortcut_binding(Character("a"), cmd, true),
                Some(Shortcut::Key(Key::SelectAll))
            );
            assert_eq!(shortcut_binding(Character("S"), cmd, false), None);
            let chord = cmd | ModifiersState::SHIFT;
            assert_eq!(
                shortcut_binding(Character("M"), chord, false),
                Some(Shortcut::Pip)
            );
            assert_eq!(shortcut_binding(Character("M"), chord, true), None);
            assert_eq!(shortcut_binding(Character("M"), chord | alt, false), None);
            assert_eq!(shortcut_binding(Character("K"), chord, false), None);
        }
        for (key, offset) in [(NamedKey::ArrowUp, -1), (NamedKey::ArrowDown, 1)] {
            assert_eq!(
                shortcut_binding(Named(key), alt, false),
                Some(Shortcut::MoveQueue(offset))
            );
            assert_eq!(shortcut_binding(Named(key), alt, true), None);
        }
        assert_eq!(
            shortcut_binding(Named(NamedKey::ArrowLeft), alt, false),
            Some(Shortcut::Key(Key::Back))
        );
    }
}
