//! Raw physical pointer samples and stateful logical pointer normalization.
//!
//! Preserves Flutter's `PointerEventConverter` invariants with slim native types:
//! - Separate `(device, contact)` tracking and monotonic per-interaction `pointer` IDs
//! - Multi-button mouse chord normalization (`Down` on first button, `Move` on intermediate
//!   button changes, `Up` only when the last button releases)
//! - Synthesized `Add` before first event and `Cancel` on `Remove` while pressed
//! - Exact single-pass DPR division of physical position, delta, radius, pan/zoom, and
//!   [`ScrollUnit::PhysicalPixel`] scroll deltas (never fabricating pixel distances for
//!   [`ScrollUnit::Line`] or [`ScrollUnit::Page`]).

use std::collections::HashMap;

use smallvec::SmallVec;

use crate::types::{InputError, InputViewToken};

/// Standard pointer button bitmask constants.
pub mod pointer_buttons {
    /// Primary mouse button (left) or primary touch contact.
    pub const PRIMARY: u64 = 1 << 0;
    /// Secondary mouse button (right).
    pub const SECONDARY: u64 = 1 << 1;
    /// Middle mouse button (wheel click).
    pub const MIDDLE: u64 = 1 << 2;
    /// Mouse Back button.
    pub const BACK: u64 = 1 << 3;
    /// Mouse Forward button.
    pub const FORWARD: u64 = 1 << 4;
}

/// Physical kind of pointing device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerKind {
    /// Direct touch screen contact.
    Touch,
    /// Indirect mouse pointer.
    Mouse,
    /// Stylus pen tip.
    Stylus,
    /// Stylus eraser tip.
    InvertedStylus,
    /// Trackpad gesture surface.
    Trackpad,
    /// Unclassified or unknown pointer device.
    #[default]
    Unknown,
}

impl PointerKind {
    /// Returns `true` if this device kind can report hover movement without contact.
    #[inline]
    pub const fn supports_hover(self) -> bool {
        matches!(
            self,
            Self::Mouse | Self::Stylus | Self::InvertedStylus | Self::Trackpad
        )
    }
}

/// Phase transition for a pointer sample or normalized event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerPhase {
    /// Device/contact became known to the view.
    Add,
    /// Device/contact left the view.
    Remove,
    /// Pointer moved without an active contact/button pressed (or carried a discrete signal).
    Hover,
    /// First button pressed or contact touched down, starting a pointer interaction.
    Down,
    /// Pointer moved or changed buttons while active.
    Move,
    /// Last button released or contact lifted, ending a pointer interaction.
    Up,
    /// Active interaction was interrupted or cancelled by the platform.
    Cancel,
    /// Trackpad pan/zoom/rotate gesture sequence started.
    PanZoomStart,
    /// Trackpad pan/zoom/rotate gesture sequence updated.
    PanZoomUpdate,
    /// Trackpad pan/zoom/rotate gesture sequence ended.
    PanZoomEnd,
}

/// Unit attached to a scroll delta.
///
/// `lim-input` never hardcodes pixel conversions for [`ScrollUnit::Line`] or [`ScrollUnit::Page`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScrollUnit {
    /// Delta is already in logical pixels (device-independent points).
    LogicalPixel,
    /// Delta is in physical framebuffer pixels and is divided by `dpr` once into `LogicalPixel`.
    PhysicalPixel,
    /// Discrete wheel ticks / text lines.
    Line,
    /// Page-sized scroll increments.
    Page,
}

/// Discrete pointer signal (scroll, momentum cancel, or scale).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PointerSignal {
    /// No discrete signal.
    #[default]
    None,
    /// Scroll wheel or trackpad scroll delta with explicit unit semantics.
    Scroll {
        /// Horizontal and vertical scroll deltas in `unit`.
        delta: [f64; 2],
        /// Unit of `delta`.
        unit: ScrollUnit,
    },
    /// Platform momentum scroll inertia was cancelled.
    ScrollInertiaCancel,
    /// Discrete scale factor (1.0 means no change).
    Scale {
        /// Relative scale factor.
        factor: f64,
    },
}

