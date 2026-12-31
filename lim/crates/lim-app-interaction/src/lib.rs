//! Optional, VM-agnostic standard application interaction coordinator for LIM.
//!
//! Combines `lim-input-router`, `lim-gestures`, `lim-scroll-store`, `lim-a11y`, `lim-input`,
//! and `lim-host` into a single reusable per-view state machine (`AppInteraction`) so applications
//! never duplicate pointer/scroll/text-selection arbitration, keyboard/IME coordination, or
//! accessibility focus management.
//!
//! Strictly adheres to `AGENTS.md`:
//! - `#![forbid(unsafe_code)]`
//! - Completely optional (`crates/lim-app-interaction`); games, canvases, or custom apps never
//!   pay for it when unselected.
//! - Zero script VM dependencies (QuickJS / Luau adapters sit above this crate).
//! - All atomic plugins, `lim-host`, and `lim-ui-core` have zero reverse dependency on this crate.

#![forbid(unsafe_code)]

mod a11y;
mod config;
mod ime_keys;
mod pointer;
mod registry;
mod step;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_a11y::accesskit::NodeId as AkNodeId;
use lim_gestures::{
    DragRecognizer, GestureArenaManager, LongPressRecognizer, PointerId, TapAndDragRecognizer,
};
use lim_input::{InputViewToken, KeyboardState, Modifiers, PointerKind, PointerNormalizer};
use lim_input_router::{HitTestResult, TopologyRouter};
use lim_ui_core::{NodeId, ViewportId};

pub use config::InteractionConfig;
pub use registry::InteractionRegistry;
pub use sink::{
    A11yTreeAccess, DragAxis, DragPhase, EngineAccess, InteractionError, InteractionIntent,
    InteractionSink, NodeInteractionCapabilities, PointerDetail, PointerObservationMask,
    PressEndReason, SelectionGestureEvent, SelectionGestureKind, TextEditCommand,
    pointer_kind_to_device_str, pointer_phase_to_str,
};
pub use step::InteractionStepResult;

mod sink;

#[derive(Debug, Clone)]
pub(crate) struct ActivePointer {
    pub(crate) press_seq: u64,
    pub(crate) kind: PointerKind,
    pub(crate) down_pos: [f32; 2],
    pub(crate) last_pos: [f32; 2],
    pub(crate) last_ts: u64,
    pub(crate) max_travel: f32,
    pub(crate) drag_won: bool,
    pub(crate) scroll_begun: bool,
    pub(crate) scroll_id: Option<u32>,
    pub(crate) drag_target: Option<NodeId>,
    pub(crate) last_drag_local_pos: Option<[f32; 2]>,
    pub(crate) text_target: Option<NodeId>,
    pub(crate) text_editable: bool,
    pub(crate) long_press_won: bool,
    #[allow(dead_code)]
    pub(crate) widget_long_press_target: Option<NodeId>,
    pub(crate) secondary: bool,
    pub(crate) pressed_interactive: bool,
    pub(crate) press_target: Option<NodeId>,
    pub(crate) press_move_enabled: bool,
    pub(crate) cancelled_by_router: bool,
    pub(crate) down_visual_path: Vec<NodeId>,
    pub(crate) down_hit: Option<HitTestResult>,
}

impl ActivePointer {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_text(
        press_seq: u64,
        kind: PointerKind,
        pos: [f32; 2],
        timestamp_ns: u64,
        target: NodeId,
        editable: bool,
        secondary: bool,
        scroll_id: Option<u32>,
        down_visual_path: Vec<NodeId>,
        down_hit: Option<HitTestResult>,
    ) -> Self {
        Self {
            press_seq,
            kind,
            down_pos: pos,
            last_pos: pos,
            last_ts: timestamp_ns,
            max_travel: 0.0,
            drag_won: secondary
                || (editable
                    || !matches!(
                        kind,
                        PointerKind::Touch | PointerKind::Stylus | PointerKind::InvertedStylus
                    )),
            scroll_begun: false,
            scroll_id,
            drag_target: None,
            last_drag_local_pos: None,
            text_target: Some(target),
            text_editable: editable,
            long_press_won: false,
            widget_long_press_target: None,
            secondary,
            pressed_interactive: false,
            press_target: None,
            press_move_enabled: false,
            cancelled_by_router: false,
            down_visual_path,
            down_hit,
        }
    }
}

/// Per-view pure-Rust interaction coordinator shared across native Rust, QuickJS, and Luau apps.
pub struct AppInteraction {
    pub(crate) viewport: ViewportId,
    pub(crate) view_token: InputViewToken,
    pub(crate) logical_size: [f32; 2],
    pub(crate) dpr: f32,
    pub(crate) config: InteractionConfig,
    pub(crate) registry: Rc<RefCell<InteractionRegistry>>,
    pub(crate) input_router: TopologyRouter,
    pub(crate) gesture_arena: GestureArenaManager,
    pub(crate) drag_recognizer: DragRecognizer,
    pub(crate) text_mouse_tap_drag: TapAndDragRecognizer,
    pub(crate) text_touch_tap_drag: TapAndDragRecognizer,
    pub(crate) text_touch_long_press: LongPressRecognizer,
    pub(crate) widget_long_press: LongPressRecognizer,
    pub(crate) gesture_clock_ns: u64,
    pub(crate) active_text_gesture: Option<(PointerId, NodeId, PointerKind)>,
    pub(crate) active_widget_long_press: Option<(PointerId, u64, NodeId, PointerKind)>,
    pub(crate) caret_blink_elapsed: f32,
    pub(crate) caret_blink_visible: bool,
    pub(crate) pointer_normalizer: PointerNormalizer,
    pub(crate) keyboard: KeyboardState,
    pub(crate) last_key_modifiers: Modifiers,
    pub(crate) focus_ring_visible: bool,
    pub(crate) focus_ring_target_ak: Option<AkNodeId>,
    pub(crate) hovered_node: Option<NodeId>,
    pub(crate) active_hover_pointer: Option<(u32, u64, PointerKind)>,
    pub(crate) last_pointer_logical: [f32; 2],
    pub(crate) last_pointer_ts_ns: Option<u64>,
    pub(crate) last_pointer_vel_gain: f32,
    pub(crate) last_local_slot_spatial_version: Option<u64>,
    pub(crate) primary_contact_id: Option<u64>,
    pub(crate) next_press_seq: u64,
    pub(crate) active_pointers: HashMap<u64, ActivePointer>,
    pub(crate) scroll_owners: HashMap<u32, u64>,
}

