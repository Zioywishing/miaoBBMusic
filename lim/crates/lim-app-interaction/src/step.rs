//! 120Hz pure-Rust interaction stepping: scroll physics, local pointer slot re-projection,
//! stationary hover / sequence revalidation, touch & widget long-press timers, directed edge
//! auto-scroll, collapsed caret blink clock, and live focus ring tracking.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_gestures::{LongPressEvent, PointerId, TapAndDragEvent};
use lim_host::HostIo;
use lim_input::PointerPhase;
use lim_input_router::TopologyEvent;
use lim_scroll_store::ScrollStore;
use lim_ui_core::NodeId;

use crate::AppInteraction;
use crate::sink::{
    A11yTreeAccess, EngineAccess, InteractionError, InteractionIntent, InteractionSink,
    PointerDetail, PressEndReason, SelectionGestureEvent, SelectionGestureKind,
};

/// Result of a single [`AppInteraction::step`] tick.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InteractionStepResult {
    /// Whether any scroll controller in [`ScrollStore`] is actively animating.
    pub scroll_active: bool,
    /// Whether any interaction timer (long-press, IME session, auto-scroll) requires continued
    /// stepping.
    pub timers_active: bool,
    /// Suggested seconds until the next interaction timer deadline (`Some(0.0)` for continuous
    /// vsync animations/scroll/long-press/auto-scroll, `Some(rem)` for collapsed caret blink,
    /// `None` when idle or when IME is open without a blinking caret).
    pub next_wakeup_secs: Option<f32>,
}

impl InteractionStepResult {
    /// Returns `true` if either scroll physics or interaction timers want another frame.
    #[inline]
    #[must_use]
    pub const fn wants_next_frame(self) -> bool {
        self.scroll_active || self.timers_active
    }
}