/// Contact pressure reading and device range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressure {
    /// Measured pressure value within `[min, max]`.
    pub value: f32,
    /// Minimum reportable pressure.
    pub min: f32,
    /// Maximum reportable pressure.
    pub max: f32,
}

impl Pressure {
    /// Creates a new [`Pressure`] reading.
    #[inline]
    pub const fn new(value: f32, min: f32, max: f32) -> Self {
        Self { value, min, max }
    }

    /// Returns a normalized `[0.0, 1.0]` pressure value when `max > min`.
    #[inline]
    pub fn normalized(&self) -> f32 {
        let span = self.max - self.min;
        if !span.is_finite() || span <= 0.0 || !self.value.is_finite() {
            return 0.0;
        }
        ((self.value - self.min) / span).clamp(0.0, 1.0)
    }
}

/// Cumulative and incremental trackpad pan/zoom/rotate payload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanZoom {
    /// Cumulative translation from gesture start (physical in `PointerData`, logical in `PointerEvent`).
    pub pan: [f64; 2],
    /// Incremental translation since the previous sample.
    pub pan_delta: [f64; 2],
    /// Cumulative scale factor (1.0 at start).
    pub scale: f64,
    /// Cumulative rotation in radians (0.0 at start).
    pub rotation: f64,
}

impl Default for PanZoom {
    fn default() -> Self {
        Self {
            pan: [0.0, 0.0],
            pan_delta: [0.0, 0.0],
            scale: 1.0,
            rotation: 0.0,
        }
    }
}

/// Raw platform pointer sample in physical coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerData {
    /// Monotonic event timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Platform input device instance.
    pub device: u64,
    /// Native contact or pointer channel identifier.
    pub contact: u64,
    /// Kind of pointing device.
    pub kind: PointerKind,
    /// Raw phase reported by the platform.
    pub phase: PointerPhase,
    /// Position in physical view pixels.
    pub physical_position: [f64; 2],
    /// Displacement in physical view pixels (`[0.0, 0.0]` to derive from previous position).
    pub physical_delta: [f64; 2],
    /// Bitmask of currently pressed buttons.
    pub buttons: u64,
    /// Optional pressure reading.
    pub pressure: Option<Pressure>,
    /// Optional stylus tilt `[tilt_x, tilt_y]` in radians.
    pub tilt: Option<[f32; 2]>,
    /// Optional stylus orientation in radians.
    pub orientation: Option<f32>,
    /// Optional contact ellipse radii `[major, minor]` in physical pixels.
    pub radius: Option<[f32; 2]>,
    /// Optional discrete signal.
    pub signal: PointerSignal,
    /// Optional pan/zoom payload in physical coordinates.
    pub pan_zoom: Option<PanZoom>,
    /// `true` if synthesized by the platform adapter.
    pub synthesized: bool,
}

impl PointerData {
    /// Creates a minimal [`PointerData`] sample with optional fields cleared.
    #[inline]
    pub const fn new(
        timestamp_ns: u64,
        device: u64,
        contact: u64,
        kind: PointerKind,
        phase: PointerPhase,
        physical_position: [f64; 2],
        buttons: u64,
    ) -> Self {
        Self {
            timestamp_ns,
            device,
            contact,
            kind,
            phase,
            physical_position,
            physical_delta: [0.0, 0.0],
            buttons,
            pressure: None,
            tilt: None,
            orientation: None,
            radius: None,
            signal: PointerSignal::None,
            pan_zoom: None,
            synthesized: false,
        }
    }
}