impl AppInteraction {
    /// Creates a new [`AppInteraction`] coordinator bound to `viewport`.
    pub fn new(
        viewport: ViewportId,
        logical_size: [f32; 2],
        dpr: f32,
        config: InteractionConfig,
    ) -> Result<Self, InteractionError<String>> {
        let safe_w = logical_size[0].max(1.0);
        let safe_h = logical_size[1].max(1.0);
        let safe_dpr = if dpr.is_finite() && dpr > 0.0 { dpr } else { 1.0 };

        let mut gesture_arena = GestureArenaManager::new();
        let drag_id = gesture_arena.register_recognizer();
        let drag_recognizer = DragRecognizer::new(drag_id, config.drag)
            .map_err(|e| InteractionError::Plugin(format!("DragRecognizer::new: {e}")))?;
        let mouse_id = gesture_arena.register_recognizer();
        let text_mouse_tap_drag = TapAndDragRecognizer::new(mouse_id, config.mouse_tap_drag)
            .map_err(|e| InteractionError::Plugin(format!("TapAndDragRecognizer(mouse): {e}")))?;
        let touch_td_id = gesture_arena.register_recognizer();
        let text_touch_tap_drag = TapAndDragRecognizer::new(touch_td_id, config.touch_tap_drag)
            .map_err(|e| InteractionError::Plugin(format!("TapAndDragRecognizer(touch): {e}")))?;
        let touch_lp_id = gesture_arena.register_recognizer();
        let text_touch_long_press =
            LongPressRecognizer::new(touch_lp_id, config.touch_long_press).map_err(|e| {
                InteractionError::Plugin(format!("LongPressRecognizer(touch): {e}"))
            })?;
        let widget_lp_id = gesture_arena.register_recognizer();
        let widget_long_press = LongPressRecognizer::new(widget_lp_id, config.widget_long_press)
            .map_err(|e| InteractionError::Plugin(format!("LongPressRecognizer(widget): {e}")))?;

        Ok(Self {
            viewport,
            view_token: InputViewToken::new(viewport.0, 1),
            logical_size: [safe_w, safe_h],
            dpr: safe_dpr,
            config,
            registry: Rc::new(RefCell::new(InteractionRegistry::new())),
            input_router: TopologyRouter::new(),
            gesture_arena,
            drag_recognizer,
            text_mouse_tap_drag,
            text_touch_tap_drag,
            text_touch_long_press,
            widget_long_press,
            gesture_clock_ns: 0,
            active_text_gesture: None,
            active_widget_long_press: None,
            caret_blink_elapsed: 0.0,
            caret_blink_visible: true,
            pointer_normalizer: PointerNormalizer::new(),
            keyboard: KeyboardState::new(),
            last_key_modifiers: Modifiers::empty(),
            focus_ring_visible: false,
            focus_ring_target_ak: None,
            hovered_node: None,
            active_hover_pointer: None,
            last_pointer_logical: [safe_w * 0.5, safe_h * 0.5],
            last_pointer_ts_ns: None,
            last_pointer_vel_gain: 0.25,
            last_local_slot_spatial_version: None,
            primary_contact_id: None,
            next_press_seq: 1,
            active_pointers: HashMap::new(),
            scroll_owners: HashMap::new(),
        })
    }

    /// Shared handle to the per-view [`InteractionRegistry`].
    #[inline]
    #[must_use]
    pub fn registry(&self) -> &Rc<RefCell<InteractionRegistry>> {
        &self.registry
    }

    /// Returns the number of currently active pointer contacts tracked by this controller.
    #[inline]
    #[must_use]
    pub fn active_pointer_count(&self) -> usize {
        self.active_pointers.len()
    }

    /// Read-only access to the active [`InteractionConfig`].
    #[inline]
    #[must_use]
    pub fn config(&self) -> &InteractionConfig {
        &self.config
    }

    /// Updates logical viewport dimensions and DPR after resize.
    pub fn set_viewport_metrics(&mut self, logical_size: [f32; 2], dpr: f32) {
        self.logical_size = [logical_size[0].max(1.0), logical_size[1].max(1.0)];
        self.dpr = if dpr.is_finite() && dpr > 0.0 { dpr } else { 1.0 };
    }

    /// Updates the [`InputViewToken`] used for pointer normalization.
    #[inline]
    pub fn set_view_token(&mut self, token: InputViewToken) {
        self.view_token = token;
    }

    /// Returns the active [`InputViewToken`].
    #[inline]
    #[must_use]
    pub const fn view_token(&self) -> InputViewToken {
        self.view_token
    }

    /// Read-only access to the host [`KeyboardState`].
    #[inline]
    #[must_use]
    pub fn keyboard(&self) -> &KeyboardState {
        &self.keyboard
    }

    /// Mutable access to the host [`KeyboardState`].
    #[inline]
    pub fn keyboard_mut(&mut self) -> &mut KeyboardState {
        &mut self.keyboard
    }

    /// Mutable access to the stateful [`PointerNormalizer`].
    #[inline]
    pub fn pointer_normalizer_mut(&mut self) -> &mut PointerNormalizer {
        &mut self.pointer_normalizer
    }

    /// Resets the presentation caret blink clock back to visible.
    #[inline]
    pub fn reset_caret_blink(&mut self) {
        self.caret_blink_elapsed = 0.0;
        self.caret_blink_visible = true;
    }

    /// Clears transient interaction state on app unmount.
    pub fn reset_on_unmount(&mut self) {
        self.focus_ring_visible = false;
        self.focus_ring_target_ak = None;
        self.active_text_gesture = None;
        self.active_widget_long_press = None;
        self.widget_long_press.reset();
        self.text_touch_long_press.reset();
        self.hovered_node = None;
        self.active_hover_pointer = None;
        self.last_pointer_ts_ns = None;
        self.last_pointer_vel_gain = 0.25;
        self.last_local_slot_spatial_version = None;
        self.primary_contact_id = None;
        self.active_pointers.clear();
        self.scroll_owners.clear();
        self.registry.borrow_mut().clear();
    }

