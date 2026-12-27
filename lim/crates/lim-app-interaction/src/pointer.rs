//! Unified pointer routing, three-channel interaction dispatch (Native Slot Output, Passive
//! Pointer Observation, Semantic Interaction), multi-touch single-owner scroll claiming, nested
//! wheel scroll chaining, custom drag targets, widget long-press, hover tracking, and
//! cancel-as-terminal discipline.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_gestures::{
    DragEvent, LongPressEvent, PointerEventKind, PointerId, PointerSample, TapAndDragEvent,
};
use lim_host::{EventResult, HostCursor, HostIo};
use lim_input::{
    Modifiers, PointerData, PointerEvent, PointerKind, PointerPhase, PointerSignal, ScrollUnit,
    pointer_buttons,
};
use lim_input_router::{
    HitTestResult, PointerDeviceKind, PointerEvent as RouterPointerEvent, TopologyEvent,
};
use lim_scroll_store::ScrollStore;
use lim_ui_core::{NodeId, skia_safe as sk};

use crate::sink::{
    A11yTreeAccess, DragPhase, EngineAccess, InteractionError, InteractionIntent, InteractionSink,
    NodeInteractionCapabilities, PointerDetail, PointerObservationMask, PressEndReason,
    SelectionGestureEvent, SelectionGestureKind,
};
use crate::{ActivePointer, AppInteraction};

/// Dedicated router pointer ID for programmatic [`AppInteraction::on_pointer_click`] calls so
/// synthetic clicks never collide with live physical pointer sequence IDs (like `1`).
const SYNTHETIC_CLICK_ROUTER_PID: u32 = u32::MAX;

#[inline]
const fn to_router_device_kind(kind: PointerKind) -> PointerDeviceKind {
    match kind {
        PointerKind::Touch => PointerDeviceKind::Touch,
        PointerKind::Stylus | PointerKind::InvertedStylus => PointerDeviceKind::Stylus,
        _ => PointerDeviceKind::Mouse,
    }
}

#[inline]
const fn is_touch_like_kind(kind: PointerKind) -> bool {
    matches!(
        kind,
        PointerKind::Touch | PointerKind::Stylus | PointerKind::InvertedStylus
    )
}

#[inline]
fn router_events_cancelled_pointer(events: &[TopologyEvent], router_pid: u32) -> bool {
    events.iter().any(|ev| {
        matches!(
            ev,
            TopologyEvent::PointerCancel { pointer_id, .. } if *pointer_id == router_pid
        )
    })
}