/// Normalized pointer event in logical coordinates with a monotonic per-interaction `pointer` ID.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    /// Target view token.
    pub view: InputViewToken,
    /// Monotonic event timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Platform input device identity.
    pub device: u64,
    /// Native contact or pointer channel identity.
    pub contact: u64,
    /// Monotonic interaction sequence ID (`0` outside an active down or pan-zoom sequence).
    pub pointer: u64,
    /// Kind of pointing device.
    pub kind: PointerKind,
    /// Normalized event phase.
    pub phase: PointerPhase,
    /// Logical coordinates (`physical_position / dpr`).
    pub position: [f64; 2],
    /// Logical displacement since the previous event for this contact.
    pub delta: [f64; 2],
    /// Bitmask of currently pressed buttons.
    pub buttons: u64,
    /// Optional pressure reading.
    pub pressure: Option<Pressure>,
    /// Optional stylus tilt `[tilt_x, tilt_y]` in radians.
    pub tilt: Option<[f32; 2]>,
    /// Optional stylus orientation in radians.
    pub orientation: Option<f32>,
    /// Optional contact ellipse radii in logical pixels (`radius / dpr`).
    pub radius: Option<[f32; 2]>,
    /// Optional discrete signal (`PhysicalPixel` scroll deltas are divided by `dpr` once).
    pub signal: PointerSignal,
    /// Optional pan/zoom payload in logical coordinates.
    pub pan_zoom: Option<PanZoom>,
    /// `true` if synthesized to preserve pointer invariants.
    pub synthesized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ContactKey {
    view: InputViewToken,
    device: u64,
    contact: u64,
}

#[derive(Clone, Copy, Debug)]
struct ContactState {
    kind: PointerKind,
    down: bool,
    pan_zoom_active: bool,
    pointer_id: u64,
    buttons: u64,
    last_position: [f64; 2],
}

struct SampleCtx<'a> {
    view: InputViewToken,
    dpr: f64,
    s: &'a PointerData,
    pos: [f64; 2],
    radius: Option<[f32; 2]>,
    signal: PointerSignal,
    pan_zoom: Option<PanZoom>,
}

impl<'a> SampleCtx<'a> {
    fn new(view: InputViewToken, dpr: f64, s: &'a PointerData) -> Self {
        let pos = [s.physical_position[0] / dpr, s.physical_position[1] / dpr];
        let radius = s
            .radius
            .map(|[rx, ry]| [(f64::from(rx) / dpr) as f32, (f64::from(ry) / dpr) as f32]);
        let signal = match s.signal {
            PointerSignal::Scroll {
                delta,
                unit: ScrollUnit::PhysicalPixel,
            } => PointerSignal::Scroll {
                delta: [delta[0] / dpr, delta[1] / dpr],
                unit: ScrollUnit::LogicalPixel,
            },
            other => other,
        };
        let pan_zoom = s.pan_zoom.map(|pz| PanZoom {
            pan: [pz.pan[0] / dpr, pz.pan[1] / dpr],
            pan_delta: [pz.pan_delta[0] / dpr, pz.pan_delta[1] / dpr],
            scale: pz.scale,
            rotation: pz.rotation,
        });
        Self {
            view,
            dpr,
            s,
            pos,
            radius,
            signal,
            pan_zoom,
        }
    }

    fn delta_from(&self, last: [f64; 2]) -> [f64; 2] {
        if self.s.physical_delta[0] != 0.0 || self.s.physical_delta[1] != 0.0 {
            [
                self.s.physical_delta[0] / self.dpr,
                self.s.physical_delta[1] / self.dpr,
            ]
        } else {
            [self.pos[0] - last[0], self.pos[1] - last[1]]
        }
    }

    fn event(
        &self,
        pointer: u64,
        phase: PointerPhase,
        delta: [f64; 2],
        buttons: u64,
    ) -> PointerEvent {
        PointerEvent {
            view: self.view,
            timestamp_ns: self.s.timestamp_ns,
            device: self.s.device,
            contact: self.s.contact,
            pointer,
            kind: self.s.kind,
            phase,
            position: self.pos,
            delta,
            buttons,
            pressure: self.s.pressure,
            tilt: self.s.tilt,
            orientation: self.s.orientation,
            radius: self.radius,
            signal: self.signal,
            pan_zoom: self.pan_zoom,
            synthesized: self.s.synthesized,
        }
    }