impl AppInteraction {
    /// Advances pure-Rust scroll physics, local pointer slot synchronization, hover/sequence
    /// topology revalidation, gesture long-press deadlines, directed edge auto-scroll, focus ring
    /// tracking, and collapsed caret blink toggling.
    ///
    /// During ordinary scrolling and inertial flings, this executes **100% in Rust with zero
    /// [`InteractionSink`] callbacks**.
    pub fn step<E, A, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        sink: &mut S,
        dt_secs: f32,
    ) -> Result<InteractionStepResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        A: A11yTreeAccess,
        S: InteractionSink,
    {
        let clamped_dt = if dt_secs.is_finite() && dt_secs >= 0.0 {
            dt_secs.min(0.1)
        } else {
            0.0
        };

        let mut scroll_err: Option<String> = None;
        let mut scroll_active = false;
        engine
            .with_engine(|eng| {
                match scrolls.borrow_mut().step_all(eng, clamped_dt) {
                    Ok(active) => scroll_active = active,
                    Err(e) => scroll_err = Some(format!("lim-scroll step_all: {e}")),
                }
                Ok(())
            })
            .map_err(InteractionError::Sink)?;
        if let Some(msg) = scroll_err {
            return Err(InteractionError::Plugin(msg));
        }

        if scroll_active && self.focus_ring_visible {
            self.refresh_focus_ring(engine, a11y);
        }

        // Re-project per-node local pointer slots when spatial geometry changed (e.g. stationary
        // finger on an elastically scaling glass node or scrolling viewport). Zero work when no
        // local slots are registered or when `spatial_version` is unchanged.
        self.sync_local_pointer_slots_if_spatial_changed(engine);

        // Reconcile stationary hover targets and lost active sequences when `spatial_version`
        // changed (e.g. scroll or modal transition under a stationary mouse cursor).
        self.reconcile_topology_if_needed(engine, scrolls, sink)?;

        // Monotonically advance the gesture clock so long-press deadlines fire deterministically
        // even between pointer samples.
        let dt_ns = (f64::from(clamped_dt) * 1_000_000_000.0) as u64;
        self.gesture_clock_ns = self.gesture_clock_ns.saturating_add(dt_ns);

        if self.text_touch_long_press.is_pending() {
            let mut lp_events = self
                .text_touch_long_press
                .tick(self.gesture_clock_ns, &mut self.gesture_arena);
            let mut cancel_tap_drag = false;
            for outcome in self.gesture_arena.take_outcomes() {
                lp_events.extend(self.text_touch_long_press.on_arena_outcome(outcome));
                for td_ev in self.text_touch_tap_drag.on_arena_outcome(outcome) {
                    if matches!(td_ev, TapAndDragEvent::Cancel { .. }) {
                        cancel_tap_drag = true;
                    }
                }
                let _ = self.drag_recognizer.on_arena_outcome(outcome);
            }
            if let Some((active_gptr, target_nid, dev_kind)) = self.active_text_gesture {
                let shift = self.is_shift_pressed();
                let owner_pos = self
                    .active_pointers
                    .iter()
                    .find_map(|(&pid, ap)| {
                        let gptr = PointerId(if pid != 0 { pid as u32 } else { 1 });
                        (gptr == active_gptr && ap.text_target == Some(target_nid))
                            .then_some(ap.last_pos)
                    })
                    .unwrap_or(self.last_pointer_logical);

                let lp_started = lp_events
                    .iter()
                    .any(|ev| matches!(ev, LongPressEvent::Start { .. }));
                if lp_started {
                    let mut release_scroll: Option<(u32, u64)> = None;
                    for (&pid, ap) in &mut self.active_pointers {
                        let ap_gptr = PointerId(if pid != 0 { pid as u32 } else { 1 });
                        if ap_gptr == active_gptr && ap.text_target == Some(target_nid) {
                            ap.long_press_won = true;
                            if let Some(sid) = ap.scroll_id.take() {
                                release_scroll = Some((sid, pid));
                            }
                            break;
                        }
                    }
                    if let Some((sid, pid)) = release_scroll
                        && self.scroll_owners.get(&sid) == Some(&pid)
                    {
                        self.scroll_owners.remove(&sid);
                    }
                }
                if cancel_tap_drag {
                    let local_pos = self.map_viewport_to_local(engine, target_nid, owner_pos);
                    let _ = sink.dispatch(InteractionIntent::SelectionGesture(
                        SelectionGestureEvent {
                            target: target_nid,
                            kind: SelectionGestureKind::Cancel,
                            device: dev_kind,
                            viewport_pos: owner_pos,
                            local_pos,
                            delta: [0.0, 0.0],
                            tap_count: 1,
                            shift,
                        },
                    ));
                }
                for ev in lp_events {
                    let _ = self.forward_long_press_event(
                        engine, sink, target_nid, dev_kind, shift, owner_pos, ev,
                    );
                }
            }
        }

        // General-purpose widget long-press timer (armed ONLY when a LONG_PRESS-capable node was
        // pressed).
        if self.widget_long_press.is_pending() {
            let mut lp_events = self
                .widget_long_press
                .tick(self.gesture_clock_ns, &mut self.gesture_arena);
            for outcome in self.gesture_arena.take_outcomes() {
                lp_events.extend(self.widget_long_press.on_arena_outcome(outcome));
                let _ = self.drag_recognizer.on_arena_outcome(outcome);
            }
            if let Some((_, pid, target_nid, dev_kind)) = self.active_widget_long_press
                && let Some(start_pos) = lp_events.iter().find_map(|ev| match ev {
                    LongPressEvent::Start { position, .. } => Some(*position),
                    _ => None,
                })
            {
                struct ReleasePressInfo {
                    path: Vec<NodeId>,
                    target: Option<NodeId>,
                    down_hit: Option<lim_input_router::HitTestResult>,
                    down_pos: [f32; 2],
                    secondary: bool,
                }
                let shift = self.is_shift_pressed();
                let mut release_scroll: Option<u32> = None;
                let mut release_press: Option<ReleasePressInfo> = None;
                let mut down_pos = start_pos;
                let mut down_hit = None;
                let mut secondary = false;

                if let Some(ap) = self.active_pointers.get_mut(&pid) {
                    ap.long_press_won = true;
                    ap.press_move_enabled = false;
                    down_pos = ap.down_pos;
                    down_hit = ap.down_hit.clone();
                    secondary = ap.secondary;
                    if let Some(sid) = ap.scroll_id.take() {
                        release_scroll = Some(sid);
                    }
                    if std::mem::take(&mut ap.pressed_interactive) {
                        release_press = Some(ReleasePressInfo {
                            path: ap.down_visual_path.clone(),
                            target: ap.press_target,
                            down_hit: ap.down_hit.clone(),
                            down_pos: ap.down_pos,
                            secondary: ap.secondary,
                        });
                    }
                }
                if let Some(sid) = release_scroll
                    && self.scroll_owners.get(&sid) == Some(&pid)
                {
                    self.scroll_owners.remove(&sid);
                }

                self.active_widget_long_press = None;
                self.widget_long_press.reset();

                if let Some(rp) = release_press {
                    let local_target = rp.target.or_else(|| rp.path.first().copied());
                    let press_local = local_target.and_then(|nid| {
                        self.map_in_down_hit_or_live(engine, rp.down_hit.as_ref(), nid, start_pos)
                    });
                    let press_detail = PointerDetail {
                        pointer_id: pid,
                        kind: dev_kind,
                        phase: PointerPhase::Cancel,
                        viewport_pos: start_pos,
                        down_pos: Some(rp.down_pos),
                        local_pos: press_local,
                        timestamp_ns: self.gesture_clock_ns,
                        shift,
                        secondary: rp.secondary,
                    };
                    sink.dispatch(InteractionIntent::Press {
                        visual_path: &rp.path,
                        target: rp.target,
                        pressed: false,
                        pointer_id: pid,
                        pointer: Some(press_detail),
                        reason: PressEndReason::Cancel,
                    })
                    .map_err(InteractionError::Sink)?;
                }

                let local_pos =
                    self.map_in_down_hit_or_live(engine, down_hit.as_ref(), target_nid, start_pos);
                let lp_detail = PointerDetail {
                    pointer_id: pid,
                    kind: dev_kind,
                    phase: PointerPhase::Move,
                    viewport_pos: start_pos,
                    down_pos: Some(down_pos),
                    local_pos,
                    timestamp_ns: self.gesture_clock_ns,
                    shift,
                    secondary,
                };
                sink.dispatch(InteractionIntent::LongPress {
                    target: target_nid,
                    pointer: lp_detail,
                })
                .map_err(InteractionError::Sink)?;
            } else if !self.widget_long_press.is_pending() {
                self.active_widget_long_press = None;
            }
        }

        // Directed edge auto-scroll tick for the single active dragging text input.
        let auto_scroll = self.registry.borrow().auto_scroll();
        if let Some((target, velocity)) = auto_scroll
            && clamped_dt > 0.0
        {
            let delta_px = velocity * clamped_dt;
            sink.dispatch(InteractionIntent::AutoScrollTick {
                target,
                delta_px,
                dt_secs: clamped_dt,
            })
            .map_err(InteractionError::Sink)?;
        }

        // Honor any external caret blink reset requests (e.g. openIme/syncIme/closeIme).
        if self.registry.borrow_mut().take_caret_blink_dirty() {
            self.reset_caret_blink();
        }

        // Lightweight presentation caret-blink clock: notifies sink ONLY when visibility flips.
        let (ime_open, should_blink) = {
            let io = host_io.borrow();
            let open = io.is_ime_open();
            let blink = open
                && !io.ime_session().has_marked_text()
                && io
                    .ime_session()
                    .state()
                    .is_some_and(|st| st.selection.is_none_or(|sel| sel.is_collapsed()));
            (open, blink)
        };
        let period = self.config.caret_blink_period_secs.max(0.05);
        if should_blink {
            self.caret_blink_elapsed += clamped_dt;
            if self.caret_blink_elapsed >= period {
                let prev_visible = self.caret_blink_visible;
                while self.caret_blink_elapsed >= period {
                    self.caret_blink_elapsed -= period;
                    self.caret_blink_visible = !self.caret_blink_visible;
                }
                if self.caret_blink_visible != prev_visible {
                    sink.dispatch(InteractionIntent::CaretBlink {
                        visible: self.caret_blink_visible,
                    })
                    .map_err(InteractionError::Sink)?;
                }
            }
        } else {
            self.caret_blink_elapsed = 0.0;
            if !self.caret_blink_visible {
                self.caret_blink_visible = true;
                if ime_open {
                    sink.dispatch(InteractionIntent::CaretBlink { visible: true })
                        .map_err(InteractionError::Sink)?;
                }
            }
        }

        let lp_pending =
            self.text_touch_long_press.is_pending() || self.widget_long_press.is_pending();
        let auto_scrolling = self.registry.borrow().auto_scroll().is_some();
        let timers_active = lp_pending || ime_open || auto_scrolling;
        let next_wakeup_secs = if scroll_active || lp_pending || auto_scrolling {
            Some(0.0)
        } else if should_blink {
            Some((period - self.caret_blink_elapsed).max(0.0))
        } else {
            None
        };

        Ok(InteractionStepResult {
            scroll_active,
            timers_active,
            next_wakeup_secs,
        })
    }

    fn reconcile_topology_if_needed<E, S>(
        &mut self,
        engine: &E,
        scrolls: &Rc<RefCell<ScrollStore>>,
        sink: &mut S,
    ) -> Result<(), InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        S: InteractionSink,
    {
        if self.active_hover_pointer.is_none() && self.active_pointers.is_empty() {
            return Ok(());
        }

        let mut cancelled_rpids: Vec<u32> = Vec::new();
        let mut hover_changed = false;
        let mut new_hover_path: Vec<NodeId> = Vec::new();
        let hover_info = self.active_hover_pointer;

        let _ = engine.with_engine(|eng| {
            let Ok(snap) = eng.spatial_snapshot(self.viewport) else {
                return Ok(());
            };
            if !self.input_router.needs_revalidation(&snap) {
                return Ok(());
            }
            if let Ok(events) = self.input_router.reconcile(&snap) {
                for ev in events {
                    match ev {
                        TopologyEvent::PointerCancel { pointer_id, .. } => {
                            if !cancelled_rpids.contains(&pointer_id) {
                                cancelled_rpids.push(pointer_id);
                            }
                        }
                        TopologyEvent::PointerEnter { pointer_id, .. }
                        | TopologyEvent::PointerLeave { pointer_id, .. } => {
                            if hover_info.is_some_and(|(rpid, _, _)| rpid == pointer_id) {
                                hover_changed = true;
                            }
                        }
                        TopologyEvent::Blur { .. } | TopologyEvent::Focus { .. } => {}
                    }
                }
                if hover_changed && let Some((hover_rpid, _, _)) = hover_info {
                    let path = self.input_router.hovered_path(self.viewport, hover_rpid);
                    new_hover_path.extend(path.iter().rev().copied());
                }
            }
            Ok(())
        });

        let shift = self.is_shift_pressed();
        for rpid in cancelled_rpids {
            let matching_pids: Vec<u64> = self
                .active_pointers
                .keys()
                .copied()
                .filter(|&pid| {
                    let ap_rpid = if pid != 0 { pid as u32 } else { 1 };
                    ap_rpid == rpid
                })
                .collect();
            for pid in matching_pids {
                self.mark_pointer_cancelled_by_router(
                    engine,
                    scrolls,
                    sink,
                    pid,
                    self.gesture_clock_ns,
                    shift,
                );
            }
        }

        if hover_changed && let Some((_, hover_pid, hover_kind)) = hover_info {
            let top_node = new_hover_path.first().copied();
            self.dispatch_hover_if_changed(
                engine,
                sink,
                hover_pid,
                hover_kind,
                self.last_pointer_logical,
                self.gesture_clock_ns,
                shift,
                top_node,
                &new_hover_path,
            )?;
        }

        Ok(())
    }

    /// Returns `true` if any interaction timer currently requires continuous frame ticks.
    #[must_use]
    pub fn wants_continuous_tick(&self, host_io: &Rc<RefCell<HostIo>>) -> bool {
        self.text_touch_long_press.is_pending()
            || self.widget_long_press.is_pending()
            || host_io.borrow().is_ime_open()
            || self.registry.borrow().auto_scroll().is_some()
    }
}