    /// Notifies the internal `TopologyRouter` and [`InteractionRegistry`] that `removed` nodes
    /// were removed from the UI tree so active pointer sequences targeting removed nodes
    /// transition cleanly to cancelled and stale capability/slot entries are pruned.
    pub fn on_nodes_removed(&mut self, removed: &[NodeId]) {
        if removed.is_empty() {
            return;
        }
        self.registry.borrow_mut().prune_removed_nodes(removed);
        if let Some((_, _, lp_target, _)) = self.active_widget_long_press
            && removed.contains(&lp_target)
        {
            self.active_widget_long_press = None;
            self.widget_long_press.reset();
        }
        if let Some(hov) = self.hovered_node
            && removed.contains(&hov)
        {
            self.hovered_node = None;
        }
        let events = self.input_router.on_nodes_removed(removed);
        for ev in events {
            if let lim_input_router::TopologyEvent::PointerCancel { pointer_id, .. } = ev {
                for (&pid, ap) in &mut self.active_pointers {
                    let rpid = if pid != 0 { pid as u32 } else { 1 };
                    if rpid == pointer_id {
                        ap.cancelled_by_router = true;
                    }
                }
            }
        }
    }

    #[inline]
    pub(crate) fn is_shift_pressed(&self) -> bool {
        self.last_key_modifiers.shift() || self.keyboard.modifiers().shift()
    }
}

#[cfg(test)]
mod tests {
    use lim_a11y::A11yTree;
    use lim_host::HostIo;
    use lim_input::{
        ImeAction, ImeConfig, ImeKind, ImeState, PointerEvent, PointerKind, PointerPhase,
        PointerSignal,
    };
    use lim_scroll::{OverscrollBehavior, ScrollAxes, ScrollConfig, ScrollPhysics};
    use lim_scroll_store::ScrollStore;
    use lim_ui_core::{
        HitMode, NodeShape, Prop, Reactive, UiEngine, VisualSpec, skia_safe as sk, taffy,
    };

    use super::*;

    #[derive(Debug, Clone)]
    struct RecordedClick {
        visual_path: Vec<NodeId>,
        target: Option<NodeId>,
        pointer: Option<PointerDetail>,
    }

    #[derive(Debug, Clone)]
    struct RecordedPress {
        visual_path: Vec<NodeId>,
        target: Option<NodeId>,
        pressed: bool,
        pointer_id: u64,
        pointer: Option<PointerDetail>,
        reason: PressEndReason,
    }

    #[derive(Debug, Clone)]
    struct RecordedDrag {
        target: NodeId,
        phase: DragPhase,
        pointer: PointerDetail,
    }

    #[derive(Default)]
    struct RecordingSink {
        clicks: Vec<RecordedClick>,
        presses: Vec<RecordedPress>,
        press_moves: Vec<(NodeId, PointerDetail)>,
        long_presses: Vec<(NodeId, PointerDetail)>,
        drags: Vec<RecordedDrag>,
        hovers: Vec<(Vec<NodeId>, Option<PointerDetail>)>,
        passive_pointers: Vec<(PointerDetail, f32, bool)>,
        selection_events: Vec<SelectionGestureEvent>,
        caret_blinks: Vec<bool>,
        /// Strict counter incremented on EVERY single `dispatch` call (zero blind spots!).
        all_calls: usize,
    }

    impl InteractionSink for RecordingSink {
        type Error = lim_ui_core::EngineError;

        fn dispatch(&mut self, intent: InteractionIntent<'_>) -> Result<bool, Self::Error> {
            self.all_calls += 1;
            match intent {
                InteractionIntent::Click {
                    visual_path,
                    target,
                    pointer,
                } => {
                    self.clicks.push(RecordedClick {
                        visual_path: visual_path.to_vec(),
                        target,
                        pointer,
                    });
                }
                InteractionIntent::Press {
                    visual_path,
                    target,
                    pressed,
                    pointer_id,
                    pointer,
                    reason,
                } => {
                    self.presses.push(RecordedPress {
                        visual_path: visual_path.to_vec(),
                        target,
                        pressed,
                        pointer_id,
                        pointer,
                        reason,
                    });
                }
                InteractionIntent::PressMove { target, pointer } => {
                    self.press_moves.push((target, pointer));
                }
                InteractionIntent::LongPress { target, pointer } => {
                    self.long_presses.push((target, pointer));
                }
                InteractionIntent::Drag {
                    target,
                    phase,
                    pointer,
                } => {
                    self.drags.push(RecordedDrag {
                        target,
                        phase,
                        pointer,
                    });
                }
                InteractionIntent::Hover {
                    visual_path,
                    pointer,
                } => {
                    self.hovers.push((visual_path.to_vec(), pointer));
                }
                InteractionIntent::Pointer {
                    detail,
                    dt_secs,
                    pressed,
                } => {
                    self.passive_pointers.push((detail, dt_secs, pressed));
                }
                InteractionIntent::SelectionGesture(ev) => {
                    self.selection_events.push(ev);
                }
                InteractionIntent::CaretBlink { visible } => {
                    self.caret_blinks.push(visible);
                }
                _ => {}
            }
            Ok(true)
        }
    }

    fn make_pointer(
        view: InputViewToken,
        pointer: u64,
        kind: PointerKind,
        phase: PointerPhase,
        pos: [f32; 2],
        ts: u64,
    ) -> PointerEvent {
        PointerEvent {
            view,
            timestamp_ns: ts,
            device: 1,
            contact: pointer,
            pointer,
            kind,
            phase,
            position: [f64::from(pos[0]), f64::from(pos[1])],
            delta: [0.0, 0.0],
            buttons: if matches!(phase, PointerPhase::Down | PointerPhase::Move) {
                1
            } else {
                0
            },
            pressure: None,
            tilt: None,
            orientation: None,
            radius: None,
            signal: PointerSignal::None,
            pan_zoom: None,
            synthesized: false,
        }
    }