    fn clean(&self, pointer: u64, phase: PointerPhase, buttons: u64, synthesized: bool) -> PointerEvent {
        let mut ev = self.event(pointer, phase, [0.0, 0.0], buttons);
        ev.signal = PointerSignal::None;
        ev.pan_zoom = None;
        ev.synthesized = synthesized;
        ev
    }
}

/// Stateful pointer normalizer translating physical [`PointerData`] into logical [`PointerEvent`]s.
#[derive(Debug)]
pub struct PointerNormalizer {
    contacts: HashMap<ContactKey, ContactState>,
    next_pointer_id: u64,
}

impl Default for PointerNormalizer {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerNormalizer {
    /// Creates a new normalizer with an empty contact table.
    #[inline]
    pub fn new() -> Self {
        Self {
            contacts: HashMap::new(),
            next_pointer_id: 1,
        }
    }

    /// Returns the number of currently tracked contacts.
    #[inline]
    pub fn active_contact_count(&self) -> usize {
        self.contacts.len()
    }

    /// Clears all tracked contacts without emitting synthetic events.
    pub fn reset(&mut self) {
        self.contacts.clear();
    }

    /// Cancels and removes all contacts associated with `view` in deterministic `(device, contact)` order.
    pub fn cancel_all(&mut self, view: InputViewToken, timestamp_ns: u64) -> Vec<PointerEvent> {
        let mut keys: Vec<ContactKey> = self
            .contacts
            .keys()
            .copied()
            .filter(|k| k.view == view)
            .collect();
        keys.sort_by_key(|k| (k.device, k.contact));

        let mut events = Vec::new();
        for key in keys {
            if let Some(st) = self.contacts.remove(&key) {
                if st.down {
                    events.push(synth_event(
                        key,
                        timestamp_ns,
                        st.pointer_id,
                        st.kind,
                        PointerPhase::Cancel,
                        st.last_position,
                    ));
                }
                if st.pan_zoom_active {
                    events.push(synth_event(
                        key,
                        timestamp_ns,
                        st.pointer_id,
                        st.kind,
                        PointerPhase::PanZoomEnd,
                        st.last_position,
                    ));
                }
                events.push(synth_event(
                    key,
                    timestamp_ns,
                    0,
                    st.kind,
                    PointerPhase::Remove,
                    st.last_position,
                ));
            }
        }
        events
    }

    /// Normalizes a slice of raw [`PointerData`] samples atomically.
    pub fn push_slice(
        &mut self,
        view: InputViewToken,
        dpr: f64,
        samples: &[PointerData],
    ) -> Result<SmallVec<[PointerEvent; 4]>, InputError> {
        validate_dpr(dpr)?;
        for sample in samples {
            validate_sample(sample)?;
        }
        let mut out = SmallVec::with_capacity(samples.len());
        for &sample in samples {
            self.push_validated(view, dpr, sample, &mut out);
        }
        Ok(out)
    }

    /// Normalizes a single raw [`PointerData`] sample into `out`.
    pub fn push(
        &mut self,
        view: InputViewToken,
        dpr: f64,
        sample: PointerData,
        out: &mut impl Extend<PointerEvent>,
    ) -> Result<(), InputError> {
        validate_dpr(dpr)?;
        validate_sample(&sample)?;
        self.push_validated(view, dpr, sample, out);
        Ok(())
    }