#[inline]
fn compute_sample_dt_secs(prev_ts_ns: Option<u64>, current_ts_ns: u64) -> f32 {
    match prev_ts_ns {
        Some(prev) if current_ts_ns > prev => {
            (((current_ts_ns - prev) as f64) / 1_000_000_000.0).clamp(1.0 / 240.0, 0.1) as f32
        }
        _ => 1.0 / 60.0,
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn make_pointer_detail(
    pointer_id: u64,
    kind: PointerKind,
    phase: PointerPhase,
    viewport_pos: [f32; 2],
    down_pos: Option<[f32; 2]>,
    local_pos: Option<[f32; 2]>,
    timestamp_ns: u64,
    shift: bool,
    secondary: bool,
) -> PointerDetail {
    PointerDetail {
        pointer_id,
        kind,
        phase,
        viewport_pos,
        down_pos,
        local_pos,
        timestamp_ns,
        shift,
        secondary,
    }
}

impl AppInteraction {
    /// Normalizes a raw physical [`PointerData`] sample through [`lim_input::PointerNormalizer`]
    /// and dispatches every emitted [`PointerEvent`] through [`Self::on_pointer_event`].
    pub fn push_pointer_data<E, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        datum: PointerData,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let mut events = Vec::with_capacity(2);
        self.pointer_normalizer
            .push(self.view_token, f64::from(self.dpr), datum, &mut events)
            .map_err(|e| InteractionError::Plugin(format!("PointerNormalizer::push: {e}")))?;
        let mut combined = EventResult::IGNORED;
        for ev in &events {
            let res = self.on_pointer_event(engine, host_io, scrolls, sink, ev)?;
            combined.handled |= res.handled;
            combined.needs_redraw |= res.needs_redraw;
        }
        Ok(combined)
    }

    /// Performs scoped hit-testing at logical viewport coordinates `(x, y)` and emits
    /// [`InteractionIntent::Click`] with real pointer coordinates.
    pub fn on_pointer_click<E, S>(
        &mut self,
        engine: &E,
        sink: &mut S,
        x: f32,
        y: f32,
    ) -> Result<bool, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        self.hide_focus_ring(engine);
        let pos = [x, y];
        let pt = sk::Point::new(x, y);
        let mut visual_path: Vec<NodeId> = Vec::new();
        let mut down_hit: Option<HitTestResult> = None;
        let mut cancelled = false;

        engine
            .with_engine(|eng| {
                let snap = eng.spatial_snapshot(self.viewport)?;
                let down = self.input_router.route_pointer(
                    RouterPointerEvent::mouse_down(SYNTHETIC_CLICK_ROUTER_PID, pt, 0),
                    &snap,
                );
                if let Ok(r) = &down {
                    down_hit = r.initial_hit.clone();
                }
                let up = self.input_router.route_pointer(
                    RouterPointerEvent::mouse_up(SYNTHETIC_CLICK_ROUTER_PID, pt, 0),
                    &snap,
                );
                if let Ok(r) = &up {
                    if router_events_cancelled_pointer(
                        &r.lifecycle_events,
                        SYNTHETIC_CLICK_ROUTER_PID,
                    ) {
                        cancelled = true;
                    } else {
                        visual_path.extend(r.hit_path.iter().rev().copied());
                    }
                } else if let Ok(r) = &down {
                    visual_path.extend(r.hit_path.iter().rev().copied());
                }
                if !cancelled
                    && visual_path.is_empty()
                    && let Some(hit) = snap.hit_test_top(pt)
                    && let Ok(path) = snap.visual_path(hit.node)
                {
                    visual_path.extend(path.iter().rev().copied());
                }
                Ok(())
            })
            .map_err(InteractionError::Sink)?;

        if cancelled || visual_path.is_empty() {
            return Ok(false);
        }

        let (click_target, should_dispatch) = self.resolve_click_target(&visual_path);
        if !should_dispatch {
            return Ok(false);
        }
        let local_target = click_target.or_else(|| visual_path.first().copied());
        let local_pos = local_target
            .and_then(|nid| self.map_in_down_hit_or_live(engine, down_hit.as_ref(), nid, pos));
        let detail = make_pointer_detail(
            u64::from(SYNTHETIC_CLICK_ROUTER_PID),
            PointerKind::Mouse,
            PointerPhase::Up,
            pos,
            Some(pos),
            local_pos,
            self.gesture_clock_ns,
            self.is_shift_pressed(),
            false,
        );
        sink.dispatch(InteractionIntent::Click {
            visual_path: &visual_path,
            target: click_target,
            pointer: Some(detail),
        })
        .map_err(InteractionError::Sink)
    }

    /// Applies a scroll wheel / trackpad `delta` at logical viewport `pos` **100% in Rust**
    /// against `scrolls`, chaining unconsumed `remainder` up enclosing scrollable ancestors along
    /// the visual path, and dismissing any active text menu or read-only selection when scrolling
    /// occurs.
    pub fn on_wheel<E, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        delta: [f32; 2],
        pos: [f32; 2],
    ) -> Result<bool, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let [dx, dy] = delta;
        let pt = sk::Point::new(pos[0], pos[1]);
        let mut scroll_ids: Vec<u32> = Vec::new();
        let mut scroll_err: Option<String> = None;

        engine
            .with_engine(|eng| {
                {
                    let snap = eng.spatial_snapshot(self.viewport)?;
                    let routed = self
                        .input_router
                        .route_pointer(
                            RouterPointerEvent::Wheel {
                                pointer_id: 1,
                                pos: pt,
                                delta: sk::Vector::new(dx, dy),
                            },
                            &snap,
                        )
                        .ok();

                    let scrolls_ref = scrolls.borrow();
                    if let Some(r) = routed {
                        for &node in r.hit_path.iter().rev() {
                            if let Some(id) = scrolls_ref.find_by_node(node)
                                && !scroll_ids.contains(&id)
                            {
                                scroll_ids.push(id);
                            }
                        }
                    }
                    if scroll_ids.is_empty()
                        && let Some(hit) = snap.hit_test_top(pt)
                        && let Ok(path) = snap.visual_path(hit.node)
                    {
                        for &node in path.iter().rev() {
                            if let Some(id) = scrolls_ref.find_by_node(node)
                                && !scroll_ids.contains(&id)
                            {
                                scroll_ids.push(id);
                            }
                        }
                    }
                }

                let mut remaining = [dx, dy];
                for &scroll_id in &scroll_ids {
                    match scrolls.borrow_mut().apply_wheel(scroll_id, eng, remaining) {
                        Ok(res) => {
                            remaining = res.remainder;
                            if remaining[0].abs() <= 1e-4 && remaining[1].abs() <= 1e-4 {
                                break;
                            }
                        }
                        Err(e) => {
                            scroll_err = Some(format!("lim-scroll apply_wheel: {e}"));
                            break;
                        }
                    }
                }
                Ok(())
            })
            .map_err(InteractionError::Sink)?;

        if let Some(msg) = scroll_err {
            return Err(InteractionError::Plugin(msg));
        }

        let found_scroll = !scroll_ids.is_empty();
        if found_scroll && (dx.abs() > 0.0 || dy.abs() > 0.0) {
            let had_menu = host_io.borrow().active_text_menu_token() != 0;
            if had_menu {
                self.hide_active_text_menu(host_io, sink);
            }
            if had_menu || self.registry.borrow().has_read_only_selection() {
                self.registry.borrow_mut().set_has_read_only_selection(false);
                sink.dispatch(InteractionIntent::ClearReadOnlySelections)
                    .map_err(InteractionError::Sink)?;
            }
        }

        Ok(found_scroll)
    }

    /// Updates hover routing, pointer uniform slots, and optional passive `HOVER` observers at
    /// logical coordinates `(x, y)`.
    pub fn on_pointer_hover<E, S>(
        &mut self,
        engine: &E,
        sink: &mut S,
        x: f32,
        y: f32,
        dt_secs: f32,
    ) -> Result<(), InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let _ = self.handle_pointer_hover(
            engine,
            sink,
            1,
            1,
            PointerKind::Mouse,
            PointerDeviceKind::Mouse,
            [x, y],
            self.gesture_clock_ns,
            self.is_shift_pressed(),
            Some(dt_secs),
        )?;
        Ok(())
    }

    /// Flushes all active pointers and held hardware keys (e.g. on focus loss or pause).
    pub fn cancel_all_inputs<E, A, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        sink: &mut S,
        timestamp_ns: u64,
    ) where
        E: EngineAccess<Error = S::Error>,
        A: A11yTreeAccess,
        S: InteractionSink,
    {
        let cancelled_pointers = self
            .pointer_normalizer
            .cancel_all(self.view_token, timestamp_ns);
        for ev in &cancelled_pointers {
            let _ = self.on_pointer_event(engine, host_io, scrolls, sink, ev);
        }
        let remaining: Vec<(u64, PointerKind, [f32; 2])> = self
            .active_pointers
            .iter()
            .map(|(&pid, ap)| (pid, ap.kind, ap.last_pos))
            .collect();
        for (pid, kind, pos) in remaining {
            let synth = PointerEvent {
                view: self.view_token,
                timestamp_ns,
                device: 0,
                contact: pid,
                pointer: pid,
                kind,
                phase: PointerPhase::Cancel,
                position: [f64::from(pos[0]), f64::from(pos[1])],
                delta: [0.0, 0.0],
                buttons: 0,
                pressure: None,
                tilt: None,
                orientation: None,
                radius: None,
                signal: PointerSignal::None,
                pan_zoom: None,
                synthesized: true,
            };
            let _ = self.on_pointer_event(engine, host_io, scrolls, sink, &synth);
        }
        let released_keys = self.keyboard.release_all(timestamp_ns);
        for kev in &released_keys {
            let _ = self.on_key_event(engine, host_io, scrolls, a11y, sink, kev);
        }
        self.last_key_modifiers = Modifiers::empty();
    }

    /// Unified `lim-input` normalized pointer event handler.
    pub fn on_pointer_event<E, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        event: &PointerEvent,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let logical_x = event.position[0] as f32;
        let logical_y = event.position[1] as f32;
        let pt = sk::Point::new(logical_x, logical_y);

        match event.signal {
            PointerSignal::Scroll { delta, unit } => {
                let scale = match unit {
                    ScrollUnit::LogicalPixel => 1.0f32,
                    ScrollUnit::PhysicalPixel => 1.0 / self.dpr.max(1e-3),
                    ScrollUnit::Line => self.config.wheel_line_px,
                    ScrollUnit::Page => self.logical_size[1] * self.config.wheel_page_ratio,
                };
                let dx = (delta[0] as f32) * scale;
                let dy = (delta[1] as f32) * scale;
                let handled = self.on_wheel(
                    engine,
                    host_io,
                    scrolls,
                    sink,
                    [dx, dy],
                    [logical_x, logical_y],
                )?;
                return Ok(if handled {
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                });
            }
            PointerSignal::ScrollInertiaCancel => {
                let mut target_scroll_id: Option<u32> = None;
                let _ = engine.with_engine(|eng| {
                    let snap = eng.spatial_snapshot(self.viewport)?;
                    if let Some(hit) = snap.hit_test_top(pt)
                        && let Ok(path) = snap.visual_path(hit.node)
                    {
                        let scrolls_ref = scrolls.borrow();
                        for &node in path.iter().rev() {
                            if let Some(id) = scrolls_ref.find_by_node(node) {
                                target_scroll_id = Some(id);
                                break;
                            }
                        }
                    }
                    Ok(())
                });
                if let Some(sid) = target_scroll_id {
                    let mut cancelled = false;
                    let _ = engine.with_engine(|eng| {
                        cancelled = scrolls.borrow_mut().cancel(sid, eng).is_ok();
                        Ok(())
                    });
                    if cancelled {
                        return Ok(EventResult::HANDLED_REDRAW);
                    }
                }
                return Ok(EventResult::IGNORED);
            }
            PointerSignal::Scale { .. } => return Ok(EventResult::IGNORED),
            PointerSignal::None => {}
        }

        let pointer_id = event.pointer;
        let router_pid = if pointer_id != 0 {
            pointer_id as u32
        } else {
            (event.contact as u32).max(1)
        };
        let kind = to_router_device_kind(event.kind);
        let is_touch_like = is_touch_like_kind(event.kind);
        let gesture_ptr = PointerId(router_pid);
        self.gesture_clock_ns = self.gesture_clock_ns.max(event.timestamp_ns);
        let timestamp_ns = self.gesture_clock_ns;
        let shift_pressed = self.is_shift_pressed();

        match event.phase {
            PointerPhase::Down => self.handle_pointer_down(
                engine,
                scrolls,
                sink,
                event,
                pointer_id,
                router_pid,
                kind,
                is_touch_like,
                gesture_ptr,
                [logical_x, logical_y],
                timestamp_ns,
                shift_pressed,
            ),
            PointerPhase::Move => self.handle_pointer_move(
                engine,
                host_io,
                scrolls,
                sink,
                event,
                pointer_id,
                router_pid,
                kind,
                is_touch_like,
                gesture_ptr,
                [logical_x, logical_y],
                timestamp_ns,
                shift_pressed,
            ),
            PointerPhase::Up => self.handle_pointer_up(
                engine,
                host_io,
                scrolls,
                sink,
                event.kind,
                pointer_id,
                router_pid,
                kind,
                is_touch_like,
                gesture_ptr,
                [logical_x, logical_y],
                timestamp_ns,
                shift_pressed,
            ),
            PointerPhase::Cancel => self.handle_pointer_cancel(
                engine,
                scrolls,
                sink,
                event.kind,
                pointer_id,
                router_pid,
                is_touch_like,
                gesture_ptr,
                [logical_x, logical_y],
                timestamp_ns,
                shift_pressed,
            ),
            PointerPhase::Hover => self.handle_pointer_hover(
                engine,
                sink,
                pointer_id,
                router_pid,
                event.kind,
                kind,
                [logical_x, logical_y],
                timestamp_ns,
                shift_pressed,
                None,
            ),
            PointerPhase::Add => {
                if self.primary_contact_id.is_none() {
                    self.last_pointer_logical = [logical_x, logical_y];
                    self.last_pointer_ts_ns = Some(timestamp_ns);
                    self.last_pointer_vel_gain = 0.25;
                    self.sync_pointer_slots(engine, false);
                }
                Ok(EventResult::IGNORED)
            }
            PointerPhase::Remove => {
                let mut needs_redraw = false;
                if event.kind.supports_hover() {
                    let _ = engine.with_engine(|eng| {
                        let snap = eng.spatial_snapshot(self.viewport)?;
                        let _ = self.input_router.route_pointer(
                            RouterPointerEvent::LeaveViewport {
                                pointer_id: router_pid,
                            },
                            &snap,
                        );
                        Ok(())
                    });
                    if self
                        .active_hover_pointer
                        .is_some_and(|(rpid, _, _)| rpid == router_pid)
                    {
                        self.active_hover_pointer = None;
                    }
                    let had_hover = self.hovered_node.take().is_some();
                    if host_io.borrow().cursor() != HostCursor::Default {
                        host_io.borrow_mut().set_cursor(HostCursor::Default);
                    }
                    if had_hover {
                        let detail = make_pointer_detail(
                            pointer_id,
                            event.kind,
                            PointerPhase::Remove,
                            self.last_pointer_logical,
                            None,
                            None,
                            timestamp_ns,
                            shift_pressed,
                            false,
                        );
                        sink.dispatch(InteractionIntent::Hover {
                            visual_path: &[],
                            pointer: Some(detail),
                        })
                        .map_err(InteractionError::Sink)?;
                        needs_redraw = true;
                    }
                }
                if self.primary_contact_id.is_none() {
                    self.last_pointer_vel_gain = 0.25;
                    self.sync_pointer_slots(engine, false);
                }
                let detail = make_pointer_detail(
                    pointer_id,
                    event.kind,
                    PointerPhase::Remove,
                    self.last_pointer_logical,
                    None,
                    None,
                    timestamp_ns,
                    shift_pressed,
                    false,
                );
                if self.emit_passive_pointer(
                    sink,
                    detail,
                    1.0 / 60.0,
                    !self.active_pointers.is_empty(),
                )? {
                    needs_redraw = true;
                }
                Ok(if needs_redraw {
                    EventResult::REDRAW
                } else {
                    EventResult::IGNORED
                })
            }
            PointerPhase::PanZoomStart | PointerPhase::PanZoomUpdate | PointerPhase::PanZoomEnd => {
                Ok(EventResult::IGNORED)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pointer_down<E, S>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        event: &PointerEvent,
        pointer_id: u64,
        router_pid: u32,
        kind: PointerDeviceKind,
        is_touch_like: bool,
        gesture_ptr: PointerId,
        pos: [f32; 2],
        timestamp_ns: u64,
        shift_pressed: bool,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let is_secondary = (event.buttons & pointer_buttons::SECONDARY) != 0;
        let is_secondary_only = event.kind == PointerKind::Mouse
            && is_secondary
            && (event.buttons & pointer_buttons::PRIMARY) == 0;
        if event.kind == PointerKind::Mouse
            && event.buttons != 0
            && (event.buttons & (pointer_buttons::PRIMARY | pointer_buttons::SECONDARY)) == 0
        {
            return Ok(EventResult::IGNORED);
        }

        self.hide_focus_ring(engine);

        // Channel 1: Native Slot Output (earliest active contact owns pointer_slot; Down resets
        // velocity gain cleanly without teleport spikes).
        if self.primary_contact_id.is_none() {
            self.primary_contact_id = Some(pointer_id);
            self.last_pointer_logical = pos;
            self.last_pointer_ts_ns = Some(timestamp_ns);
            self.last_pointer_vel_gain = 0.25;
            self.sync_pointer_slots(engine, true);
        }

        // Channel 2: Passive Pointer Observation (strictly gated by CONTACT bit).
        let passive_down = make_pointer_detail(
            pointer_id,
            event.kind,
            PointerPhase::Down,
            pos,
            Some(pos),
            None,
            timestamp_ns,
            shift_pressed,
            is_secondary,
        );
        self.emit_passive_pointer(sink, passive_down, 0.0, true)?;

        let pt = sk::Point::new(pos[0], pos[1]);
        let mut visual_path: Vec<NodeId> = Vec::new();
        let mut down_hit: Option<HitTestResult> = None;
        let mut scroll_id_found: Option<u32> = None;

        let _ = engine.with_engine(|eng| {
            let snap = eng.spatial_snapshot(self.viewport)?;
            if !is_secondary_only
                && let Ok(routed) = self.input_router.route_pointer(
                    RouterPointerEvent::Down {
                        pointer_id: router_pid,
                        pos: pt,
                        button: 0,
                        kind,
                    },
                    &snap,
                )
            {
                down_hit = routed.initial_hit;
                visual_path.extend(routed.hit_path.iter().rev().copied());
            }
            if visual_path.is_empty()
                && let Some(top) = snap.hit_test_top(pt)
                && let Ok(path) = snap.visual_path(top.node)
            {
                down_hit = HitTestResult::from_node(&snap, top.node).ok();
                visual_path.extend(path.iter().rev().copied());
            }
            if is_touch_like {
                let scrolls_ref = scrolls.borrow();
                for &node in &visual_path {
                    if let Some(id) = scrolls_ref.find_by_node(node) {
                        scroll_id_found = Some(id);
                        break;
                    }
                }
            }
            Ok(())
        });

        let press_seq = self.next_press_seq;
        self.next_press_seq = self.next_press_seq.saturating_add(1);

        // Channel 3a: Registered text-selection targets take priority before drag targets.
        let text_target_info = self.registry.borrow().find_text_selection_target(&visual_path);
        if let Some((target_nid, is_editable)) = text_target_info {
            self.reset_caret_blink();
            if !is_touch_like && is_secondary_only {
                let local_pos =
                    self.map_in_down_hit_or_live(engine, down_hit.as_ref(), target_nid, pos);
                let _ = sink.dispatch(InteractionIntent::SelectionGesture(SelectionGestureEvent {
                    target: target_nid,
                    kind: SelectionGestureKind::SecondaryClick,
                    device: event.kind,
                    viewport_pos: pos,
                    local_pos,
                    delta: [0.0, 0.0],
                    tap_count: 1,
                    shift: shift_pressed,
                }));
                self.active_pointers.insert(
                    pointer_id,
                    ActivePointer::new_text(
                        press_seq,
                        event.kind,
                        pos,
                        timestamp_ns,
                        target_nid,
                        is_editable,
                        true,
                        None,
                        visual_path,
                        down_hit,
                    ),
                );
                return Ok(EventResult::HANDLED_REDRAW);
            }

            // Single active text-gesture owner guard.
            if self
                .active_text_gesture
                .is_some_and(|(owner_ptr, _, _)| owner_ptr != gesture_ptr)
            {
                return Ok(EventResult::IGNORED);
            }

            let sample = PointerSample {
                pointer: gesture_ptr,
                kind: PointerEventKind::Down,
                position: pos,
                timestamp_ns,
            };
            self.active_text_gesture = Some((gesture_ptr, target_nid, event.kind));

            if is_touch_like && !is_editable {
                let bound_scroll = self.claim_scroll_owner(scroll_id_found, pointer_id);
                let mut lp_events = self
                    .text_touch_long_press
                    .handle_pointer(sample, &mut self.gesture_arena)
                    .unwrap_or_default();
                if bound_scroll.is_some() {
                    let _ = self
                        .drag_recognizer
                        .handle_pointer(sample, &mut self.gesture_arena);
                }
                self.gesture_arena.close(gesture_ptr);
                for outcome in self.gesture_arena.take_outcomes() {
                    lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                    if bound_scroll.is_some() {
                        let _ = self.drag_recognizer.on_arena_outcome(outcome);
                    }
                }
                for ev in lp_events {
                    let _ = self.forward_long_press_event(
                        engine,
                        sink,
                        target_nid,
                        event.kind,
                        shift_pressed,
                        pos,
                        ev,
                    );
                }
                self.active_pointers.insert(
                    pointer_id,
                    ActivePointer::new_text(
                        press_seq,
                        event.kind,
                        pos,
                        timestamp_ns,
                        target_nid,
                        false,
                        false,
                        bound_scroll,
                        visual_path,
                        down_hit,
                    ),
                );
                return Ok(EventResult::HANDLED_REDRAW);
            }

            self.feed_editable_or_mouse_text_sample(
                engine,
                sink,
                sample,
                target_nid,
                event.kind,
                is_touch_like,
                shift_pressed,
                pos,
                ArenaStep::Close,
            );
            self.active_pointers.insert(
                pointer_id,
                ActivePointer::new_text(
                    press_seq,
                    event.kind,
                    pos,
                    timestamp_ns,
                    target_nid,
                    is_editable,
                    false,
                    None,
                    visual_path,
                    down_hit,
                ),
            );
            return Ok(EventResult::HANDLED_REDRAW);
        }

        // Channel 3b: Exclusive custom drag target vs non-exclusive Press / PressMove / LongPress.
        let mut drag_target: Option<NodeId> = None;
        let mut last_drag_local_pos: Option<[f32; 2]> = None;
        let mut pressed_interactive = false;
        let mut press_target: Option<NodeId> = None;
        let mut press_move_enabled = false;
        let mut widget_long_press_target: Option<NodeId> = None;

        if !visual_path.is_empty() {
            let (static_drag, has_caps) = {
                let reg = self.registry.borrow();
                (
                    reg.find_drag_target(&visual_path),
                    reg.has_any_node_capabilities(),
                )
            };
            let resolved_drag = if static_drag.is_some() {
                static_drag
            } else if has_caps {
                None
            } else {
                sink.resolve_drag_target(&visual_path)
                    .map_err(InteractionError::Sink)?
            };

            if let Some(target_nid) = resolved_drag {
                if let Some(local) = self.map_viewport_to_local(engine, target_nid, pos) {
                    drag_target = Some(target_nid);
                    last_drag_local_pos = Some(local);
                    let detail = make_pointer_detail(
                        pointer_id,
                        event.kind,
                        PointerPhase::Down,
                        pos,
                        Some(pos),
                        Some(local),
                        timestamp_ns,
                        shift_pressed,
                        is_secondary,
                    );
                    let _ = sink.dispatch(InteractionIntent::Drag {
                        target: target_nid,
                        phase: DragPhase::Down,
                        pointer: detail,
                    });
                }
            } else if is_secondary_only {
                // Keep passive contact bookkeeping clean by returning without creating a broken
                // active press; release primary_contact_id if we weren't inserting active_pointers.
                if self.primary_contact_id == Some(pointer_id) {
                    self.recompute_primary_contact(engine, pos, timestamp_ns, false);
                }
                return Ok(EventResult::IGNORED);
            } else if has_caps {
                let (resolved_press, press_caps, lp_node) = {
                    let reg = self.registry.borrow();
                    let press_hit = reg.find_capable_node(
                        &visual_path,
                        NodeInteractionCapabilities::PRESS
                            .union(NodeInteractionCapabilities::PRESS_MOVE)
                            .union(NodeInteractionCapabilities::CLICK),
                    );
                    let lp_hit = reg
                        .find_capable_node(&visual_path, NodeInteractionCapabilities::LONG_PRESS)
                        .map(|(nid, _)| nid);
                    match press_hit {
                        Some((nid, caps)) => (Some(nid), caps, lp_hit),
                        None => (None, NodeInteractionCapabilities::NONE, lp_hit),
                    }
                };

                if let Some(target_nid) = resolved_press {
                    let wants_press = press_caps.contains(NodeInteractionCapabilities::PRESS);
                    let wants_press_move =
                        press_caps.contains(NodeInteractionCapabilities::PRESS_MOVE);
                    let allowed_in_scroll = scroll_id_found.is_none()
                        || press_caps.contains(NodeInteractionCapabilities::PRESS_IN_SCROLL);
                    if allowed_in_scroll && (wants_press || wants_press_move) {
                        press_target = Some(target_nid);
                        press_move_enabled = wants_press_move;
                        if wants_press {
                            let local_pos = self.map_in_down_hit_or_live(
                                engine,
                                down_hit.as_ref(),
                                target_nid,
                                pos,
                            );
                            let detail = make_pointer_detail(
                                pointer_id,
                                event.kind,
                                PointerPhase::Down,
                                pos,
                                Some(pos),
                                local_pos,
                                timestamp_ns,
                                shift_pressed,
                                is_secondary,
                            );
                            pressed_interactive = sink
                                .dispatch(InteractionIntent::Press {
                                    visual_path: &visual_path,
                                    target: Some(target_nid),
                                    pressed: true,
                                    pointer_id,
                                    pointer: Some(detail),
                                    reason: PressEndReason::Down,
                                })
                                .map_err(InteractionError::Sink)?;
                        }
                    }
                }

                if let Some(lp_nid) = lp_node
                    && self.active_widget_long_press.is_none()
                {
                    widget_long_press_target = Some(lp_nid);
                    self.active_widget_long_press =
                        Some((gesture_ptr, pointer_id, lp_nid, event.kind));
                }
            } else if scroll_id_found.is_none() {
                let local_pos = visual_path.first().copied().and_then(|nid| {
                    self.map_in_down_hit_or_live(engine, down_hit.as_ref(), nid, pos)
                });
                let detail = make_pointer_detail(
                    pointer_id,
                    event.kind,
                    PointerPhase::Down,
                    pos,
                    Some(pos),
                    local_pos,
                    timestamp_ns,
                    shift_pressed,
                    is_secondary,
                );
                pressed_interactive = sink
                    .dispatch(InteractionIntent::Press {
                        visual_path: &visual_path,
                        target: None,
                        pressed: true,
                        pointer_id,
                        pointer: Some(detail),
                        reason: PressEndReason::Down,
                    })
                    .map_err(InteractionError::Sink)?;
            }
        } else if is_secondary_only {
            if self.primary_contact_id == Some(pointer_id) {
                self.recompute_primary_contact(engine, pos, timestamp_ns, false);
            }
            return Ok(EventResult::IGNORED);
        }

        let needs_arena = is_touch_like || widget_long_press_target.is_some();
        if needs_arena {
            let sample = PointerSample {
                pointer: gesture_ptr,
                kind: PointerEventKind::Down,
                position: pos,
                timestamp_ns,
            };
            if is_touch_like {
                let _ = self
                    .drag_recognizer
                    .handle_pointer(sample, &mut self.gesture_arena);
            }
            if widget_long_press_target.is_some() {
                let _ = self
                    .widget_long_press
                    .handle_pointer(sample, &mut self.gesture_arena);
            }
            self.gesture_arena.close(gesture_ptr);
            for outcome in self.gesture_arena.take_outcomes() {
                if is_touch_like {
                    let _ = self.drag_recognizer.on_arena_outcome(outcome);
                }
                if widget_long_press_target.is_some() {
                    let _ = self.widget_long_press.on_arena_outcome(outcome);
                }
            }
        }

        let bound_scroll = if is_touch_like && drag_target.is_none() {
            self.claim_scroll_owner(scroll_id_found, pointer_id)
        } else {
            None
        };

        self.active_pointers.insert(
            pointer_id,
            ActivePointer {
                press_seq,
                kind: event.kind,
                down_pos: pos,
                last_pos: pos,
                last_ts: timestamp_ns,
                max_travel: 0.0,
                drag_won: drag_target.is_some() || is_secondary_only,
                scroll_begun: false,
                scroll_id: bound_scroll,
                drag_target,
                last_drag_local_pos,
                text_target: None,
                text_editable: false,
                long_press_won: false,
                widget_long_press_target,
                secondary: is_secondary_only,
                pressed_interactive,
                press_target,
                press_move_enabled,
                cancelled_by_router: false,
                down_visual_path: visual_path,
                down_hit,
            },
        );
        Ok(EventResult::HANDLED_REDRAW)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pointer_move<E, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        event: &PointerEvent,
        pointer_id: u64,
        router_pid: u32,
        kind: PointerDeviceKind,
        is_touch_like: bool,
        gesture_ptr: PointerId,
        pos: [f32; 2],
        timestamp_ns: u64,
        shift_pressed: bool,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        if event.kind == PointerKind::Mouse
            && event.buttons != 0
            && (event.buttons & pointer_buttons::PRIMARY) == 0
            && !self.active_pointers.contains_key(&pointer_id)
        {
            return Ok(EventResult::IGNORED);
        }

        // Unpressed Move acts as Hover.
        if !self.active_pointers.contains_key(&pointer_id) {
            return self.handle_pointer_hover(
                engine,
                sink,
                pointer_id,
                router_pid,
                event.kind,
                kind,
                pos,
                timestamp_ns,
                shift_pressed,
                None,
            );
        }

        let prev_ap = self
            .active_pointers
            .get(&pointer_id)
            .cloned()
            .expect("checked contains_key above");
        let sample_dt = compute_sample_dt_secs(Some(prev_ap.last_ts), timestamp_ns);
        let dist = (pos[0] - prev_ap.down_pos[0]).hypot(pos[1] - prev_ap.down_pos[1]);
        let next_max_travel = prev_ap.max_travel.max(dist);

        // Always keep ActivePointer.last_pos / last_ts / max_travel current on EVERY Move path.
        if let Some(cur) = self.active_pointers.get_mut(&pointer_id) {
            cur.last_pos = pos;
            cur.last_ts = timestamp_ns;
            cur.max_travel = next_max_travel;
        }

        // Channel 1: Native Slot Output (primary contact updates viewport & local pointer slots
        // with real sample dt).
        if self.primary_contact_id == Some(pointer_id) {
            self.update_primary_pointer_motion(engine, pos, timestamp_ns, sample_dt, true);
        }

        // Channel 2: Passive Pointer Observation (decoupled from gesture cancel / arbitration;
        // gated strictly by MOVE bit).
        let is_secondary =
            prev_ap.secondary || (event.buttons & pointer_buttons::SECONDARY) != 0;
        let passive_move = make_pointer_detail(
            pointer_id,
            prev_ap.kind,
            PointerPhase::Move,
            pos,
            Some(prev_ap.down_pos),
            None,
            timestamp_ns,
            shift_pressed,
            is_secondary,
        );
        self.emit_passive_pointer(sink, passive_move, sample_dt, true)?;

        if prev_ap.cancelled_by_router {
            return Ok(EventResult::IGNORED);
        }

        // Channel 3a: Fast route for pointers owned by a registered text-selection target.
        if let Some(target_nid) = prev_ap.text_target {
            if !prev_ap.secondary {
                let sample = PointerSample {
                    pointer: gesture_ptr,
                    kind: PointerEventKind::Move,
                    position: pos,
                    timestamp_ns,
                };
                let ptr_touch_like = is_touch_like_kind(prev_ap.kind);
                if ptr_touch_like && !prev_ap.text_editable {
                    if prev_ap.long_press_won {
                        let mut lp_events = self
                            .text_touch_long_press
                            .handle_pointer(sample, &mut self.gesture_arena)
                            .unwrap_or_default();
                        for outcome in self.gesture_arena.take_outcomes() {
                            lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                        }
                        for ev in lp_events {
                            let _ = self.forward_long_press_event(
                                engine,
                                sink,
                                target_nid,
                                prev_ap.kind,
                                shift_pressed,
                                pos,
                                ev,
                            );
                        }
                    } else if prev_ap.scroll_begun || prev_ap.drag_won {
                        if prev_ap.scroll_id.is_some() {
                            let _ = self
                                .drag_recognizer
                                .handle_pointer(sample, &mut self.gesture_arena);
                            for outcome in self.gesture_arena.take_outcomes() {
                                let _ = self.drag_recognizer.on_arena_outcome(outcome);
                            }
                        }
                        if let Some(sid) = prev_ap.scroll_id
                            && self.scroll_owners.get(&sid) == Some(&pointer_id)
                        {
                            let dx = prev_ap.last_pos[0] - pos[0];
                            let dy = prev_ap.last_pos[1] - pos[1];
                            let _ = engine.with_engine(|eng| {
                                let _ = scrolls.borrow_mut().drag_by(sid, eng, [dx, dy], sample_dt);
                                Ok(())
                            });
                        }
                    } else {
                        let mut lp_events = self
                            .text_touch_long_press
                            .handle_pointer(sample, &mut self.gesture_arena)
                            .unwrap_or_default();
                        let mut drag_events = if prev_ap.scroll_id.is_some() {
                            self.drag_recognizer
                                .handle_pointer(sample, &mut self.gesture_arena)
                                .unwrap_or_default()
                        } else {
                            Default::default()
                        };
                        for outcome in self.gesture_arena.take_outcomes() {
                            lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                            if prev_ap.scroll_id.is_some() {
                                drag_events.extend(self.drag_recognizer.on_arena_outcome(outcome));
                            }
                        }
                        let dragging = drag_events.iter().any(|e| {
                            matches!(e, DragEvent::Start { .. } | DragEvent::Update { .. })
                        });
                        if let Some(sid) = prev_ap.scroll_id
                            && self.scroll_owners.get(&sid) == Some(&pointer_id)
                            && !self.text_touch_long_press.is_active()
                            && (dragging || next_max_travel > self.config.touch_scroll_slop)
                        {
                            if self
                                .active_text_gesture
                                .is_some_and(|(p, _, _)| p == gesture_ptr)
                            {
                                self.active_text_gesture = None;
                            }
                            self.text_touch_long_press.reset();
                            self.dismiss_menu_and_readonly_on_scroll(host_io, sink)?;
                            let dx = prev_ap.last_pos[0] - pos[0];
                            let dy = prev_ap.last_pos[1] - pos[1];
                            let mut started_ok = false;
                            let _ = engine.with_engine(|eng| {
                                let mut s = scrolls.borrow_mut();
                                if s.begin_drag(sid).is_ok()
                                    && s.drag_by(sid, eng, [dx, dy], sample_dt).is_ok()
                                {
                                    started_ok = true;
                                }
                                Ok(())
                            });
                            if started_ok
                                && let Some(cur) = self.active_pointers.get_mut(&pointer_id)
                            {
                                cur.drag_won = true;
                                cur.scroll_begun = true;
                            }
                        } else {
                            for ev in lp_events {
                                let _ = self.forward_long_press_event(
                                    engine,
                                    sink,
                                    target_nid,
                                    prev_ap.kind,
                                    shift_pressed,
                                    pos,
                                    ev,
                                );
                            }
                        }
                    }
                } else {
                    self.feed_editable_or_mouse_text_sample(
                        engine,
                        sink,
                        sample,
                        target_nid,
                        prev_ap.kind,
                        ptr_touch_like,
                        shift_pressed,
                        pos,
                        ArenaStep::Drain,
                    );
                }
            }
            return Ok(EventResult::HANDLED_REDRAW);
        }

        // Channel 3b: Feed gesture arena recognizers for scroll drag & widget long-press.
        let owns_widget_lp = self
            .active_widget_long_press
            .is_some_and(|(gptr, _, _, _)| gptr == gesture_ptr);
        let mut dragging = false;
        if is_touch_like || owns_widget_lp {
            let sample = PointerSample {
                pointer: gesture_ptr,
                kind: PointerEventKind::Move,
                position: pos,
                timestamp_ns,
            };
            if is_touch_like {
                let mut drag_events = self
                    .drag_recognizer
                    .handle_pointer(sample, &mut self.gesture_arena)
                    .unwrap_or_default();
                if owns_widget_lp {
                    let _ = self
                        .widget_long_press
                        .handle_pointer(sample, &mut self.gesture_arena);
                }
                for outcome in self.gesture_arena.take_outcomes() {
                    drag_events.extend(self.drag_recognizer.on_arena_outcome(outcome));
                    if owns_widget_lp {
                        let _ = self.widget_long_press.on_arena_outcome(outcome);
                    }
                }
                dragging = drag_events
                    .iter()
                    .any(|e| matches!(e, DragEvent::Start { .. } | DragEvent::Update { .. }));
            } else if owns_widget_lp {
                let _ = self
                    .widget_long_press
                    .handle_pointer(sample, &mut self.gesture_arena);
                for outcome in self.gesture_arena.take_outcomes() {
                    let _ = self.widget_long_press.on_arena_outcome(outcome);
                }
            }
            if owns_widget_lp && !self.widget_long_press.is_pending() {
                self.active_widget_long_press = None;
            }
        }

        let slop = if is_touch_like {
            self.config.touch_scroll_slop
        } else {
            self.config.mouse_click_slop
        };

        let mut clear_press_reason: Option<PressEndReason> = None;
        if let Some(cur) = self.active_pointers.get_mut(&pointer_id) {
            if is_touch_like && (dragging || cur.max_travel > slop) {
                if !cur.drag_won {
                    if cur.pressed_interactive {
                        clear_press_reason = Some(if cur.scroll_id.is_some() {
                            PressEndReason::Scroll
                        } else {
                            PressEndReason::Slop
                        });
                        cur.pressed_interactive = false;
                    }
                    cur.press_move_enabled = false;
                }
                cur.drag_won = true;
            } else if !is_touch_like && cur.max_travel > slop {
                if cur.pressed_interactive {
                    clear_press_reason = Some(PressEndReason::Slop);
                    cur.pressed_interactive = false;
                }
                cur.press_move_enabled = false;
            }
        }

        if let Some(reason) = clear_press_reason {
            self.cancel_widget_long_press_for_pointer(gesture_ptr);
            let local_target = prev_ap
                .press_target
                .or_else(|| prev_ap.down_visual_path.first().copied());
            let local_pos = local_target.and_then(|nid| {
                self.map_in_down_hit_or_live(engine, prev_ap.down_hit.as_ref(), nid, pos)
            });
            let detail = make_pointer_detail(
                pointer_id,
                prev_ap.kind,
                PointerPhase::Move,
                pos,
                Some(prev_ap.down_pos),
                local_pos,
                timestamp_ns,
                shift_pressed,
                is_secondary,
            );
            sink.dispatch(InteractionIntent::Press {
                visual_path: &prev_ap.down_visual_path,
                target: prev_ap.press_target,
                pressed: false,
                pointer_id,
                pointer: Some(detail),
                reason,
            })
            .map_err(InteractionError::Sink)?;
        }

        // Exclusive Drag target.
        if let Some(target_nid) = prev_ap.drag_target {
            let mapped_local = self.map_viewport_to_local(engine, target_nid, pos);
            if let Some(cur) = self.active_pointers.get_mut(&pointer_id) {
                if let Some(loc) = mapped_local {
                    cur.last_drag_local_pos = Some(loc);
                } else {
                    cur.drag_target = None;
                }
            }
            if let Some(local) = mapped_local {
                let detail = make_pointer_detail(
                    pointer_id,
                    prev_ap.kind,
                    PointerPhase::Move,
                    pos,
                    Some(prev_ap.down_pos),
                    Some(local),
                    timestamp_ns,
                    shift_pressed,
                    is_secondary,
                );
                let _ = sink.dispatch(InteractionIntent::Drag {
                    target: target_nid,
                    phase: DragPhase::Move,
                    pointer: detail,
                });
            } else {
                let detail = make_pointer_detail(
                    pointer_id,
                    prev_ap.kind,
                    PointerPhase::Cancel,
                    pos,
                    Some(prev_ap.down_pos),
                    prev_ap.last_drag_local_pos,
                    timestamp_ns,
                    shift_pressed,
                    is_secondary,
                );
                let _ = sink.dispatch(InteractionIntent::Drag {
                    target: target_nid,
                    phase: DragPhase::Cancel,
                    pointer: detail,
                });
            }
            return Ok(EventResult::HANDLED_REDRAW);
        }

        // Pure-Rust touch drag scroll: ZERO script calls!
        let cur_drag_won = self
            .active_pointers
            .get(&pointer_id)
            .is_some_and(|c| c.drag_won);
        if is_touch_like
            && let Some(sid) = prev_ap.scroll_id
            && self.scroll_owners.get(&sid) == Some(&pointer_id)
            && (dragging || cur_drag_won || next_max_travel > self.config.touch_scroll_slop)
        {
            self.cancel_widget_long_press_for_pointer(gesture_ptr);
            let dx = prev_ap.last_pos[0] - pos[0];
            let dy = prev_ap.last_pos[1] - pos[1];
            if !prev_ap.scroll_begun {
                self.dismiss_menu_and_readonly_on_scroll(host_io, sink)?;
            }
            let mut scroll_ok = false;
            let _ = engine.with_engine(|eng| {
                let mut s = scrolls.borrow_mut();
                let begun = if prev_ap.scroll_begun {
                    true
                } else {
                    s.begin_drag(sid).is_ok()
                };
                if begun && s.drag_by(sid, eng, [dx, dy], sample_dt).is_ok() {
                    scroll_ok = true;
                }
                Ok(())
            });
            if scroll_ok
                && let Some(cur) = self.active_pointers.get_mut(&pointer_id)
            {
                cur.drag_won = true;
                cur.scroll_begun = true;
            }
            return Ok(EventResult::HANDLED_REDRAW);
        }

        let cancelled = self.route_move_and_check_cancel(engine, router_pid, pos, kind);
        if cancelled {
            self.mark_pointer_cancelled_by_router(
                engine,
                scrolls,
                sink,
                pointer_id,
                timestamp_ns,
                shift_pressed,
            );
            return Ok(EventResult::HANDLED_REDRAW);
        }

        // Non-exclusive click-compatible PressMove (ONLY when explicitly registered on press target).
        if let Some(cur) = self.active_pointers.get(&pointer_id)
            && cur.press_move_enabled
            && !cur.drag_won
            && !cur.long_press_won
            && let Some(target_nid) = cur.press_target
        {
            let local_pos =
                self.map_in_down_hit_or_live(engine, cur.down_hit.as_ref(), target_nid, pos);
            let detail = make_pointer_detail(
                pointer_id,
                cur.kind,
                PointerPhase::Move,
                pos,
                Some(cur.down_pos),
                local_pos,
                timestamp_ns,
                shift_pressed,
                is_secondary,
            );
            sink.dispatch(InteractionIntent::PressMove {
                target: target_nid,
                pointer: detail,
            })
            .map_err(InteractionError::Sink)?;
        }

        Ok(EventResult::HANDLED_REDRAW)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pointer_up<E, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        event_kind: PointerKind,
        pointer_id: u64,
        router_pid: u32,
        kind: PointerDeviceKind,
        is_touch_like: bool,
        gesture_ptr: PointerId,
        pos: [f32; 2],
        timestamp_ns: u64,
        shift_pressed: bool,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let finished = self.active_pointers.remove(&pointer_id);
        let sample_dt =
            compute_sample_dt_secs(finished.as_ref().map(|ap| ap.last_ts), timestamp_ns);

        // Channel 1: Native Slot Output (update primary contact / contact=0 on lift).
        if self.primary_contact_id == Some(pointer_id) {
            self.recompute_primary_contact(engine, pos, timestamp_ns, true);
        }

        // Channel 2: Passive Pointer Observation (strictly gated by CONTACT bit).
        let passive_up = make_pointer_detail(
            pointer_id,
            finished.as_ref().map_or(event_kind, |ap| ap.kind),
            PointerPhase::Up,
            pos,
            finished.as_ref().map(|ap| ap.down_pos),
            None,
            timestamp_ns,
            shift_pressed,
            finished.as_ref().is_some_and(|ap| ap.secondary),
        );
        self.emit_passive_pointer(
            sink,
            passive_up,
            sample_dt,
            !self.active_pointers.is_empty(),
        )?;

        // Route Up with TopologyRouter FIRST so we observe synthesized `PointerCancel` when a
        // target disappeared before lift (cancel is terminal: NEVER revive click or inertia!).
        let pt = sk::Point::new(pos[0], pos[1]);
        let mut up_visual_path: Vec<NodeId> = Vec::new();
        let mut router_cancelled = finished.as_ref().is_some_and(|ap| ap.cancelled_by_router);
        let _ = engine.with_engine(|eng| {
            let snap = eng.spatial_snapshot(self.viewport)?;
            if let Ok(routed) = self.input_router.route_pointer(
                RouterPointerEvent::Up {
                    pointer_id: router_pid,
                    pos: pt,
                    button: 0,
                    kind,
                },
                &snap,
            ) {
                if router_events_cancelled_pointer(&routed.lifecycle_events, router_pid) {
                    router_cancelled = true;
                } else {
                    up_visual_path.extend(routed.hit_path.iter().rev().copied());
                }
            }
            if !router_cancelled
                && up_visual_path.is_empty()
                && let Some(hit) = snap.hit_test_top(pt)
                && let Ok(path) = snap.visual_path(hit.node)
            {
                up_visual_path.extend(path.iter().rev().copied());
            }
            Ok(())
        });

        // Clean up any pending widget long-press owned by this pointer.
        self.cancel_widget_long_press_for_pointer(gesture_ptr);

        // Handle text-selection target Up.
        if let Some(ap) = &finished
            && let Some(target_nid) = ap.text_target
        {
            if self
                .active_text_gesture
                .is_some_and(|(p, _, _)| p == gesture_ptr)
            {
                self.active_text_gesture = None;
            }
            let ptr_touch_like = is_touch_like_kind(ap.kind);
            if let Some(sid) = ap.scroll_id
                && self.scroll_owners.get(&sid) == Some(&pointer_id)
            {
                self.scroll_owners.remove(&sid);
                if ap.scroll_begun {
                    if router_cancelled {
                        let _ = engine.with_engine(|eng| {
                            let _ = scrolls.borrow_mut().cancel(sid, eng);
                            Ok(())
                        });
                    } else {
                        let _ = scrolls.borrow_mut().end_drag(sid);
                    }
                }
            }
            if !ap.secondary {
                let sample = PointerSample {
                    pointer: gesture_ptr,
                    kind: if router_cancelled {
                        PointerEventKind::Cancel
                    } else {
                        PointerEventKind::Up
                    },
                    position: pos,
                    timestamp_ns,
                };
                if ptr_touch_like && !ap.text_editable {
                    if ap.long_press_won {
                        let mut lp_events = self
                            .text_touch_long_press
                            .handle_pointer(sample, &mut self.gesture_arena)
                            .unwrap_or_default();
                        self.gesture_arena.sweep(gesture_ptr);
                        for outcome in self.gesture_arena.take_outcomes() {
                            lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                            let _ = self.drag_recognizer.on_arena_outcome(outcome);
                        }
                        for ev in lp_events {
                            let _ = self.forward_long_press_event(
                                engine,
                                sink,
                                target_nid,
                                ap.kind,
                                shift_pressed,
                                pos,
                                ev,
                            );
                        }
                    } else if !ap.scroll_begun && !ap.drag_won && !router_cancelled {
                        let _ = self
                            .text_touch_long_press
                            .handle_pointer(sample, &mut self.gesture_arena);
                        if ap.scroll_id.is_some() {
                            let _ = self
                                .drag_recognizer
                                .handle_pointer(sample, &mut self.gesture_arena);
                        }
                        self.gesture_arena.sweep(gesture_ptr);
                        for outcome in self.gesture_arena.take_outcomes() {
                            let _ = self.text_touch_long_press.on_arena_outcome(outcome);
                            if ap.scroll_id.is_some() {
                                let _ = self.drag_recognizer.on_arena_outcome(outcome);
                            }
                        }
                        let final_travel = ap
                            .max_travel
                            .max((pos[0] - ap.down_pos[0]).hypot(pos[1] - ap.down_pos[1]));
                        if final_travel <= self.config.touch_scroll_slop {
                            let local_pos = self.map_in_down_hit_or_live(
                                engine,
                                ap.down_hit.as_ref(),
                                target_nid,
                                pos,
                            );
                            let _ = sink.dispatch(InteractionIntent::SelectionGesture(
                                SelectionGestureEvent {
                                    target: target_nid,
                                    kind: SelectionGestureKind::TapUp,
                                    device: ap.kind,
                                    viewport_pos: pos,
                                    local_pos,
                                    delta: [0.0, 0.0],
                                    tap_count: 1,
                                    shift: shift_pressed,
                                },
                            ));
                        }
                    } else {
                        if ap.scroll_id.is_some() {
                            let _ = self
                                .drag_recognizer
                                .handle_pointer(sample, &mut self.gesture_arena);
                        }
                        self.gesture_arena.sweep(gesture_ptr);
                        for outcome in self.gesture_arena.take_outcomes() {
                            let _ = self.text_touch_long_press.on_arena_outcome(outcome);
                            let _ = self.drag_recognizer.on_arena_outcome(outcome);
                        }
                    }
                } else {
                    self.feed_editable_or_mouse_text_sample(
                        engine,
                        sink,
                        sample,
                        target_nid,
                        ap.kind,
                        ptr_touch_like,
                        shift_pressed,
                        pos,
                        if router_cancelled {
                            ArenaStep::Cancel
                        } else {
                            ArenaStep::Sweep
                        },
                    );
                }
            }
            return Ok(EventResult::HANDLED_REDRAW);
        }

        if is_touch_like {
            let sample = PointerSample {
                pointer: gesture_ptr,
                kind: if router_cancelled {
                    PointerEventKind::Cancel
                } else {
                    PointerEventKind::Up
                },
                position: pos,
                timestamp_ns,
            };
            let _ = self
                .drag_recognizer
                .handle_pointer(sample, &mut self.gesture_arena);
            if router_cancelled {
                self.gesture_arena.cancel(gesture_ptr);
            } else {
                self.gesture_arena.sweep(gesture_ptr);
            }
            for outcome in self.gesture_arena.take_outcomes() {
                let _ = self.drag_recognizer.on_arena_outcome(outcome);
            }
        }

        let final_travel = finished
            .as_ref()
            .map(|ap| {
                ap.max_travel
                    .max((pos[0] - ap.down_pos[0]).hypot(pos[1] - ap.down_pos[1]))
            })
            .unwrap_or(0.0);
        let tap_slop = finished
            .as_ref()
            .map(|ap| {
                if is_touch_like_kind(ap.kind) {
                    self.config.touch_scroll_slop
                } else {
                    self.config.mouse_click_slop
                }
            })
            .unwrap_or(self.config.touch_scroll_slop);
        let was_tap = !router_cancelled
            && finished.as_ref().is_some_and(|ap| {
                !ap.drag_won && !ap.long_press_won && final_travel <= tap_slop
            });
        let had_visual_or_drag = finished.as_ref().is_some_and(|ap| {
            ap.pressed_interactive
                || ap.drag_target.is_some()
                || ap.scroll_begun
                || ap.long_press_won
        });

        if let Some(ap) = &finished {
            if ap.pressed_interactive {
                let local_target = ap
                    .press_target
                    .or_else(|| ap.down_visual_path.first().copied());
                let local_pos = local_target.and_then(|nid| {
                    self.map_in_down_hit_or_live(engine, ap.down_hit.as_ref(), nid, pos)
                });
                let detail = make_pointer_detail(
                    pointer_id,
                    ap.kind,
                    if router_cancelled {
                        PointerPhase::Cancel
                    } else {
                        PointerPhase::Up
                    },
                    pos,
                    Some(ap.down_pos),
                    local_pos,
                    timestamp_ns,
                    shift_pressed,
                    ap.secondary,
                );
                sink.dispatch(InteractionIntent::Press {
                    visual_path: &ap.down_visual_path,
                    target: ap.press_target,
                    pressed: false,
                    pointer_id,
                    pointer: Some(detail),
                    reason: if router_cancelled {
                        PressEndReason::TargetLost
                    } else {
                        PressEndReason::Up
                    },
                })
                .map_err(InteractionError::Sink)?;
            }
            if let Some(target_nid) = ap.drag_target {
                let mapped_local = if router_cancelled {
                    None
                } else {
                    self.map_viewport_to_local(engine, target_nid, pos)
                };
                if let Some(local) = mapped_local {
                    let detail = make_pointer_detail(
                        pointer_id,
                        ap.kind,
                        PointerPhase::Up,
                        pos,
                        Some(ap.down_pos),
                        Some(local),
                        timestamp_ns,
                        shift_pressed,
                        ap.secondary,
                    );
                    let _ = sink.dispatch(InteractionIntent::Drag {
                        target: target_nid,
                        phase: DragPhase::Up,
                        pointer: detail,
                    });
                } else {
                    let detail = make_pointer_detail(
                        pointer_id,
                        ap.kind,
                        PointerPhase::Cancel,
                        pos,
                        Some(ap.down_pos),
                        ap.last_drag_local_pos,
                        timestamp_ns,
                        shift_pressed,
                        ap.secondary,
                    );
                    let _ = sink.dispatch(InteractionIntent::Drag {
                        target: target_nid,
                        phase: DragPhase::Cancel,
                        pointer: detail,
                    });
                }
            }
            if let Some(sid) = ap.scroll_id
                && self.scroll_owners.get(&sid) == Some(&pointer_id)
            {
                self.scroll_owners.remove(&sid);
                if ap.scroll_begun {
                    if router_cancelled {
                        let _ = engine.with_engine(|eng| {
                            let _ = scrolls.borrow_mut().cancel(sid, eng);
                            Ok(())
                        });
                    } else {
                        let _ = scrolls.borrow_mut().end_drag(sid);
                    }
                }
            }
        }

        if router_cancelled {
            return Ok(if had_visual_or_drag {
                EventResult::HANDLED_REDRAW
            } else {
                EventResult::IGNORED
            });
        }

        let had_drag_target = finished.as_ref().is_some_and(|ap| ap.drag_target.is_some());
        let (down_path, down_hit, down_pos, ptr_kind, secondary) = match finished {
            Some(ap) => (
                ap.down_visual_path,
                ap.down_hit,
                Some(ap.down_pos),
                ap.kind,
                ap.secondary,
            ),
            None => (Vec::new(), None, None, event_kind, false),
        };
        let click_path = if !up_visual_path.is_empty() {
            up_visual_path
        } else {
            down_path
        };

        if was_tap && !had_drag_target {
            let has_ro_or_menu = host_io.borrow().active_text_menu_token() != 0
                || self.registry.borrow().has_registered_read_only_text_target();
            if has_ro_or_menu {
                self.registry.borrow_mut().set_has_read_only_selection(false);
                sink.dispatch(InteractionIntent::ClearReadOnlySelections)
                    .map_err(InteractionError::Sink)?;
            }
        }

        if was_tap && !click_path.is_empty() {
            let (click_target, should_dispatch) = self.resolve_click_target(&click_path);
            if should_dispatch {
                let local_target = click_target.or_else(|| click_path.first().copied());
                let local_pos = local_target.and_then(|nid| {
                    self.map_in_down_hit_or_live(engine, down_hit.as_ref(), nid, pos)
                });
                let detail = make_pointer_detail(
                    pointer_id,
                    ptr_kind,
                    PointerPhase::Up,
                    pos,
                    down_pos,
                    local_pos,
                    timestamp_ns,
                    shift_pressed,
                    secondary,
                );
                let handled = sink
                    .dispatch(InteractionIntent::Click {
                        visual_path: &click_path,
                        target: click_target,
                        pointer: Some(detail),
                    })
                    .map_err(InteractionError::Sink)?;
                if handled {
                    return Ok(EventResult::HANDLED_REDRAW);
                }
            }
            return Ok(if had_visual_or_drag {
                EventResult::REDRAW
            } else {
                EventResult::IGNORED
            });
        }

        Ok(if had_visual_or_drag {
            EventResult::HANDLED_REDRAW
        } else {
            EventResult::REDRAW
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pointer_cancel<E, S>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        event_kind: PointerKind,
        pointer_id: u64,
        router_pid: u32,
        is_touch_like: bool,
        gesture_ptr: PointerId,
        _raw_pos: [f32; 2],
        timestamp_ns: u64,
        shift_pressed: bool,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let removed = self.active_pointers.remove(&pointer_id);
        let had_active = removed.is_some();
        let mut handled_text_cancel = false;

        // Preserve the pointer's last real coordinate on Cancel — OS Cancel events frequently
        // deliver (0, 0), which must NEVER clobber pointer slots, passive observers, or drag state.
        let safe_pos = removed
            .as_ref()
            .map(|ap| ap.last_pos)
            .unwrap_or(self.last_pointer_logical);
        let sample_dt =
            compute_sample_dt_secs(removed.as_ref().map(|ap| ap.last_ts), timestamp_ns);

        // Channel 1: Native Slot Output (never overwrite xy with OS Cancel's raw_pos).
        if self.primary_contact_id == Some(pointer_id) {
            self.recompute_primary_contact(engine, safe_pos, timestamp_ns, false);
        }

        // Channel 2: Passive Pointer Observation (physical Cancel; strictly gated by CONTACT bit).
        let passive_cancel = make_pointer_detail(
            pointer_id,
            removed.as_ref().map_or(event_kind, |ap| ap.kind),
            PointerPhase::Cancel,
            safe_pos,
            removed.as_ref().map(|ap| ap.down_pos),
            None,
            timestamp_ns,
            shift_pressed,
            removed.as_ref().is_some_and(|ap| ap.secondary),
        );
        self.emit_passive_pointer(
            sink,
            passive_cancel,
            sample_dt,
            !self.active_pointers.is_empty(),
        )?;

        self.cancel_widget_long_press_for_pointer(gesture_ptr);

        if let Some(ap) = removed {
            if let Some(target_nid) = ap.text_target {
                handled_text_cancel = true;
                if self
                    .active_text_gesture
                    .is_some_and(|(p, _, _)| p == gesture_ptr)
                {
                    self.active_text_gesture = None;
                }
                if !ap.secondary {
                    let sample = PointerSample {
                        pointer: gesture_ptr,
                        kind: PointerEventKind::Cancel,
                        position: safe_pos,
                        timestamp_ns,
                    };
                    let ptr_touch_like = is_touch_like_kind(ap.kind);
                    if ptr_touch_like && !ap.text_editable {
                        let mut lp_events = self
                            .text_touch_long_press
                            .handle_pointer(sample, &mut self.gesture_arena)
                            .unwrap_or_default();
                        if ap.scroll_id.is_some() {
                            let _ = self
                                .drag_recognizer
                                .handle_pointer(sample, &mut self.gesture_arena);
                        }
                        self.gesture_arena.cancel(gesture_ptr);
                        for outcome in self.gesture_arena.take_outcomes() {
                            lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                            if ap.scroll_id.is_some() {
                                let _ = self.drag_recognizer.on_arena_outcome(outcome);
                            }
                        }
                        if ap.long_press_won {
                            for ev in lp_events {
                                let _ = self.forward_long_press_event(
                                    engine,
                                    sink,
                                    target_nid,
                                    ap.kind,
                                    shift_pressed,
                                    safe_pos,
                                    ev,
                                );
                            }
                        }
                    } else {
                        self.feed_editable_or_mouse_text_sample(
                            engine,
                            sink,
                            sample,
                            target_nid,
                            ap.kind,
                            ptr_touch_like,
                            shift_pressed,
                            safe_pos,
                            ArenaStep::Cancel,
                        );
                    }
                }
            }
            if ap.pressed_interactive {
                let local_target = ap
                    .press_target
                    .or_else(|| ap.down_visual_path.first().copied());
                let local_pos = local_target.and_then(|nid| {
                    self.map_in_down_hit_or_live(engine, ap.down_hit.as_ref(), nid, safe_pos)
                });
                let detail = make_pointer_detail(
                    pointer_id,
                    ap.kind,
                    PointerPhase::Cancel,
                    safe_pos,
                    Some(ap.down_pos),
                    local_pos,
                    timestamp_ns,
                    shift_pressed,
                    ap.secondary,
                );
                sink.dispatch(InteractionIntent::Press {
                    visual_path: &ap.down_visual_path,
                    target: ap.press_target,
                    pressed: false,
                    pointer_id,
                    pointer: Some(detail),
                    reason: PressEndReason::Cancel,
                })
                .map_err(InteractionError::Sink)?;
            }
            if let Some(target_nid) = ap.drag_target {
                let local_pos = ap
                    .last_drag_local_pos
                    .or_else(|| self.map_viewport_to_local(engine, target_nid, safe_pos));
                let detail = make_pointer_detail(
                    pointer_id,
                    ap.kind,
                    PointerPhase::Cancel,
                    safe_pos,
                    Some(ap.down_pos),
                    local_pos,
                    timestamp_ns,
                    shift_pressed,
                    ap.secondary,
                );
                let _ = sink.dispatch(InteractionIntent::Drag {
                    target: target_nid,
                    phase: DragPhase::Cancel,
                    pointer: detail,
                });
            }
            if let Some(sid) = ap.scroll_id
                && self.scroll_owners.get(&sid) == Some(&pointer_id)
            {
                self.scroll_owners.remove(&sid);
                if ap.scroll_begun {
                    let _ = engine.with_engine(|eng| {
                        let _ = scrolls.borrow_mut().cancel(sid, eng);
                        Ok(())
                    });
                }
            }
        }

        if is_touch_like && !handled_text_cancel {
            let sample = PointerSample {
                pointer: gesture_ptr,
                kind: PointerEventKind::Cancel,
                position: safe_pos,
                timestamp_ns,
            };
            let _ = self
                .drag_recognizer
                .handle_pointer(sample, &mut self.gesture_arena);
            self.gesture_arena.cancel(gesture_ptr);
        }

        let _ = engine.with_engine(|eng| {
            let snap = eng.spatial_snapshot(self.viewport)?;
            let _ = self.input_router.route_pointer(
                RouterPointerEvent::Cancel {
                    pointer_id: router_pid,
                },
                &snap,
            );
            Ok(())
        });

        Ok(if had_active {
            EventResult::HANDLED_REDRAW
        } else {
            EventResult::IGNORED
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pointer_hover<E, S>(
        &mut self,
        engine: &E,
        sink: &mut S,
        pointer_id: u64,
        router_pid: u32,
        ptr_kind: PointerKind,
        router_kind: PointerDeviceKind,
        pos: [f32; 2],
        timestamp_ns: u64,
        shift_pressed: bool,
        explicit_dt: Option<f32>,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let dt_secs = explicit_dt
            .filter(|dt| dt.is_finite() && *dt > 1e-4)
            .unwrap_or_else(|| compute_sample_dt_secs(self.last_pointer_ts_ns, timestamp_ns));

        // Channel 1: Native Slot Output (only when no active touch/mouse press owns the slot).
        if self.primary_contact_id.is_none() {
            self.update_primary_pointer_motion(engine, pos, timestamp_ns, dt_secs, false);
        }

        // Channel 2: Passive Pointer Observation (strictly gated by HOVER bit).
        let passive_hover = make_pointer_detail(
            pointer_id,
            ptr_kind,
            PointerPhase::Hover,
            pos,
            None,
            None,
            timestamp_ns,
            shift_pressed,
            false,
        );
        self.emit_passive_pointer(
            sink,
            passive_hover,
            dt_secs,
            !self.active_pointers.is_empty(),
        )?;

        // Channel 3: Semantic Hover routing.
        if router_kind.supports_hover() {
            self.active_hover_pointer = Some((router_pid, pointer_id, ptr_kind));
            let pt = sk::Point::new(pos[0], pos[1]);
            let mut top_node: Option<NodeId> = None;
            let mut hover_path: Vec<NodeId> = Vec::new();
            let _ = engine.with_engine(|eng| {
                let snap = eng.spatial_snapshot(self.viewport)?;
                if let Ok(routed) = self.input_router.route_pointer(
                    RouterPointerEvent::Hover {
                        pointer_id: router_pid,
                        pos: pt,
                        kind: router_kind,
                    },
                    &snap,
                ) {
                    top_node = routed.target;
                    hover_path.extend(routed.hit_path.iter().rev().copied());
                }
                Ok(())
            });

            self.dispatch_hover_if_changed(
                engine,
                sink,
                pointer_id,
                ptr_kind,
                pos,
                timestamp_ns,
                shift_pressed,
                top_node,
                &hover_path,
            )?;
        }

        Ok(EventResult::HANDLED_REDRAW)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch_hover_if_changed<E, S>(
        &mut self,
        engine: &E,
        sink: &mut S,
        pointer_id: u64,
        ptr_kind: PointerKind,
        pos: [f32; 2],
        timestamp_ns: u64,
        shift_pressed: bool,
        top_node: Option<NodeId>,
        hover_path: &[NodeId],
    ) -> Result<bool, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let resolved_hover = {
            let reg = self.registry.borrow();
            if reg.has_any_node_capabilities() {
                reg.find_capable_node(hover_path, NodeInteractionCapabilities::HOVER)
                    .map(|(nid, _)| nid)
            } else {
                top_node
            }
        };

        if resolved_hover == self.hovered_node {
            return Ok(false);
        }
        self.hovered_node = resolved_hover;

        let local_pos =
            resolved_hover.and_then(|nid| self.map_viewport_to_local(engine, nid, pos));
        let detail = make_pointer_detail(
            pointer_id,
            ptr_kind,
            PointerPhase::Hover,
            pos,
            None,
            local_pos,
            timestamp_ns,
            shift_pressed,
            false,
        );
        let dispatch_path: &[NodeId] = if resolved_hover.is_some() {
            hover_path
        } else {
            &[]
        };
        sink.dispatch(InteractionIntent::Hover {
            visual_path: dispatch_path,
            pointer: Some(detail),
        })
        .map_err(InteractionError::Sink)?;
        Ok(true)
    }

    pub(crate) fn resolve_click_target(&self, click_path: &[NodeId]) -> (Option<NodeId>, bool) {
        let reg = self.registry.borrow();
        if reg.has_any_node_capabilities() {
            let found = reg
                .find_capable_node(click_path, NodeInteractionCapabilities::CLICK)
                .map(|(nid, _)| nid);
            (found, found.is_some())
        } else {
            (None, true)
        }
    }

    fn emit_passive_pointer<S: InteractionSink>(
        &self,
        sink: &mut S,
        detail: PointerDetail,
        dt_secs: f32,
        pressed: bool,
    ) -> Result<bool, InteractionError<S::Error>> {
        let mask = self.registry.borrow().pointer_observation_mask();
        if mask.is_empty() {
            return Ok(false);
        }
        let subscribed = match detail.phase {
            PointerPhase::Down | PointerPhase::Up | PointerPhase::Cancel => {
                mask.contains(PointerObservationMask::CONTACT)
            }
            PointerPhase::Move => mask.contains(PointerObservationMask::MOVE),
            PointerPhase::Hover | PointerPhase::Remove => {
                mask.contains(PointerObservationMask::HOVER)
            }
            _ => false,
        };
        if !subscribed {
            return Ok(false);
        }
        sink.dispatch(InteractionIntent::Pointer {
            detail,
            dt_secs,
            pressed,
        })
        .map_err(InteractionError::Sink)
    }

    fn update_primary_pointer_motion<E: EngineAccess>(
        &mut self,
        engine: &E,
        pos: [f32; 2],
        timestamp_ns: u64,
        dt_secs: f32,
        contact: bool,
    ) {
        let dt = if dt_secs.is_finite() && dt_secs > 1e-4 {
            dt_secs
        } else {
            1.0 / 60.0
        };
        let vx = (pos[0] - self.last_pointer_logical[0]) / dt;
        let vy = (pos[1] - self.last_pointer_logical[1]) / dt;
        let speed = vx.hypot(vy);
        let vel_norm = (speed / 900.0).min(1.0);
        self.last_pointer_logical = pos;
        self.last_pointer_ts_ns = Some(timestamp_ns);
        self.last_pointer_vel_gain = 0.25 + 0.65 * vel_norm;
        self.sync_pointer_slots(engine, contact);
    }

    fn recompute_primary_contact<E: EngineAccess>(
        &mut self,
        engine: &E,
        fallback_pos: [f32; 2],
        timestamp_ns: u64,
        update_pos_when_empty: bool,
    ) {
        let next_primary = self
            .active_pointers
            .iter()
            .min_by_key(|(_, ap)| ap.press_seq)
            .map(|(&pid, ap)| (pid, ap.last_pos, ap.last_ts));
        match next_primary {
            Some((pid, next_pos, next_ts)) => {
                self.primary_contact_id = Some(pid);
                self.last_pointer_logical = next_pos;
                self.last_pointer_ts_ns = Some(next_ts);
                self.last_pointer_vel_gain = 0.25;
                self.sync_pointer_slots(engine, true);
            }
            None => {
                self.primary_contact_id = None;
                if update_pos_when_empty {
                    self.last_pointer_logical = fallback_pos;
                }
                self.last_pointer_ts_ns = Some(timestamp_ns);
                self.last_pointer_vel_gain = 0.25;
                self.sync_pointer_slots(engine, false);
            }
        }
    }

    pub(crate) fn sync_pointer_slots<E: EngineAccess>(&mut self, engine: &E, contact: bool) {
        let [x, y] = self.last_pointer_logical;
        let gain = self.last_pointer_vel_gain;
        let contact_f = if contact { 1.0 } else { 0.0 };
        let viewport_slot = self.registry.borrow().pointer_slot();
        let has_local = self.registry.borrow().has_local_pointer_slots();

        if viewport_slot.is_none() && !has_local {
            return;
        }

        let _ = engine.with_engine(|eng| {
            if let Some(slot) = viewport_slot {
                let _ = eng.set_slot(slot, [x, y, gain, contact_f]);
            }
            if has_local && let Ok(snap) = eng.spatial_snapshot(self.viewport) {
                self.last_local_slot_spatial_version = Some(snap.version());
                let mut reg = self.registry.borrow_mut();
                let mut updates: Vec<(lim_ui_core::Slot<[f32; 4]>, [f32; 4])> = Vec::new();
                for (&node, entry) in reg.local_pointer_slots_mut().iter_mut() {
                    if let Ok(lp) = snap.map_point(None, Some(node), sk::Point::new(x, y)) {
                        let next = [lp.x, lp.y, gain, contact_f];
                        if entry.last_written != Some(next) {
                            entry.last_written = Some(next);
                            updates.push((entry.slot, next));
                        }
                    } else if let Some(prev) = entry.last_written
                        && prev[3] != 0.0
                    {
                        let cleared = [prev[0], prev[1], 0.25, 0.0];
                        entry.last_written = Some(cleared);
                        updates.push((entry.slot, cleared));
                    }
                }
                drop(reg);
                for (slot, val) in updates {
                    let _ = eng.set_slot(slot, val);
                }
            }
            Ok(())
        });
    }

    pub(crate) fn sync_local_pointer_slots_if_spatial_changed<E: EngineAccess>(
        &mut self,
        engine: &E,
    ) {
        if !self.registry.borrow().has_local_pointer_slots() {
            return;
        }
        let mut current_version: Option<u64> = None;
        let _ = engine.with_engine(|eng| {
            if let Ok(snap) = eng.spatial_snapshot(self.viewport) {
                current_version = Some(snap.version());
            }
            Ok(())
        });
        if current_version.is_some() && current_version != self.last_local_slot_spatial_version {
            let contact = self.primary_contact_id.is_some();
            self.sync_pointer_slots(engine, contact);
        }
    }

    pub(crate) fn cancel_widget_long_press_for_pointer(&mut self, gesture_ptr: PointerId) {
        if self
            .active_widget_long_press
            .is_some_and(|(p, _, _, _)| p == gesture_ptr)
        {
            self.active_widget_long_press = None;
            self.widget_long_press.reset();
        }
    }

    fn claim_scroll_owner(&mut self, scroll_id: Option<u32>, pointer_id: u64) -> Option<u32> {
        let sid = scroll_id?;
        if let std::collections::hash_map::Entry::Vacant(e) = self.scroll_owners.entry(sid) {
            e.insert(pointer_id);
            Some(sid)
        } else {
            None
        }
    }

    fn dismiss_menu_and_readonly_on_scroll<S: InteractionSink>(
        &mut self,
        host_io: &Rc<RefCell<HostIo>>,
        sink: &mut S,
    ) -> Result<(), InteractionError<S::Error>> {
        let had_menu = host_io.borrow().active_text_menu_token() != 0;
        if had_menu {
            self.hide_active_text_menu(host_io, sink);
        }
        if had_menu || self.registry.borrow().has_read_only_selection() {
            self.registry.borrow_mut().set_has_read_only_selection(false);
            sink.dispatch(InteractionIntent::ClearReadOnlySelections)
                .map_err(InteractionError::Sink)?;
        }
        Ok(())
    }

    fn route_move_and_check_cancel<E: EngineAccess>(
        &mut self,
        engine: &E,
        router_pid: u32,
        pos: [f32; 2],
        kind: PointerDeviceKind,
    ) -> bool {
        let pt = sk::Point::new(pos[0], pos[1]);
        let mut cancelled = false;
        let _ = engine.with_engine(|eng| {
            let snap = eng.spatial_snapshot(self.viewport)?;
            if let Ok(routed) = self.input_router.route_pointer(
                RouterPointerEvent::Move {
                    pointer_id: router_pid,
                    pos: pt,
                    kind,
                },
                &snap,
            ) && router_events_cancelled_pointer(&routed.lifecycle_events, router_pid)
            {
                cancelled = true;
            }
            Ok(())
        });
        cancelled
    }

    pub(crate) fn mark_pointer_cancelled_by_router<E, S>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
        pointer_id: u64,
        timestamp_ns: u64,
        shift_pressed: bool,
    ) where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let rpid = if pointer_id != 0 {
            pointer_id as u32
        } else {
            1
        };
        self.cancel_widget_long_press_for_pointer(PointerId(rpid));

        let cancelled_info = if let Some(ap) = self.active_pointers.get_mut(&pointer_id) {
            ap.cancelled_by_router = true;
            ap.press_move_enabled = false;
            let clear_press = std::mem::take(&mut ap.pressed_interactive);
            let drag_target = ap.drag_target.take();
            let scroll_id = ap.scroll_id.take();
            let scroll_begun = std::mem::take(&mut ap.scroll_begun);
            Some((
                clear_press,
                ap.press_target,
                ap.down_visual_path.clone(),
                ap.down_hit.clone(),
                ap.down_pos,
                ap.last_pos,
                ap.kind,
                ap.secondary,
                drag_target,
                ap.last_drag_local_pos,
                scroll_id,
                scroll_begun,
            ))
        } else {
            None
        };

        if let Some((
            clear_press,
            press_target,
            down_visual_path,
            down_hit,
            down_pos,
            last_pos,
            kind,
            secondary,
            drag_target,
            last_drag_local_pos,
            scroll_id,
            scroll_begun,
        )) = cancelled_info
        {
            if clear_press {
                let local_target = press_target.or_else(|| down_visual_path.first().copied());
                let local_pos = local_target.and_then(|nid| {
                    self.map_in_down_hit_or_live(engine, down_hit.as_ref(), nid, last_pos)
                });
                let detail = make_pointer_detail(
                    pointer_id,
                    kind,
                    PointerPhase::Cancel,
                    last_pos,
                    Some(down_pos),
                    local_pos,
                    timestamp_ns,
                    shift_pressed,
                    secondary,
                );
                let _ = sink.dispatch(InteractionIntent::Press {
                    visual_path: &down_visual_path,
                    target: press_target,
                    pressed: false,
                    pointer_id,
                    pointer: Some(detail),
                    reason: PressEndReason::TargetLost,
                });
            }
            if let Some(target_nid) = drag_target {
                let detail = make_pointer_detail(
                    pointer_id,
                    kind,
                    PointerPhase::Cancel,
                    last_pos,
                    Some(down_pos),
                    last_drag_local_pos,
                    timestamp_ns,
                    shift_pressed,
                    secondary,
                );
                let _ = sink.dispatch(InteractionIntent::Drag {
                    target: target_nid,
                    phase: DragPhase::Cancel,
                    pointer: detail,
                });
            }
            if let Some(sid) = scroll_id
                && self.scroll_owners.get(&sid) == Some(&pointer_id)
            {
                self.scroll_owners.remove(&sid);
                if scroll_begun {
                    let _ = engine.with_engine(|eng| {
                        let _ = scrolls.borrow_mut().cancel(sid, eng);
                        Ok(())
                    });
                }
            }
        }
    }

    pub(crate) fn map_in_down_hit_or_live<E: EngineAccess>(
        &self,
        engine: &E,
        down_hit: Option<&HitTestResult>,
        target: NodeId,
        viewport_pos: [f32; 2],
    ) -> Option<[f32; 2]> {
        if let Some(hit) = down_hit
            && let Some(entry) = hit.entries.iter().find(|e| e.target == target)
            && let Ok(lp) = entry.map_point(sk::Point::new(viewport_pos[0], viewport_pos[1]))
        {
            return Some([lp.x, lp.y]);
        }
        self.map_viewport_to_local(engine, target, viewport_pos)
    }

    pub(crate) fn map_viewport_to_local<E: EngineAccess>(
        &self,
        engine: &E,
        target: NodeId,
        viewport_pos: [f32; 2],
    ) -> Option<[f32; 2]> {
        let mut mapped: Option<[f32; 2]> = None;
        let _ = engine.with_engine(|eng| {
            if let Ok(snap) = eng.spatial_snapshot(self.viewport)
                && let Ok(lp) = snap.map_point(
                    None,
                    Some(target),
                    sk::Point::new(viewport_pos[0], viewport_pos[1]),
                )
            {
                mapped = Some([lp.x, lp.y]);
            }
            Ok(())
        });
        mapped
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_editable_or_mouse_text_sample<E, S>(
        &mut self,
        engine: &E,
        sink: &mut S,
        sample: PointerSample,
        target: NodeId,
        device: PointerKind,
        is_touch_like: bool,
        shift: bool,
        cancel_pos: [f32; 2],
        step: ArenaStep,
    ) where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        if is_touch_like {
            let mut lp_events = self
                .text_touch_long_press
                .handle_pointer(sample, &mut self.gesture_arena)
                .unwrap_or_default();
            let mut td_events = self
                .text_touch_tap_drag
                .handle_pointer(sample, &mut self.gesture_arena)
                .unwrap_or_default();
            match step {
                ArenaStep::Close => self.gesture_arena.close(sample.pointer),
                ArenaStep::Drain => {}
                ArenaStep::Sweep => self.gesture_arena.sweep(sample.pointer),
                ArenaStep::Cancel => self.gesture_arena.cancel(sample.pointer),
            }
            for outcome in self.gesture_arena.take_outcomes() {
                lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                td_events.extend(self.text_touch_tap_drag.on_arena_outcome(outcome));
            }
            for ev in td_events {
                let _ = self.forward_tap_drag_event(
                    engine, sink, target, device, shift, cancel_pos, ev,
                );
            }
            for ev in lp_events {
                let _ = self.forward_long_press_event(
                    engine, sink, target, device, shift, cancel_pos, ev,
                );
            }
        } else {
            let mut td_events = self
                .text_mouse_tap_drag
                .handle_pointer(sample, &mut self.gesture_arena)
                .unwrap_or_default();
            match step {
                ArenaStep::Close => self.gesture_arena.close(sample.pointer),
                ArenaStep::Drain => {}
                ArenaStep::Sweep => self.gesture_arena.sweep(sample.pointer),
                ArenaStep::Cancel => self.gesture_arena.cancel(sample.pointer),
            }
            for outcome in self.gesture_arena.take_outcomes() {
                td_events.extend(self.text_mouse_tap_drag.on_arena_outcome(outcome));
            }
            for ev in td_events {
                let _ = self.forward_tap_drag_event(
                    engine, sink, target, device, shift, cancel_pos, ev,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn forward_tap_drag_event<E, S>(
        &self,
        engine: &E,
        sink: &mut S,
        target: NodeId,
        device: PointerKind,
        shift: bool,
        cancel_pos: [f32; 2],
        ev: TapAndDragEvent,
    ) -> Result<bool, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let (kind, viewport_pos, delta, tap_count) = match ev {
            TapAndDragEvent::TapDown {
                position,
                consecutive_tap_count,
                ..
            } => (
                SelectionGestureKind::TapDown,
                position,
                [0.0, 0.0],
                consecutive_tap_count,
            ),
            TapAndDragEvent::TapUp {
                position,
                consecutive_tap_count,
                ..
            } => (
                SelectionGestureKind::TapUp,
                position,
                [0.0, 0.0],
                consecutive_tap_count,
            ),
            TapAndDragEvent::DragStart {
                position,
                consecutive_tap_count,
                ..
            } => (
                SelectionGestureKind::DragStart,
                position,
                [0.0, 0.0],
                consecutive_tap_count,
            ),
            TapAndDragEvent::DragUpdate {
                position,
                delta,
                consecutive_tap_count,
                ..
            } => (
                SelectionGestureKind::DragUpdate,
                position,
                delta,
                consecutive_tap_count,
            ),
            TapAndDragEvent::DragEnd {
                position,
                consecutive_tap_count,
                ..
            } => (
                SelectionGestureKind::DragEnd,
                position,
                [0.0, 0.0],
                consecutive_tap_count,
            ),
            TapAndDragEvent::Cancel { .. } => {
                (SelectionGestureKind::Cancel, cancel_pos, [0.0, 0.0], 1)
            }
        };
        let local_pos = self.map_viewport_to_local(engine, target, viewport_pos);
        sink.dispatch(InteractionIntent::SelectionGesture(SelectionGestureEvent {
            target,
            kind,
            device,
            viewport_pos,
            local_pos,
            delta,
            tap_count,
            shift,
        }))
        .map_err(InteractionError::Sink)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn forward_long_press_event<E, S>(
        &self,
        engine: &E,
        sink: &mut S,
        target: NodeId,
        device: PointerKind,
        shift: bool,
        cancel_pos: [f32; 2],
        ev: LongPressEvent,
    ) -> Result<bool, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        let (kind, viewport_pos, delta) = match ev {
            LongPressEvent::Start { position, .. } => {
                (SelectionGestureKind::LongPressStart, position, [0.0, 0.0])
            }
            LongPressEvent::MoveUpdate {
                position,
                offset_from_origin,
                ..
            } => (
                SelectionGestureKind::LongPressUpdate,
                position,
                offset_from_origin,
            ),
            LongPressEvent::End { position, .. } => {
                (SelectionGestureKind::LongPressEnd, position, [0.0, 0.0])
            }
            LongPressEvent::Cancel { .. } => {
                (SelectionGestureKind::Cancel, cancel_pos, [0.0, 0.0])
            }
        };
        let local_pos = self.map_viewport_to_local(engine, target, viewport_pos);
        sink.dispatch(InteractionIntent::SelectionGesture(SelectionGestureEvent {
            target,
            kind,
            device,
            viewport_pos,
            local_pos,
            delta,
            tap_count: 1,
            shift,
        }))
        .map_err(InteractionError::Sink)
    }
}

#[derive(Debug, Clone, Copy)]
enum ArenaStep {
    Close,
    Drain,
    Sweep,
    Cancel,
}