    fn setup_box_node(
        engine: &mut UiEngine,
        vp: ViewportId,
        parent: NodeId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) -> NodeId {
        let style = taffy::Style {
            position: taffy::Position::Absolute,
            inset: taffy::Rect {
                left: taffy::LengthPercentageAuto::length(x),
                top: taffy::LengthPercentageAuto::length(y),
                right: taffy::LengthPercentageAuto::auto(),
                bottom: taffy::LengthPercentageAuto::auto(),
            },
            size: taffy::Size {
                width: taffy::Dimension::length(w),
                height: taffy::Dimension::length(h),
            },
            ..Default::default()
        };
        let node = engine
            .create_node(
                vp,
                style,
                VisualSpec {
                    shape: Reactive::Static(NodeShape::Rect(sk::Rect::from_wh(w, h))),
                    hit: HitMode::Auto,
                    ..Default::default()
                },
            )
            .expect("node");
        engine.append_child(parent, node).expect("append");
        node
    }

    fn setup_viewport(w: f32, h: f32) -> (ViewportId, RefCell<UiEngine>, NodeId) {
        let vp = ViewportId(0);
        let engine = RefCell::new(UiEngine::new());
        let root = {
            let mut eng = engine.borrow_mut();
            eng.create_viewport(
                vp,
                sk::Size::new(w, h),
                1.0,
                taffy::Style {
                    size: taffy::Size {
                        width: taffy::Dimension::length(w),
                        height: taffy::Dimension::length(h),
                    },
                    ..Default::default()
                },
            )
            .expect("vp")
        };
        (vp, engine, root)
    }

    #[test]
    fn clean_tap_without_move_carries_exact_viewport_and_owner_local_coords() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (button, label) = {
            let mut eng = engine.borrow_mut();
            let btn = setup_box_node(&mut eng, vp, root, 100.0, 200.0, 200.0, 60.0);
            let lbl = setup_box_node(&mut eng, vp, btn, 20.0, 10.0, 160.0, 40.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (btn, lbl)
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        interaction.registry().borrow_mut().set_node_capabilities(
            button,
            NodeInteractionCapabilities::CLICK.union(NodeInteractionCapabilities::PRESS),
        );

        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let mut sink = RecordingSink::default();

        // Tap right side of child label at (260, 235) with ZERO Move samples!
        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [260.0, 235.0],
            10_000_000,
        );
        let up = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Up,
            [260.0, 235.0],
            30_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up)
            .expect("up");

        assert_eq!(sink.presses.len(), 2);
        assert!(sink.presses[0].pressed);
        assert_eq!(sink.presses[0].target, Some(button));
        assert_eq!(sink.presses[0].reason, PressEndReason::Down);
        assert_eq!(sink.presses[0].pointer.unwrap().viewport_pos, [260.0, 235.0]);
        assert_eq!(
            sink.presses[0].pointer.unwrap().local_pos,
            Some([160.0, 35.0]),
            "local_pos must map to handler-owning button, NOT child label"
        );

        assert!(!sink.presses[1].pressed);
        assert_eq!(sink.presses[1].target, Some(button));
        assert_eq!(sink.presses[1].reason, PressEndReason::Up);
        assert_eq!(sink.presses[1].visual_path[0], label);

        assert_eq!(sink.clicks.len(), 1);
        assert_eq!(sink.clicks[0].visual_path[0], label);
        assert_eq!(sink.clicks[0].target, Some(button));
        assert_eq!(sink.presses[0].pointer_id, 1);
        let click_ptr = sink.clicks[0].pointer.expect("pointer click detail");
        assert_eq!(click_ptr.viewport_pos, [260.0, 235.0]);
        assert_eq!(click_ptr.down_pos, Some([260.0, 235.0]));
        assert_eq!(click_ptr.local_pos, Some([160.0, 35.0]));
        assert_eq!(click_ptr.device_str(), "touch");