    fn push_validated(
        &mut self,
        view: InputViewToken,
        dpr: f64,
        s: PointerData,
        out: &mut impl Extend<PointerEvent>,
    ) {
        let key = ContactKey {
            view,
            device: s.device,
            contact: s.contact,
        };
        let ctx = SampleCtx::new(view, dpr, &s);
        let has_signal = !matches!(ctx.signal, PointerSignal::None);

        match s.phase {
            PointerPhase::Add => {
                if let std::collections::hash_map::Entry::Vacant(e) = self.contacts.entry(key) {
                    e.insert(ContactState {
                        kind: s.kind,
                        down: false,
                        pan_zoom_active: false,
                        pointer_id: 0,
                        buttons: 0,
                        last_position: ctx.pos,
                    });
                    emit(out, ctx.clean(0, PointerPhase::Add, 0, s.synthesized));
                }
            }
            PointerPhase::Hover => {
                self.ensure_added(key, &ctx, out);
                let stale = self.contacts.get_mut(&key).and_then(|st| {
                    if !has_signal && st.down && s.buttons == 0 {
                        let pid = st.pointer_id;
                        st.down = false;
                        st.pointer_id = 0;
                        st.buttons = 0;
                        Some((pid, st.last_position))
                    } else {
                        None
                    }
                });
                if let Some((pid, last_pos)) = stale {
                    emit(
                        out,
                        synth_event(key, s.timestamp_ns, pid, s.kind, PointerPhase::Up, last_pos),
                    );
                }
                let st = self.contacts.get_mut(&key).expect("contact ensured");
                let delta = ctx.delta_from(st.last_position);
                if !has_signal {
                    st.last_position = ctx.pos;
                }
                let pointer = if has_signal && st.down { st.pointer_id } else { 0 };
                let ev_delta = if has_signal { [0.0, 0.0] } else { delta };
                emit(out, ctx.event(pointer, PointerPhase::Hover, ev_delta, s.buttons));
            }
            PointerPhase::Down => {
                self.ensure_added(key, &ctx, out);
                if self.contacts.get(&key).is_some_and(|st| st.down) {
                    let st = self.contacts.get_mut(&key).expect("contact exists");
                    let delta = ctx.delta_from(st.last_position);
                    st.last_position = ctx.pos;
                    st.buttons = s.buttons;
                    let pid = st.pointer_id;
                    emit(out, ctx.event(pid, PointerPhase::Move, delta, s.buttons));
                } else {
                    let pid = self.alloc_pointer_id();
                    let st = self.contacts.get_mut(&key).expect("contact ensured");
                    st.down = true;
                    st.pointer_id = pid;
                    st.buttons = s.buttons;
                    st.last_position = ctx.pos;
                    emit(out, ctx.event(pid, PointerPhase::Down, [0.0, 0.0], s.buttons));
                }
            }
            PointerPhase::Move => {
                self.ensure_added(key, &ctx, out);
                let is_down = self.contacts.get(&key).is_some_and(|st| st.down);
                if !is_down && s.buttons == 0 {
                    let st = self.contacts.get_mut(&key).expect("contact ensured");
                    let delta = ctx.delta_from(st.last_position);
                    st.last_position = ctx.pos;
                    emit(out, ctx.event(0, PointerPhase::Hover, delta, 0));
                } else {
                    if !is_down {
                        let pid = self.alloc_pointer_id();
                        let st = self.contacts.get_mut(&key).expect("contact ensured");
                        st.down = true;
                        st.pointer_id = pid;
                        st.buttons = s.buttons;
                        st.last_position = ctx.pos;
                        emit(out, ctx.clean(pid, PointerPhase::Down, s.buttons, true));
                    }
                    let st = self.contacts.get_mut(&key).expect("contact exists");
                    let delta = ctx.delta_from(st.last_position);
                    st.last_position = ctx.pos;
                    st.buttons = s.buttons;
                    let pid = st.pointer_id;
                    emit(out, ctx.event(pid, PointerPhase::Move, delta, s.buttons));
                }
            }
            PointerPhase::Up => {
                if let Some(st) = self.contacts.get_mut(&key)
                    && st.down
                {
                    let delta = ctx.delta_from(st.last_position);
                    st.last_position = ctx.pos;
                    let pid = st.pointer_id;
                    if s.buttons != 0 {
                        st.buttons = s.buttons;
                        emit(out, ctx.event(pid, PointerPhase::Move, delta, s.buttons));
                    } else {
                        st.down = false;
                        st.pointer_id = 0;
                        st.buttons = 0;
                        emit(out, ctx.event(pid, PointerPhase::Up, delta, 0));
                    }
                }
            }
            PointerPhase::Cancel => {
                if let Some(st) = self.contacts.get_mut(&key)
                    && (st.down || st.pan_zoom_active)
                {
                    let pid = st.pointer_id;
                    let was_pan_zoom = !st.down && st.pan_zoom_active;
                    st.down = false;
                    st.pan_zoom_active = false;
                    st.pointer_id = 0;
                    st.buttons = 0;
                    st.last_position = ctx.pos;
                    let mut ev = ctx.clean(pid, PointerPhase::Cancel, 0, s.synthesized);
                    if was_pan_zoom {
                        ev.radius = None;
                        ev.pan_zoom = ctx.pan_zoom;
                    }
                    emit(out, ev);
                }
            }
            PointerPhase::Remove => {
                if let Some(st) = self.contacts.remove(&key) {
                    if st.down {
                        emit(
                            out,
                            synth_event(
                                key,
                                s.timestamp_ns,
                                st.pointer_id,
                                s.kind,
                                PointerPhase::Cancel,
                                ctx.pos,
                            ),
                        );
                    }
                    if st.pan_zoom_active {
                        emit(
                            out,
                            synth_event(
                                key,
                                s.timestamp_ns,
                                st.pointer_id,
                                s.kind,
                                PointerPhase::PanZoomEnd,
                                ctx.pos,
                            ),
                        );
                    }
                    let mut rem =
                        synth_event(key, s.timestamp_ns, 0, s.kind, PointerPhase::Remove, ctx.pos);
                    rem.synthesized = s.synthesized;
                    emit(out, rem);
                }
            }
            PointerPhase::PanZoomStart => {
                self.ensure_added(key, &ctx, out);
                let pid = self.alloc_pointer_id();
                let st = self.contacts.get_mut(&key).expect("contact ensured");
                st.pan_zoom_active = true;
                st.pointer_id = pid;
                st.last_position = ctx.pos;
                emit(
                    out,
                    ctx.event(pid, PointerPhase::PanZoomStart, [0.0, 0.0], s.buttons),
                );
            }
            PointerPhase::PanZoomUpdate => {
                self.ensure_added(key, &ctx, out);
                if !self.contacts.get(&key).is_some_and(|st| st.pan_zoom_active) {
                    let pid = self.alloc_pointer_id();
                    let st = self.contacts.get_mut(&key).expect("contact ensured");
                    st.pan_zoom_active = true;
                    st.pointer_id = pid;
                    st.last_position = ctx.pos;
                    let mut start = synth_event(
                        key,
                        s.timestamp_ns,
                        pid,
                        s.kind,
                        PointerPhase::PanZoomStart,
                        ctx.pos,
                    );
                    start.buttons = s.buttons;
                    start.pan_zoom = Some(PanZoom::default());
                    emit(out, start);
                }
                let st = self.contacts.get_mut(&key).expect("contact exists");
                let pid = st.pointer_id;
                st.last_position = ctx.pos;
                emit(
                    out,
                    ctx.event(pid, PointerPhase::PanZoomUpdate, [0.0, 0.0], s.buttons),
                );
            }
            PointerPhase::PanZoomEnd => {
                if let Some(st) = self.contacts.get_mut(&key)
                    && st.pan_zoom_active
                {
                    let pid = st.pointer_id;
                    st.pan_zoom_active = false;
                    st.pointer_id = 0;
                    st.last_position = ctx.pos;
                    emit(
                        out,
                        ctx.event(pid, PointerPhase::PanZoomEnd, [0.0, 0.0], s.buttons),
                    );
                }
            }
        }
    }

    fn alloc_pointer_id(&mut self) -> u64 {
        let id = self.next_pointer_id;
        self.next_pointer_id = self.next_pointer_id.wrapping_add(1).max(1);
        id
    }

    fn ensure_added(
        &mut self,
        key: ContactKey,
        ctx: &SampleCtx<'_>,
        out: &mut impl Extend<PointerEvent>,
    ) {
        if self.contacts.contains_key(&key) {
            return;
        }
        self.contacts.insert(
            key,
            ContactState {
                kind: ctx.s.kind,
                down: false,
                pan_zoom_active: false,
                pointer_id: 0,
                buttons: 0,
                last_position: ctx.pos,
            },
        );
        emit(out, ctx.clean(0, PointerPhase::Add, 0, true));
    }
}

#[inline]
fn emit(out: &mut impl Extend<PointerEvent>, ev: PointerEvent) {
    out.extend(core::iter::once(ev));
}

fn synth_event(
    key: ContactKey,
    timestamp_ns: u64,
    pointer: u64,
    kind: PointerKind,
    phase: PointerPhase,
    position: [f64; 2],
) -> PointerEvent {
    PointerEvent {
        view: key.view,
        timestamp_ns,
        device: key.device,
        contact: key.contact,
        pointer,
        kind,
        phase,
        position,
        delta: [0.0, 0.0],
        buttons: 0,
        pressure: None,
        tilt: None,
        orientation: None,
        radius: None,
        signal: PointerSignal::None,
        pan_zoom: None,
        synthesized: true,
    }
}

fn validate_dpr(dpr: f64) -> Result<(), InputError> {
    if !dpr.is_finite() || dpr <= 0.0 {
        return Err(InputError::InvalidMetrics);
    }
    Ok(())
}

fn validate_sample(s: &PointerData) -> Result<(), InputError> {
    if !s.physical_position[0].is_finite()
        || !s.physical_position[1].is_finite()
        || !s.physical_delta[0].is_finite()
        || !s.physical_delta[1].is_finite()
    {
        return Err(InputError::InvalidMetrics);
    }
    if let Some(p) = s.pressure
        && (!p.value.is_finite() || !p.min.is_finite() || !p.max.is_finite())
    {
        return Err(InputError::InvalidMetrics);
    }
    if let Some([tx, ty]) = s.tilt
        && (!tx.is_finite() || !ty.is_finite())
    {
        return Err(InputError::InvalidMetrics);
    }
    if let Some(o) = s.orientation
        && !o.is_finite()
    {
        return Err(InputError::InvalidMetrics);
    }
    if let Some([rx, ry]) = s.radius
        && (!rx.is_finite() || !ry.is_finite() || rx < 0.0 || ry < 0.0)
    {
        return Err(InputError::InvalidMetrics);
    }
    match s.signal {
        PointerSignal::Scroll { delta, .. } => {
            if !delta[0].is_finite() || !delta[1].is_finite() {
                return Err(InputError::InvalidMetrics);
            }
        }
        PointerSignal::Scale { factor } => {
            if !factor.is_finite() || factor <= 0.0 {
                return Err(InputError::InvalidMetrics);
            }
        }
        PointerSignal::None | PointerSignal::ScrollInertiaCancel => {}
    }
    if let Some(pz) = s.pan_zoom
        && (!pz.pan[0].is_finite()
            || !pz.pan[1].is_finite()
            || !pz.pan_delta[0].is_finite()
            || !pz.pan_delta[1].is_finite()
            || !pz.scale.is_finite()
            || pz.scale <= 0.0
            || !pz.rotation.is_finite())
    {
        return Err(InputError::InvalidMetrics);
    }
    Ok(())
}