        // Second clean tap on opposite edge at (125, 225) without any Move.
        let down2 = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Down,
            [125.0, 225.0],
            100_000_000,
        );
        let up2 = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Up,
            [125.0, 225.0],
            120_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down2)
            .expect("down2");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up2)
            .expect("up2");

        assert_eq!(sink.clicks.len(), 2);
        let p2 = sink.clicks[1].pointer.expect("click2");
        assert_eq!(p2.viewport_pos, [125.0, 225.0]);
        assert_eq!(p2.local_pos, Some([25.0, 25.0]));
    }

    #[test]
    fn press_move_coexists_with_click_and_uses_down_captured_space() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (button, mat_slot) = {
            let mut eng = engine.borrow_mut();
            let slot = eng.create_slot(*sk::Matrix::i());
            let btn = eng
                .create_node(
                    vp,
                    taffy::Style {
                        position: taffy::Position::Absolute,
                        inset: taffy::Rect {
                            left: taffy::LengthPercentageAuto::length(100.0),
                            top: taffy::LengthPercentageAuto::length(200.0),
                            right: taffy::LengthPercentageAuto::auto(),
                            bottom: taffy::LengthPercentageAuto::auto(),
                        },
                        size: taffy::Size {
                            width: taffy::Dimension::length(200.0),
                            height: taffy::Dimension::length(60.0),
                        },
                        ..Default::default()
                    },
                    VisualSpec {
                        shape: Reactive::Static(NodeShape::Rect(sk::Rect::from_wh(200.0, 60.0))),
                        transform: Prop::Slot(slot),
                        hit: HitMode::Auto,
                        ..Default::default()
                    },
                )
                .expect("btn");
            eng.append_child(root, btn).expect("append");
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (btn, slot)
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        interaction.registry().borrow_mut().set_node_capabilities(
            button,
            NodeInteractionCapabilities::CLICK
                .union(NodeInteractionCapabilities::PRESS)
                .union(NodeInteractionCapabilities::PRESS_MOVE),
        );

        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let mut sink = RecordingSink::default();

        // Press at (200, 230) -> local (100, 30).
        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [200.0, 230.0],
            10_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");

        // Button elastically scales down to 0.5x around (0, 0) while pressed!
        {
            let mut eng = engine.borrow_mut();
            eng.set_slot(mat_slot, sk::Matrix::scale((0.5, 0.5)))
                .expect("scale");
            eng.prepare_frame(vp).expect("frame").abort_frame();
        }

        // Small Move within slop: (204, 232) -> Down-captured local is (104, 32), NOT doubled by 0.5x!
        let mv = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Move,
            [204.0, 232.0],
            26_000_000,
        );
        let up = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Up,
            [204.0, 232.0],
            42_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &mv)
            .expect("move");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up)
            .expect("up");

        assert_eq!(sink.press_moves.len(), 1);
        assert_eq!(sink.press_moves[0].0, button);
        assert_eq!(sink.press_moves[0].1.local_pos, Some([104.0, 32.0]));
        assert_eq!(sink.clicks.len(), 1, "PressMove within slop must still fire Click");
        assert_eq!(
            sink.clicks[0].pointer.unwrap().local_pos,
            Some([104.0, 32.0])
        );
    }

    #[test]
    fn press_in_scroll_opt_in_releases_on_scroll_takeover_while_default_stays_zero_callback() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (scroll_node, card_plain, card_optin, scroll_slot) = {
            let mut eng = engine.borrow_mut();
            let sc = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 400.0, 600.0);
            let plain = setup_box_node(&mut eng, vp, sc, 0.0, 0.0, 400.0, 250.0);
            let optin = setup_box_node(&mut eng, vp, sc, 0.0, 300.0, 400.0, 250.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            let slot = eng.create_slot([0.0f32, 0.0]);
            (sc, plain, optin, slot)
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        {
            let mut reg = interaction.registry().borrow_mut();
            reg.set_node_capabilities(
                card_plain,
                NodeInteractionCapabilities::CLICK.union(NodeInteractionCapabilities::PRESS),
            );
            reg.set_node_capabilities(
                card_optin,
                NodeInteractionCapabilities::CLICK
                    .union(NodeInteractionCapabilities::PRESS)
                    .union(NodeInteractionCapabilities::PRESS_IN_SCROLL),
            );
        }

        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        {
            let mut eng = engine.borrow_mut();
            let sid = scrolls
                .borrow_mut()
                .create(
                    &mut eng,
                    scroll_slot,
                    ScrollConfig {
                        axes: ScrollAxes::Vertical,
                        overscroll: OverscrollBehavior::Clamp,
                        physics: ScrollPhysics::Inertia {
                            deceleration: 3.5,
                            min_velocity: 10.0,
                        },
                    },
                    Some(scroll_node),
                    false,
                    None,
                )
                .expect("scroll");
            scrolls
                .borrow_mut()
                .set_bounds(sid, &mut eng, [400.0, 600.0], [400.0, 2400.0])
                .expect("bounds");
        }

        // 1. Plain card inside scroll: touch Down + pre-slop small moves + drag + Up + fling = 0 callbacks!
        let mut sink = RecordingSink::default();
        for (idx, (phase, y)) in [
            (PointerPhase::Down, 120.0),
            (PointerPhase::Move, 117.0), // pre-slop!
            (PointerPhase::Move, 114.0), // pre-slop!
            (PointerPhase::Move, 90.0),
            (PointerPhase::Move, 40.0),
            (PointerPhase::Up, 40.0),
        ]
        .into_iter()
        .enumerate()
        {
            let ev = make_pointer(
                interaction.view_token(),
                1,
                PointerKind::Touch,
                phase,
                [200.0, y],
                1_000_000 + (idx as u64) * 16_000_000,
            );
            interaction
                .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &ev)
                .expect("plain scroll ev");
        }
        let step_res = interaction
            .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 1.0 / 60.0)
            .expect("step");
        assert!(step_res.scroll_active);
        assert_eq!(
            sink.all_calls, 0,
            "default card inside scroll must incur ZERO sink callbacks even during pre-slop moves"
        );

        // 2. Opt-in PRESS_IN_SCROLL card: fires Press(Down), then releases with PressEndReason::Scroll!
        let down = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Down,
            [200.0, 420.0],
            200_000_000,
        );
        let mv = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Move,
            [200.0, 380.0],
            216_000_000,
        );
        let up = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Up,
            [200.0, 380.0],
            232_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("optin down");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &mv)
            .expect("optin move");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up)
            .expect("optin up");

        assert_eq!(sink.presses.len(), 2);
        assert!(sink.presses[0].pressed);
        assert_eq!(sink.presses[0].reason, PressEndReason::Down);
        assert!(!sink.presses[1].pressed);
        assert_eq!(sink.presses[1].reason, PressEndReason::Scroll);
        assert!(sink.clicks.is_empty(), "scroll takeover must suppress Click");
    }

    #[test]
    fn passive_observation_is_strictly_gated_and_cancel_never_fabricates_zero_coords() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (ptr_slot, local_slot, button) = {
            let mut eng = engine.borrow_mut();
            let btn = setup_box_node(&mut eng, vp, root, 100.0, 200.0, 200.0, 60.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (
                eng.create_slot([0.0f32; 4]),
                eng.create_slot([0.0f32; 4]),
                btn,
            )
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        {
            let mut reg = interaction.registry().borrow_mut();
            reg.set_pointer_slot(Some(ptr_slot));
            reg.register_local_pointer_slot(button, local_slot);
            reg.set_node_capabilities(button, NodeInteractionCapabilities::DRAG);
        }

        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let mut sink = RecordingSink::default();

        // With PointerObservationMask::NONE, passive_pointers stays empty while slots update!
        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [150.0, 230.0],
            10_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");
        assert!(sink.passive_pointers.is_empty());
        {
            let eng = engine.borrow();
            let vp_val = *eng.get_slot(ptr_slot).unwrap();
            let loc_val = *eng.get_slot(local_slot).unwrap();
            assert_eq!([vp_val[0], vp_val[1], vp_val[3]], [150.0, 230.0, 1.0]);
            assert_eq!([loc_val[0], loc_val[1], loc_val[3]], [50.0, 30.0, 1.0]);
        }

        // Now subscribe CONTACT only, move to (180, 240), then OS Cancel with bogus (0, 0)!
        interaction
            .registry()
            .borrow_mut()
            .set_pointer_observation_mask(PointerObservationMask::CONTACT);
        let mv = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Move,
            [180.0, 240.0],
            26_000_000,
        );
        let cancel = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Cancel,
            [0.0, 0.0],
            42_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &mv)
            .expect("mv");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &cancel)
            .expect("cancel");

        // Move was NOT subscribed (only CONTACT) -> only 1 passive event (Cancel), preserving [180, 240]!
        assert_eq!(sink.passive_pointers.len(), 1);
        assert_eq!(sink.passive_pointers[0].0.phase, PointerPhase::Cancel);
        assert_eq!(sink.passive_pointers[0].0.viewport_pos, [180.0, 240.0]);
        assert!(!sink.passive_pointers[0].2);

        // Drag Cancel must preserve last real local coords [80, 40], NEVER [0, 0]!
        let drag_cancel = sink.drags.last().expect("drag cancel");
        assert_eq!(drag_cancel.target, button);
        assert_eq!(drag_cancel.phase, DragPhase::Cancel);
        assert_eq!(drag_cancel.pointer.viewport_pos, [180.0, 240.0]);
        assert_eq!(drag_cancel.pointer.local_pos, Some([80.0, 40.0]));

        // Pointer slots must keep [180, 240] / [80, 40] and clear contact to 0.0!
        let eng = engine.borrow();
        let vp_val = *eng.get_slot(ptr_slot).unwrap();
        let loc_val = *eng.get_slot(local_slot).unwrap();
        assert_eq!([vp_val[0], vp_val[1], vp_val[3]], [180.0, 240.0, 0.0]);
        assert_eq!([loc_val[0], loc_val[1], loc_val[3]], [80.0, 40.0, 0.0]);
    }

    #[test]
    fn local_pointer_slot_resyncs_when_node_moves_under_stationary_finger() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (button, mat_slot, local_slot) = {
            let mut eng = engine.borrow_mut();
            let mslot = eng.create_slot(*sk::Matrix::i());
            let lslot = eng.create_slot([0.0f32; 4]);
            let btn = eng
                .create_node(
                    vp,
                    taffy::Style {
                        position: taffy::Position::Absolute,
                        inset: taffy::Rect {
                            left: taffy::LengthPercentageAuto::length(100.0),
                            top: taffy::LengthPercentageAuto::length(200.0),
                            right: taffy::LengthPercentageAuto::auto(),
                            bottom: taffy::LengthPercentageAuto::auto(),
                        },
                        size: taffy::Size {
                            width: taffy::Dimension::length(100.0),
                            height: taffy::Dimension::length(50.0),
                        },
                        ..Default::default()
                    },
                    VisualSpec {
                        shape: Reactive::Static(NodeShape::Rect(sk::Rect::from_wh(100.0, 50.0))),
                        transform: Prop::Slot(mslot),
                        hit: HitMode::Auto,
                        ..Default::default()
                    },
                )
                .expect("btn");
            eng.append_child(root, btn).expect("append");
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (btn, mslot, lslot)
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        interaction
            .registry()
            .borrow_mut()
            .register_local_pointer_slot(button, local_slot);
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        let mut sink = RecordingSink::default();

        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [150.0, 225.0],
            10_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");
        assert_eq!(engine.borrow().get_slot(local_slot).unwrap()[0], 50.0);

        // Node translates right by +30dp while finger remains stationary!
        {
            let mut eng = engine.borrow_mut();
            eng.set_slot(mat_slot, sk::Matrix::translate((30.0, 0.0)))
                .expect("translate");
            eng.prepare_frame(vp).expect("frame").abort_frame();
        }
        interaction
            .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 1.0 / 60.0)
            .expect("step");
        let after = *engine.borrow().get_slot(local_slot).unwrap();
        assert!((after[0] - 20.0).abs() < 1e-3, "expected local x=20, got {after:?}");
        assert_eq!(after[3], 1.0);
    }

    #[test]
    fn widget_long_press_fires_only_when_registered_and_suppresses_click() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let button = {
            let mut eng = engine.borrow_mut();
            let btn = setup_box_node(&mut eng, vp, root, 50.0, 50.0, 120.0, 60.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            btn
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        interaction.registry().borrow_mut().set_node_capabilities(
            button,
            NodeInteractionCapabilities::CLICK
                .union(NodeInteractionCapabilities::PRESS)
                .union(NodeInteractionCapabilities::LONG_PRESS),
        );
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        let mut sink = RecordingSink::default();

        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [90.0, 80.0],
            1_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");
        assert!(interaction.wants_continuous_tick(&host_io));

        for _ in 0..6 {
            interaction
                .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 0.08)
                .expect("step");
        }
        assert_eq!(sink.long_presses.len(), 1);
        assert_eq!(sink.long_presses[0].0, button);
        assert_eq!(sink.long_presses[0].1.local_pos, Some([40.0, 30.0]));

        // Lifting after long press MUST NOT fire Click.
        let up = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Up,
            [90.0, 80.0],
            600_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up)
            .expect("up");
        assert!(sink.clicks.is_empty(), "LongPress win must suppress Click");
        assert!(!interaction.wants_continuous_tick(&host_io));
    }

    #[test]
    fn nested_wheel_scroll_chains_remainder_to_outer_ancestor() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (outer_node, inner_node, outer_slot, inner_slot) = {
            let mut eng = engine.borrow_mut();
            let outer = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 400.0, 600.0);
            let inner = setup_box_node(&mut eng, vp, outer, 20.0, 20.0, 360.0, 300.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (
                outer,
                inner,
                eng.create_slot([0.0f32, 0.0]),
                eng.create_slot([0.0f32, 0.0]),
            )
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let mut sink = RecordingSink::default();

        let cfg = ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::None,
        };
        let (outer_id, inner_id) = {
            let mut eng = engine.borrow_mut();
            let oid = scrolls
                .borrow_mut()
                .create(&mut eng, outer_slot, cfg, Some(outer_node), false, None)
                .expect("outer");
            let iid = scrolls
                .borrow_mut()
                .create(&mut eng, inner_slot, cfg, Some(inner_node), false, None)
                .expect("inner");
            scrolls
                .borrow_mut()
                .set_bounds(oid, &mut eng, [400.0, 600.0], [400.0, 1200.0])
                .expect("outer bounds");
            scrolls
                .borrow_mut()
                .set_bounds(iid, &mut eng, [360.0, 300.0], [360.0, 400.0])
                .expect("inner bounds");
            (oid, iid)
        };

        // Inner has only 100dp of scroll travel; wheel +160dp should consume 100 on inner and chain 60 to outer!
        let handled = interaction
            .on_wheel(&engine, &host_io, &scrolls, &mut sink, [0.0, 160.0], [100.0, 100.0])
            .expect("wheel");
        assert!(handled);
        assert_eq!(scrolls.borrow().offset(inner_id).unwrap()[1], 100.0);
        assert_eq!(scrolls.borrow().offset(outer_id).unwrap()[1], 60.0);
        assert_eq!(sink.all_calls, 0);
    }

    #[test]
    fn stationary_hover_revalidates_when_overlay_appears_in_step() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let base = {
            let mut eng = engine.borrow_mut();
            let b = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 200.0, 200.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            b
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        interaction
            .registry()
            .borrow_mut()
            .set_node_capabilities(base, NodeInteractionCapabilities::HOVER);
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        let mut sink = RecordingSink::default();

        let hov = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Mouse,
            PointerPhase::Hover,
            [50.0, 50.0],
            10_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &hov)
            .expect("hover");
        assert_eq!(sink.hovers.len(), 1);
        assert_eq!(sink.hovers[0].0[0], base);

        // Modal cover appears on top of `base` while mouse does not move!
        let modal = {
            let mut eng = engine.borrow_mut();
            let m = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 200.0, 200.0);
            eng.prepare_frame(vp).expect("relayout").abort_frame();
            m
        };
        let _ = modal;

        interaction
            .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 1.0 / 60.0)
            .expect("step");
        assert_eq!(sink.hovers.len(), 2, "stationary hover must leave occluded base");
        assert!(sink.hovers[1].0.is_empty());
    }

    #[test]
    fn router_cancel_on_removed_node_never_revives_click_on_up() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (underlay, overlay) = {
            let mut eng = engine.borrow_mut();
            let underlay = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 200.0, 200.0);
            let overlay = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 200.0, 200.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (underlay, overlay)
        };
        let _ = underlay;

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let mut sink = RecordingSink::default();

        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Mouse,
            PointerPhase::Down,
            [50.0, 50.0],
            1_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");

        // Overlay disappears before Up!
        {
            let mut eng = engine.borrow_mut();
            eng.remove_node(overlay).expect("remove overlay");
            eng.prepare_frame(vp).expect("relayout").abort_frame();
        }

        let up = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Mouse,
            PointerPhase::Up,
            [50.0, 50.0],
            2_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up)
            .expect("up");

        assert!(
            sink.clicks.is_empty(),
            "Up after target removal/router cancel must NEVER revive click onto underlay: {:?}",
            sink.clicks
        );
        assert_eq!(sink.presses.last().unwrap().reason, PressEndReason::TargetLost);
    }

    #[test]
    fn second_finger_does_not_steal_active_text_long_press_owner() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (node_a, node_b) = {
            let mut eng = engine.borrow_mut();
            let a = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 200.0, 100.0);
            let b = setup_box_node(&mut eng, vp, root, 0.0, 200.0, 200.0, 100.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (a, b)
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        {
            let mut reg = interaction.registry().borrow_mut();
            reg.register_text_selection_target(node_a, false);
            reg.register_text_selection_target(node_b, false);
        }
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        let mut sink = RecordingSink::default();

        let down1 = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [50.0, 50.0],
            1_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down1)
            .expect("down1");

        let down2 = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Down,
            [50.0, 250.0],
            50_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down2)
            .expect("down2");

        for _ in 0..6 {
            interaction
                .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 0.08)
                .expect("step");
        }
        let lp_starts: Vec<NodeId> = sink
            .selection_events
            .iter()
            .filter(|e| e.kind == SelectionGestureKind::LongPressStart)
            .map(|e| e.target)
            .collect();
        assert_eq!(lp_starts, vec![node_a]);
    }

    #[test]
    fn ordinary_touch_scroll_and_inertia_incur_zero_sink_callbacks() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (scroll_node, slot) = {
            let mut eng = engine.borrow_mut();
            let sc = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 400.0, 600.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            let slot = eng.create_slot([0.0f32, 0.0]);
            (sc, slot)
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        let id = {
            let mut eng = engine.borrow_mut();
            let id = scrolls
                .borrow_mut()
                .create(
                    &mut eng,
                    slot,
                    ScrollConfig {
                        axes: ScrollAxes::Vertical,
                        overscroll: OverscrollBehavior::Clamp,
                        physics: ScrollPhysics::Inertia {
                            deceleration: 3.5,
                            min_velocity: 10.0,
                        },
                    },
                    Some(scroll_node),
                    false,
                    None,
                )
                .expect("scroll");
            scrolls
                .borrow_mut()
                .set_bounds(id, &mut eng, [400.0, 600.0], [400.0, 2400.0])
                .expect("bounds");
            id
        };

        let mut sink = RecordingSink::default();
        let down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [200.0, 400.0],
            1_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &down)
            .expect("down");
        // Include pre-slop small moves (3dp, 6dp) before full scroll moves!
        for (i, y) in [397.0, 394.0, 370.0, 340.0, 310.0, 280.0, 250.0, 220.0]
            .into_iter()
            .enumerate()
        {
            let mv = make_pointer(
                interaction.view_token(),
                1,
                PointerKind::Touch,
                PointerPhase::Move,
                [200.0, y],
                1_000_000 + ((i as u64) + 1) * 16_000_000,
            );
            interaction
                .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &mv)
                .expect("move");
        }
        let up = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Up,
            [200.0, 220.0],
            1_000_000 + 9 * 16_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &up)
            .expect("up");
        let step_res = interaction
            .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 1.0 / 60.0)
            .expect("step");
        assert!(step_res.scroll_active);
        assert!(
            scrolls.borrow().offset(id).expect("offset")[1] > 100.0,
            "touch drag must advance scroll offset"
        );
        assert_eq!(
            sink.all_calls, 0,
            "touch scroll (including pre-slop moves) + fling must incur STRICT ZERO sink callbacks"
        );
    }

    #[test]
    fn caret_blink_clock_toggles_only_on_half_period_flip() {
        let vp = ViewportId(0);
        let engine = RefCell::new(UiEngine::new());
        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let a11y = RefCell::new(A11yTree::new(vp, "test"));
        let mut sink = RecordingSink::default();

        host_io
            .borrow_mut()
            .open_ime(
                ImeConfig {
                    kind: ImeKind::Text,
                    action: ImeAction::Done,
                    obscure: false,
                    multiline: false,
                    autocorrect: true,
                },
                ImeState::from_text_end("abc"),
                None,
            )
            .expect("open ime");

        for _ in 0..3 {
            let res = interaction
                .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 0.1)
                .expect("step");
            assert!(res.next_wakeup_secs.is_some());
        }
        assert!(sink.caret_blinks.is_empty());

        for _ in 0..3 {
            interaction
                .step(&engine, &host_io, &scrolls, &a11y, &mut sink, 0.1)
                .expect("step");
        }
        assert_eq!(sink.caret_blinks, vec![false]);
    }

    #[test]
    fn multitouch_primary_contact_handoff_and_slop_return_never_revives_click() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (button, ptr_slot) = {
            let mut eng = engine.borrow_mut();
            let btn = setup_box_node(&mut eng, vp, root, 50.0, 100.0, 300.0, 200.0);
            eng.prepare_frame(vp).expect("layout").abort_frame();
            (btn, eng.create_slot([0.0f32; 4]))
        };

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        {
            let mut reg = interaction.registry().borrow_mut();
            reg.set_pointer_slot(Some(ptr_slot));
            reg.set_node_capabilities(
                button,
                NodeInteractionCapabilities::CLICK.union(NodeInteractionCapabilities::PRESS),
            );
        }
        let host_io = Rc::new(RefCell::new(HostIo::new(interaction.view_token())));
        let scrolls = Rc::new(RefCell::new(ScrollStore::new()));
        let mut sink = RecordingSink::default();

        // Finger 1 presses at (100, 150) -> owns pointer_slot.
        let f1_down = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [100.0, 150.0],
            10_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &f1_down)
            .expect("f1 down");

        // Finger 2 presses at (300, 250) -> MUST NOT steal pointer_slot from finger 1!
        let f2_down = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Down,
            [300.0, 250.0],
            20_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &f2_down)
            .expect("f2 down");
        {
            let v = *engine.borrow().get_slot(ptr_slot).unwrap();
            assert_eq!([v[0], v[1], v[3]], [100.0, 150.0, 1.0]);
        }

        // Finger 1 overshoots slop (+40dp) then returns to exact origin -> MUST NOT click!
        let f1_far = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Move,
            [140.0, 150.0],
            36_000_000,
        );
        let f1_back = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Move,
            [100.0, 150.0],
            52_000_000,
        );
        let f1_up = make_pointer(
            interaction.view_token(),
            1,
            PointerKind::Touch,
            PointerPhase::Up,
            [100.0, 150.0],
            68_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &f1_far)
            .expect("f1 far");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &f1_back)
            .expect("f1 back");
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &f1_up)
            .expect("f1 up");

        assert!(sink.clicks.is_empty(), "slop overshoot + return must never click");
        assert!(
            sink.presses
                .iter()
                .any(|p| p.pointer_id == 1 && !p.pressed && p.reason == PressEndReason::Slop)
        );

        // Once finger 1 lifts, finger 2 cleanly inherits primary contact ownership (contact stays 1.0)!
        {
            let v = *engine.borrow().get_slot(ptr_slot).unwrap();
            assert_eq!([v[0], v[1], v[3]], [300.0, 250.0, 1.0]);
        }

        // Finger 2 lifts cleanly -> fires Click at (300, 250) and clears contact to 0.0!
        let f2_up = make_pointer(
            interaction.view_token(),
            2,
            PointerKind::Touch,
            PointerPhase::Up,
            [300.0, 250.0],
            84_000_000,
        );
        interaction
            .on_pointer_event(&engine, &host_io, &scrolls, &mut sink, &f2_up)
            .expect("f2 up");
        assert_eq!(sink.clicks.len(), 1);
        assert_eq!(sink.clicks[0].pointer.unwrap().viewport_pos, [300.0, 250.0]);
        assert_eq!(sink.clicks[0].pointer.unwrap().local_pos, Some([250.0, 150.0]));
        assert_eq!(engine.borrow().get_slot(ptr_slot).unwrap()[3], 0.0);
    }

    #[test]
    fn context_menu_capability_and_drag_axis_lifecycle() {
        let (vp, engine, root) = setup_viewport(400.0, 600.0);
        let (node_a, node_b) = {
            let mut eng = engine.borrow_mut();
            let a = setup_box_node(&mut eng, vp, root, 0.0, 0.0, 100.0, 40.0);
            let b = setup_box_node(&mut eng, vp, root, 0.0, 50.0, 100.0, 40.0);
            (a, b)
        };

        assert_eq!(NodeInteractionCapabilities::CONTEXT_MENU.bits(), 1 << 7);
        assert!(
            NodeInteractionCapabilities::from_bits_truncate(u8::MAX)
                .contains(NodeInteractionCapabilities::CONTEXT_MENU)
        );
        assert_eq!(DragAxis::Any.as_str(), "any");
        assert_eq!(DragAxis::Horizontal.as_str(), "horizontal");
        assert_eq!(DragAxis::Vertical.as_str(), "vertical");

        let mut interaction =
            AppInteraction::new(vp, [400.0, 600.0], 1.0, InteractionConfig::default())
                .expect("interaction");
        {
            let mut reg = interaction.registry().borrow_mut();
            assert_eq!(reg.node_drag_axis(node_a), DragAxis::Any);
            reg.register_drag_target(node_a);
            reg.set_node_drag_axis(node_a, DragAxis::Horizontal);
            reg.set_node_drag_axis(node_b, DragAxis::Vertical);
            assert_eq!(reg.node_drag_axis(node_a), DragAxis::Horizontal);
            assert_eq!(reg.node_drag_axis(node_b), DragAxis::Vertical);

            reg.unregister_drag_target(node_a);
            assert_eq!(reg.node_drag_axis(node_a), DragAxis::Any);

            reg.set_node_drag_axis(node_a, DragAxis::Horizontal);
            reg.set_node_drag_axis(node_a, DragAxis::Any);
            assert_eq!(reg.node_drag_axis(node_a), DragAxis::Any);
        }

        interaction.on_nodes_removed(&[node_b]);
        assert_eq!(
            interaction.registry().borrow().node_drag_axis(node_b),
            DragAxis::Any
        );

        interaction
            .registry()
            .borrow_mut()
            .set_node_drag_axis(node_a, DragAxis::Vertical);
        interaction.registry().borrow_mut().clear();
        assert_eq!(
            interaction.registry().borrow().node_drag_axis(node_a),
            DragAxis::Any
        );
    }
}
