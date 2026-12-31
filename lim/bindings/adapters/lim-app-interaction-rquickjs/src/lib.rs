//! Independent QuickJS adapter for `lim-app-interaction` (`InteractionRegistry` JS
//! target/capability/slot registration + standard JS bridge marshalling for [`InteractionIntent`]).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs`, `lim-app-interaction`, `lim-host`, and `lim-input`.
//! - Never depends on concrete apps or unrelated plugin adapters.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_app_interaction::{
    DragAxis, InteractionIntent, InteractionRegistry, NodeInteractionCapabilities, PointerDetail,
    PointerObservationMask, SelectionGestureKind, TextEditCommand, pointer_kind_to_device_str,
};
use lim_host::{TextMenuAction, TextMenuEvent};
use lim_input::{ImeSelection, PointerKind, TextAffinity, utf16_len};
use lim_rquickjs::EngineHandle;
use lim_rquickjs::lim_ui_core::NodeId;
use lim_rquickjs::rquickjs::function::{Opt, Rest, This};
use lim_rquickjs::rquickjs::{Array, Ctx, Function, IntoJs, Null, Object, Value};

/// Installs `lim-app-interaction` target/capability/slot registration functions onto
/// `globalThis.__lim_host_io` (creating the object if absent).
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    registry: Rc<RefCell<InteractionRegistry>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let globals = ctx.globals();
    let target = match globals.get::<_, Object<'js>>("__lim_host_io") {
        Ok(obj) => obj,
        Err(_) => {
            let obj = Object::new(ctx.clone())?;
            globals.set("__lim_host_io", obj.clone())?;
            obj
        }
    };
    install_into(ctx, &target, engine, registry)
}

/// Installs interaction registration & native-slot binding functions directly onto `target`:
/// - `registerTextSelectionTarget(node, editable) -> void`
/// - `unregisterTextSelectionTarget(node) -> void`
/// - `registerDragTarget(node) -> void`
/// - `unregisterDragTarget(node) -> void`
/// - `setNodeDragAxis(node, axisStr) -> void`
/// - `setNodeCapabilities(node, bits) -> void`
/// - `clearNodeCapabilities(node) -> void`
/// - `setPointerObservation(maskBits) -> void`
/// - `setPointerSlot(slotOrNull) -> void`
/// - `setFocusRingSlot(slotOrNull) -> void`
/// - `registerLocalPointerSlot(node, slot) -> void`
/// - `unregisterLocalPointerSlot(node) -> void`
/// - `setAutoScrollVelocity(nodeOrNull, velocityPxPerSec) -> void`
pub fn install_into<'js>(
    ctx: &Ctx<'js>,
    target: &Object<'js>,
    engine: EngineHandle,
    registry: Rc<RefCell<InteractionRegistry>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    // registerTextSelectionTarget(node, editable) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "registerTextSelectionTarget",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| {
                let Some(node_val) = args.0.first() else {
                    return;
                };
                if let Ok(nid) = eng.extract_node_id(node_val) {
                    let editable = args.0.get(1).and_then(|v| v.as_bool()).unwrap_or(true);
                    reg.borrow_mut()
                        .register_text_selection_target(nid, editable);
                }
            })?,
        )?;
    }

    // unregisterTextSelectionTarget(node) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "unregisterTextSelectionTarget",
            Function::new(ctx.clone(), move |node_val: Value<'js>| {
                if let Ok(nid) = eng.extract_node_id(&node_val) {
                    reg.borrow_mut().unregister_text_selection_target(nid);
                }
            })?,
        )?;
    }

    // registerDragTarget(node) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "registerDragTarget",
            Function::new(ctx.clone(), move |node_val: Value<'js>| {
                if let Ok(nid) = eng.extract_node_id(&node_val) {
                    reg.borrow_mut().register_drag_target(nid);
                }
            })?,
        )?;
    }

    // unregisterDragTarget(node) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "unregisterDragTarget",
            Function::new(ctx.clone(), move |node_val: Value<'js>| {
                if let Ok(nid) = eng.extract_node_id(&node_val) {
                    reg.borrow_mut().unregister_drag_target(nid);
                }
            })?,
        )?;
    }

    // setNodeDragAxis(node, axisStr) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "setNodeDragAxis",
            Function::new(
                ctx.clone(),
                move |node_val: Value<'js>, axis_val: Opt<Value<'js>>| {
                    if let Ok(nid) = eng.extract_node_id(&node_val) {
                        let axis = match axis_val
                            .0
                            .as_ref()
                            .and_then(Value::as_string)
                            .and_then(|s| s.to_string().ok())
                            .as_deref()
                        {
                            Some("horizontal") => DragAxis::Horizontal,
                            Some("vertical") => DragAxis::Vertical,
                            _ => DragAxis::Any,
                        };
                        reg.borrow_mut().set_node_drag_axis(nid, axis);
                    }
                },
            )?,
        )?;
    }

    // setNodeCapabilities(node, bits) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "setNodeCapabilities",
            Function::new(
                ctx.clone(),
                move |node_val: Value<'js>, bits_val: Value<'js>| {
                    if let Ok(nid) = eng.extract_node_id(&node_val) {
                        let raw = js_value_to_opt_f64(&bits_val).unwrap_or(0.0).max(0.0) as u8;
                        reg.borrow_mut().set_node_capabilities(
                            nid,
                            NodeInteractionCapabilities::from_bits_truncate(raw),
                        );
                    }
                },
            )?,
        )?;
    }

    // clearNodeCapabilities(node) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "clearNodeCapabilities",
            Function::new(ctx.clone(), move |node_val: Value<'js>| {
                if let Ok(nid) = eng.extract_node_id(&node_val) {
                    reg.borrow_mut().remove_node_capabilities(nid);
                }
            })?,
        )?;
    }

    // setPointerObservation(maskBits) -> void
    {
        let reg = Rc::clone(&registry);
        target.set(
            "setPointerObservation",
            Function::new(ctx.clone(), move |mask_val: Value<'js>| {
                let raw = js_value_to_opt_f64(&mask_val).unwrap_or(0.0).max(0.0) as u8;
                reg.borrow_mut()
                    .set_pointer_observation_mask(PointerObservationMask::from_bits_truncate(raw));
            })?,
        )?;
    }

    // setPointerSlot(slotOrNull) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "setPointerSlot",
            Function::new(ctx.clone(), move |slot_val: Value<'js>| {
                if slot_val.is_null() || slot_val.is_undefined() {
                    reg.borrow_mut().set_pointer_slot(None);
                } else if let Ok(slot) = eng.extract_slot_vec4(&slot_val) {
                    reg.borrow_mut().set_pointer_slot(Some(slot));
                }
            })?,
        )?;
    }

    // setFocusRingSlot(slotOrNull) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "setFocusRingSlot",
            Function::new(ctx.clone(), move |slot_val: Value<'js>| {
                if slot_val.is_null() || slot_val.is_undefined() {
                    reg.borrow_mut().set_focus_ring_slot(None);
                } else if let Ok(slot) = eng.extract_slot_vec4(&slot_val) {
                    reg.borrow_mut().set_focus_ring_slot(Some(slot));
                }
            })?,
        )?;
    }

    // registerLocalPointerSlot(node, slot) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "registerLocalPointerSlot",
            Function::new(
                ctx.clone(),
                move |node_val: Value<'js>, slot_val: Value<'js>| {
                    if let Ok(nid) = eng.extract_node_id(&node_val)
                        && let Ok(slot) = eng.extract_slot_vec4(&slot_val)
                    {
                        reg.borrow_mut().register_local_pointer_slot(nid, slot);
                    }
                },
            )?,
        )?;
    }

    // unregisterLocalPointerSlot(node) -> void
    {
        let reg = Rc::clone(&registry);
        let eng = engine.clone();
        target.set(
            "unregisterLocalPointerSlot",
            Function::new(ctx.clone(), move |node_val: Value<'js>| {
                if let Ok(nid) = eng.extract_node_id(&node_val) {
                    reg.borrow_mut().unregister_local_pointer_slot(nid);
                }
            })?,
        )?;
    }

    // setAutoScrollVelocity(nodeOrNull, velocityPxPerSec) -> void
    {
        let reg = registry;
        let eng = engine;
        target.set(
            "setAutoScrollVelocity",
            Function::new(ctx.clone(), move |args: Rest<Value<'js>>| {
                let node_opt = args.0.first().and_then(|v| {
                    if v.is_null() || v.is_undefined() {
                        None
                    } else {
                        eng.extract_node_id(v).ok()
                    }
                });
                let velocity = args
                    .0
                    .get(1)
                    .and_then(js_value_to_opt_f64)
                    .map(|v| v as f32)
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                reg.borrow_mut()
                    .set_auto_scroll_velocity(node_opt, velocity);
            })?,
        )?;
    }

    Ok(())
}

/// Calls `bridge.resolveDragTarget(visualPath)` when an app relies on dynamic JS drag lookup.
pub fn resolve_drag_target_in_ctx<'js>(
    ctx: &Ctx<'js>,
    bridge: &Object<'js>,
    engine: &EngineHandle,
    visual_path: &[NodeId],
) -> lim_rquickjs::rquickjs::Result<Option<NodeId>> {
    let Ok(resolve_fn) = bridge.get::<_, Function<'js>>("resolveDragTarget") else {
        return Ok(None);
    };
    let arr = wrap_node_path(ctx, engine, visual_path)?;
    let val: Value<'js> = resolve_fn.call((This(bridge.clone()), arr))?;
    if val.is_null() || val.is_undefined() {
        Ok(None)
    } else {
        Ok(engine.extract_node_id(&val).ok())
    }
}

/// Outcome of dispatching a standard [`InteractionIntent`] into a JS interaction bridge object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandardDispatchOutcome {
    /// Whether the JS bridge handled the intent.
    pub handled: bool,
    /// Whether this intent may have mutated application chrome/selection state.
    pub state_may_have_changed: bool,
}

/// Marshals all standard UI/text/menu/passive-pointer [`InteractionIntent`] variants into a JS
/// bridge object implementing the standard LIM widget dispatch contract (`dispatchNodeClick`,
/// `dispatchNodePress`, `dispatchNodePressMove`, `dispatchNodeLongPress`, `dispatchNodeHover`,
/// `dispatchNodeDrag`, `dispatchSelectionGesture`, `dispatchPointer`, `clearReadOnlySelections`,
/// `onImeState`, `onTextEditAction`, `onTextMenuEvent`, `onCaretBlink`, `onAutoScrollTick`).
///
/// Returns `Ok(None)` for app-specific intents (`KeyShortcut`, `A11yAction`), or for `Pointer`
/// when `bridge.dispatchPointer` is not defined.
pub fn dispatch_standard_intent_in_ctx<'js>(
    ctx: &Ctx<'js>,
    bridge: &Object<'js>,
    engine: &EngineHandle,
    intent: &InteractionIntent<'_>,
) -> lim_rquickjs::rquickjs::Result<Option<StandardDispatchOutcome>> {
    match intent {
        InteractionIntent::Click {
            visual_path,
            target,
            pointer,
        } => {
            let dispatch_fn: Function<'js> = bridge.get("dispatchNodeClick")?;
            let arr = wrap_node_path(ctx, engine, visual_path)?;
            let ptr_val = match pointer {
                Some(detail) => pointer_detail_to_js(ctx, detail)?.into_value(),
                None => Value::new_null(ctx.clone()),
            };
            let target_val = match target {
                Some(nid) => engine.wrap_node_id(ctx, *nid)?,
                None => Value::new_null(ctx.clone()),
            };
            let handled: bool =
                dispatch_fn.call((This(bridge.clone()), arr, ptr_val, target_val))?;
            Ok(Some(StandardDispatchOutcome {
                handled,
                state_may_have_changed: handled,
            }))
        }
        InteractionIntent::Press {
            visual_path,
            target,
            pressed,
            pointer_id,
            pointer,
            reason,
        } => {
            let Ok(press_fn) = bridge.get::<_, Function<'js>>("dispatchNodePress") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let arr = wrap_node_path(ctx, engine, visual_path)?;
            let detail_obj = Object::new(ctx.clone())?;
            detail_obj.set("pointerId", *pointer_id as f64)?;
            detail_obj.set("reason", reason.as_str())?;
            match pointer {
                Some(p) => detail_obj.set("pointer", pointer_detail_to_js(ctx, p)?)?,
                None => detail_obj.set("pointer", Null)?,
            }
            match target {
                Some(nid) => detail_obj.set("target", engine.wrap_node_id(ctx, *nid)?)?,
                None => detail_obj.set("target", Null)?,
            }
            let handled: bool = press_fn.call((
                This(bridge.clone()),
                arr,
                *pressed,
                *pointer_id as f64,
                detail_obj,
            ))?;
            Ok(Some(StandardDispatchOutcome {
                handled,
                state_may_have_changed: false,
            }))
        }
        InteractionIntent::PressMove { target, pointer } => {
            let Ok(move_fn) = bridge.get::<_, Function<'js>>("dispatchNodePressMove") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let handle = engine.wrap_node_id(ctx, *target)?;
            let ptr_obj = pointer_detail_to_js(ctx, pointer)?;
            let val: Value<'js> = move_fn.call((This(bridge.clone()), handle, ptr_obj))?;
            Ok(Some(StandardDispatchOutcome {
                handled: val.as_bool().unwrap_or(true),
                state_may_have_changed: false,
            }))
        }
        InteractionIntent::LongPress { target, pointer } => {
            let Ok(lp_fn) = bridge.get::<_, Function<'js>>("dispatchNodeLongPress") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let handle = engine.wrap_node_id(ctx, *target)?;
            let ptr_obj = pointer_detail_to_js(ctx, pointer)?;
            let val: Value<'js> = lp_fn.call((This(bridge.clone()), handle, ptr_obj))?;
            let handled = val.as_bool().unwrap_or(true);
            Ok(Some(StandardDispatchOutcome {
                handled,
                state_may_have_changed: handled,
            }))
        }
        InteractionIntent::Hover {
            visual_path,
            pointer,
        } => {
            if let Ok(hover_fn) = bridge.get::<_, Function<'js>>("dispatchNodeHover") {
                let arr = wrap_node_path(ctx, engine, visual_path)?;
                let ptr_val = match pointer {
                    Some(detail) => pointer_detail_to_js(ctx, detail)?.into_value(),
                    None => Value::new_null(ctx.clone()),
                };
                hover_fn.call::<_, ()>((This(bridge.clone()), arr, ptr_val))?;
            }
            Ok(Some(StandardDispatchOutcome {
                handled: true,
                state_may_have_changed: false,
            }))
        }
        InteractionIntent::Drag {
            target,
            phase,
            pointer,
        } => {
            let dispatch_fn: Function<'js> = bridge.get("dispatchNodeDrag")?;
            let handle = engine.wrap_node_id(ctx, *target)?;
            let ptr_obj = pointer_detail_to_js(ctx, pointer)?;
            let (lx, ly) = match pointer.local_pos {
                Some([x, y]) => (f64::from(x).into_js(ctx)?, f64::from(y).into_js(ctx)?),
                None => (Value::new_null(ctx.clone()), Value::new_null(ctx.clone())),
            };
            let handled: bool = dispatch_fn.call((
                This(bridge.clone()),
                handle,
                lx,
                ly,
                phase.as_str(),
                ptr_obj,
            ))?;
            Ok(Some(StandardDispatchOutcome {
                handled,
                state_may_have_changed: handled,
            }))
        }
        InteractionIntent::Pointer {
            detail,
            dt_secs,
            pressed,
        } => {
            let Ok(ptr_fn) = bridge.get::<_, Function<'js>>("dispatchPointer") else {
                return Ok(None);
            };
            let ptr_obj = pointer_detail_to_js(ctx, detail)?;
            let val: Value<'js> =
                ptr_fn.call((This(bridge.clone()), ptr_obj, f64::from(*dt_secs), *pressed))?;
            Ok(Some(StandardDispatchOutcome {
                handled: val.as_bool().unwrap_or(true),
                state_may_have_changed: false,
            }))
        }
        InteractionIntent::SelectionGesture(ev) => {
            let Ok(dispatch_fn) = bridge.get::<_, Function<'js>>("dispatchSelectionGesture") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let is_touch = matches!(
                ev.device,
                PointerKind::Touch | PointerKind::Stylus | PointerKind::InvertedStylus
            );
            let event_type = match ev.kind {
                SelectionGestureKind::TapDown => "tapDown",
                SelectionGestureKind::TapUp => "tapUp",
                SelectionGestureKind::DragStart => {
                    if is_touch {
                        "panStart"
                    } else {
                        "dragStart"
                    }
                }
                SelectionGestureKind::DragUpdate => {
                    if is_touch {
                        "panUpdate"
                    } else {
                        "dragUpdate"
                    }
                }
                SelectionGestureKind::DragEnd => {
                    if is_touch {
                        "panEnd"
                    } else {
                        "dragEnd"
                    }
                }
                SelectionGestureKind::LongPressStart => "longPressStart",
                SelectionGestureKind::LongPressUpdate => "longPressMove",
                SelectionGestureKind::LongPressEnd => "longPressEnd",
                SelectionGestureKind::SecondaryClick => "secondaryClick",
                SelectionGestureKind::Cancel => "cancel",
            };
            let device = pointer_kind_to_device_str(ev.device);
            let local = ev.local_pos.unwrap_or(ev.viewport_pos);
            let handle = engine.wrap_node_id(ctx, ev.target)?;
            let ev_obj = Object::new(ctx.clone())?;
            ev_obj.set("type", event_type)?;
            ev_obj.set("device", device)?;
            ev_obj.set("localX", f64::from(local[0]))?;
            ev_obj.set("localY", f64::from(local[1]))?;
            ev_obj.set("deltaX", f64::from(ev.delta[0]))?;
            ev_obj.set("deltaY", f64::from(ev.delta[1]))?;
            ev_obj.set("tapCount", ev.tap_count)?;
            ev_obj.set("shift", ev.shift)?;
            let val: Value<'js> = dispatch_fn.call((This(bridge.clone()), handle, ev_obj))?;
            let handled = val.as_bool().unwrap_or(true);
            Ok(Some(StandardDispatchOutcome {
                handled,
                state_may_have_changed: handled,
            }))
        }
        InteractionIntent::ClearReadOnlySelections => {
            let Ok(cb) = bridge.get::<_, Function<'js>>("clearReadOnlySelections") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let _ = cb.call::<_, Value<'js>>((This(bridge.clone()),))?;
            Ok(Some(StandardDispatchOutcome {
                handled: true,
                state_may_have_changed: true,
            }))
        }
        InteractionIntent::ImeState(state) => {
            let Ok(cb) = bridge.get::<_, Function<'js>>("onImeState") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let total = utf16_len(&state.text);
            let sel = state
                .selection
                .unwrap_or_else(|| ImeSelection::collapsed(total));
            let affinity_str = match sel.affinity {
                TextAffinity::Upstream => "upstream",
                TextAffinity::Downstream => "downstream",
            };
            let obj = Object::new(ctx.clone())?;
            obj.set("text", state.text.as_str())?;
            obj.set("selectionBase", sel.base)?;
            obj.set("selectionExtent", sel.extent)?;
            obj.set("affinity", affinity_str)?;
            match state.composing {
                Some(r) => {
                    obj.set("composingStart", r.start)?;
                    obj.set("composingEnd", r.end)?;
                }
                None => {
                    obj.set("composingStart", Null)?;
                    obj.set("composingEnd", Null)?;
                }
            }
            let val: Value<'js> = cb.call((This(bridge.clone()), obj))?;
            Ok(Some(StandardDispatchOutcome {
                handled: val.as_bool().unwrap_or(true),
                state_may_have_changed: true,
            }))
        }
        InteractionIntent::TextEdit(cmd) => {
            let Ok(cb) = bridge.get::<_, Function<'js>>("onTextEditAction") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let val: Value<'js> = match *cmd {
                TextEditCommand::InsertText(t) => cb.call((This(bridge.clone()), "insertText", t))?,
                TextEditCommand::Paste(t) => cb.call((This(bridge.clone()), "paste", t))?,
                TextEditCommand::DeleteBackward => {
                    cb.call((This(bridge.clone()), "deleteBackward"))?
                }
                TextEditCommand::DeleteForward => {
                    cb.call((This(bridge.clone()), "deleteForward"))?
                }
                TextEditCommand::DeleteWordBackward => {
                    cb.call((This(bridge.clone()), "deleteWordBackward"))?
                }
                TextEditCommand::DeleteWordForward => {
                    cb.call((This(bridge.clone()), "deleteWordForward"))?
                }
                TextEditCommand::DeleteToLineStart => {
                    cb.call((This(bridge.clone()), "deleteToLineStart"))?
                }
                TextEditCommand::DeleteToLineEnd => {
                    cb.call((This(bridge.clone()), "deleteToLineEnd"))?
                }
                TextEditCommand::MoveLeft { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveLeft", select)?
                }
                TextEditCommand::MoveRight { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveRight", select)?
                }
                TextEditCommand::MoveWordLeft { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveWordLeft", select)?
                }
                TextEditCommand::MoveWordRight { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveWordRight", select)?
                }
                TextEditCommand::MoveLineStart { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveLineStart", select)?
                }
                TextEditCommand::MoveLineEnd { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveLineEnd", select)?
                }
                TextEditCommand::MoveDocStart { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveDocStart", select)?
                }
                TextEditCommand::MoveDocEnd { select } => {
                    call_select_edit(ctx, bridge, &cb, "moveDocEnd", select)?
                }
                TextEditCommand::SelectAll => cb.call((This(bridge.clone()), "selectAll"))?,
                TextEditCommand::Copy => cb.call((This(bridge.clone()), "copy"))?,
                TextEditCommand::Cut => cb.call((This(bridge.clone()), "cut"))?,
                TextEditCommand::Undo => cb.call((This(bridge.clone()), "undo"))?,
                TextEditCommand::Redo => cb.call((This(bridge.clone()), "redo"))?,
                TextEditCommand::Cancel => cb.call((This(bridge.clone()), "cancel"))?,
                TextEditCommand::Blur => cb.call((This(bridge.clone()), "blur"))?,
                TextEditCommand::Submit => cb.call((This(bridge.clone()), "submit"))?,
            };
            Ok(Some(StandardDispatchOutcome {
                handled: val.as_bool().unwrap_or(true),
                state_may_have_changed: true,
            }))
        }
        InteractionIntent::TextMenu(event) => {
            let Ok(cb) = bridge.get::<_, Function<'js>>("onTextMenuEvent") else {
                return Ok(Some(StandardDispatchOutcome {
                    handled: false,
                    state_may_have_changed: false,
                }));
            };
            let obj = Object::new(ctx.clone())?;
            match event {
                TextMenuEvent::Action { token, action } => {
                    let action_str = match action {
                        TextMenuAction::Cut => "cut",
                        TextMenuAction::Copy => "copy",
                        TextMenuAction::Paste => "paste",
                        TextMenuAction::SelectAll => "selectAll",
                    };
                    obj.set("type", "action")?;
                    obj.set("token", token.0 as f64)?;
                    obj.set("action", action_str)?;
                }
                TextMenuEvent::ReplaceSelection { token, text } => {
                    obj.set("type", "replaceSelection")?;
                    obj.set("token", token.0 as f64)?;
                    obj.set("text", text.as_str())?;
                }
                TextMenuEvent::Dismissed { token } => {
                    obj.set("type", "dismissed")?;
                    obj.set("token", token.0 as f64)?;
                }
            }
            let val: Value<'js> = cb.call((This(bridge.clone()), obj))?;
            let handled = val.as_bool().unwrap_or(true);
            Ok(Some(StandardDispatchOutcome {
                handled,
                state_may_have_changed: handled,
            }))
        }
        InteractionIntent::CaretBlink { visible } => {
            if let Ok(cb) = bridge.get::<_, Function<'js>>("onCaretBlink") {
                cb.call::<_, ()>((This(bridge.clone()), *visible))?;
            }
            Ok(Some(StandardDispatchOutcome {
                handled: true,
                state_may_have_changed: false,
            }))
        }
        InteractionIntent::AutoScrollTick {
            target,
            delta_px,
            dt_secs,
        } => {
            if let Ok(cb) = bridge.get::<_, Function<'js>>("onAutoScrollTick") {
                let handle = engine.wrap_node_id(ctx, *target)?;
                cb.call::<_, ()>((
                    This(bridge.clone()),
                    handle,
                    f64::from(*delta_px),
                    f64::from(*dt_secs),
                ))?;
            }
            Ok(Some(StandardDispatchOutcome {
                handled: true,
                state_may_have_changed: false,
            }))
        }
        InteractionIntent::KeyShortcut(_) | InteractionIntent::A11yAction(_) => Ok(None),
    }
}

fn pointer_detail_to_js<'js>(
    ctx: &Ctx<'js>,
    detail: &PointerDetail,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("pointerId", detail.pointer_id as f64)?;
    obj.set("device", detail.device_str())?;
    obj.set("phase", detail.phase_str())?;
    obj.set("viewportPos", vec2_to_js(ctx, detail.viewport_pos)?)?;
    match detail.down_pos {
        Some(dp) => obj.set("downPos", vec2_to_js(ctx, dp)?)?,
        None => obj.set("downPos", Null)?,
    }
    match detail.local_pos {
        Some(lp) => obj.set("localPos", vec2_to_js(ctx, lp)?)?,
        None => obj.set("localPos", Null)?,
    }
    obj.set("timestampSecs", detail.timestamp_secs())?;
    obj.set("shift", detail.shift)?;
    obj.set("secondary", detail.secondary)?;
    Ok(obj)
}

fn vec2_to_js<'js>(ctx: &Ctx<'js>, v: [f32; 2]) -> lim_rquickjs::rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    arr.set(0, f64::from(v[0]))?;
    arr.set(1, f64::from(v[1]))?;
    Ok(arr)
}

fn call_select_edit<'js>(
    ctx: &Ctx<'js>,
    bridge: &Object<'js>,
    cb: &Function<'js>,
    name: &str,
    select: bool,
) -> lim_rquickjs::rquickjs::Result<Value<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("select", select)?;
    cb.call((This(bridge.clone()), name, obj))
}

fn wrap_node_path<'js>(
    ctx: &Ctx<'js>,
    engine: &EngineHandle,
    visual_path: &[NodeId],
) -> lim_rquickjs::rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    for (i, &nid) in visual_path.iter().enumerate() {
        let handle = engine.wrap_node_id(ctx, nid)?;
        arr.set(i, handle)?;
    }
    Ok(arr)
}

fn js_value_to_opt_f64(val: &Value<'_>) -> Option<f64> {
    if val.is_null() || val.is_undefined() {
        return None;
    }
    if let Some(i) = val.as_int() {
        return Some(f64::from(i));
    }
    val.as_float().filter(|f| f.is_finite())
}

#[cfg(test)]
mod tests {
    use lim_app_interaction::PressEndReason;
    use lim_input::PointerPhase;
    use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId, skia_safe as sk, taffy};
    use lim_rquickjs::{EnginePhase, LimJsRuntime, TypedSlot};

    use super::*;

    #[test]
    fn interaction_rquickjs_registers_capabilities_slots_and_marshals_intents() {
        let mut eng = UiEngine::new();
        let root = eng
            .create_viewport(
                ViewportId(0),
                sk::Size::new(400.0, 300.0),
                1.0,
                taffy::Style::default(),
            )
            .expect("vp");
        let ptr_slot = eng.create_slot([0.0f32; 4]);
        let local_slot = eng.create_slot([0.0f32; 4]);
        let handle = EngineHandle::new(eng);
        let js = LimJsRuntime::new(handle.clone()).expect("js");
        let registry = Rc::new(RefCell::new(InteractionRegistry::new()));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| {
                install(&ctx, handle.clone(), Rc::clone(&registry))?;
                let root_h = handle.wrap_node_id(&ctx, root)?;
                ctx.globals().set("__root", root_h)?;
                let ptr_h = handle.wrap_slot(&ctx, TypedSlot::Vec4(ptr_slot))?;
                ctx.globals().set("__ptrSlot", ptr_h)?;
                let loc_h = handle.wrap_slot(&ctx, TypedSlot::Vec4(local_slot))?;
                ctx.globals().set("__locSlot", loc_h)?;
                Ok::<_, lim_rquickjs::rquickjs::Error>(())
            })
            .expect("install");
        }

        js.eval::<()>(
            r#"
            __lim_host_io.registerTextSelectionTarget(__root, true);
            __lim_host_io.setNodeCapabilities(__root, 1 + 2 + 4 + 32 + 64 + 128);
            __lim_host_io.setNodeDragAxis(__root, 'horizontal');
            __lim_host_io.setPointerObservation(1 + 2);
            __lim_host_io.setPointerSlot(__ptrSlot);
            __lim_host_io.registerLocalPointerSlot(__root, __locSlot);
            __lim_host_io.setAutoScrollVelocity(__root, 120);
            globalThis.__bridge = {
                events: [],
                dispatchNodeClick(path, ptr, target) {
                    this.events.push(`click:${path.length}:${ptr.viewportPos[0]},${ptr.localPos[1]}:${target !== null}`);
                    return true;
                },
                dispatchNodePress(_path, pressed, _pid, detail) {
                    this.events.push(`press:${pressed}:${detail.reason}`);
                    return true;
                },
                dispatchNodePressMove(_target, ptr) {
                    this.events.push(`pm:${ptr.localPos[0]}`);
                    return true;
                },
                dispatchNodeLongPress(_target, ptr) {
                    this.events.push(`lp:${ptr.device}`);
                    return true;
                },
                dispatchPointer(ptr, _dt, pressed) {
                    this.events.push(`ptr:${ptr.phase}:${pressed}`);
                    return true;
                },
                onTextEditAction(name, payload) {
                    this.events.push(name + ':' + JSON.stringify(payload ?? null));
                    return true;
                },
            };
            "#,
        )
        .expect("eval");

        {
            let reg = registry.borrow();
            assert_eq!(reg.find_text_selection_target(&[root]), Some((root, true)));
            assert_eq!(reg.find_drag_target(&[root]), Some(root));
            assert_eq!(reg.auto_scroll(), Some((root, 120.0)));
            assert!(reg.pointer_slot().is_some());
            assert!(reg.has_local_pointer_slots());
            assert_eq!(
                reg.pointer_observation_mask(),
                PointerObservationMask::CONTACT.union(PointerObservationMask::MOVE)
            );
            assert!(
                reg.node_capabilities(root)
                    .contains(NodeInteractionCapabilities::LONG_PRESS)
            );
            assert!(
                reg.node_capabilities(root)
                    .contains(NodeInteractionCapabilities::CONTEXT_MENU)
            );
            assert_eq!(reg.node_drag_axis(root), DragAxis::Horizontal);
        }

        js.eval::<()>(
            r#"
            __lim_host_io.setNodeDragAxis(__root, 'vertical');
            "#,
        )
        .expect("vertical axis");
        assert_eq!(registry.borrow().node_drag_axis(root), DragAxis::Vertical);

        js.eval::<()>(
            r#"
            __lim_host_io.setNodeDragAxis(__root, null);
            "#,
        )
        .expect("reset axis");
        assert_eq!(registry.borrow().node_drag_axis(root), DragAxis::Any);

        let detail = PointerDetail {
            pointer_id: 7,
            kind: PointerKind::Touch,
            phase: PointerPhase::Up,
            viewport_pos: [120.0, 240.0],
            down_pos: Some([120.0, 240.0]),
            local_pos: Some([45.0, 30.0]),
            timestamp_ns: 1_000_000_000,
            shift: false,
            secondary: false,
        };

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| {
                let bridge: Object<'_> = ctx.globals().get("__bridge")?;
                assert!(
                    dispatch_standard_intent_in_ctx(
                        &ctx,
                        &bridge,
                        &handle,
                        &InteractionIntent::Click {
                            visual_path: &[root],
                            target: Some(root),
                            pointer: Some(detail),
                        },
                    )?
                    .unwrap()
                    .handled
                );
                assert!(
                    dispatch_standard_intent_in_ctx(
                        &ctx,
                        &bridge,
                        &handle,
                        &InteractionIntent::Press {
                            visual_path: &[root],
                            target: Some(root),
                            pressed: false,
                            pointer_id: 7,
                            pointer: Some(detail),
                            reason: PressEndReason::Slop,
                        },
                    )?
                    .unwrap()
                    .handled
                );
                assert!(
                    dispatch_standard_intent_in_ctx(
                        &ctx,
                        &bridge,
                        &handle,
                        &InteractionIntent::PressMove {
                            target: root,
                            pointer: detail,
                        },
                    )?
                    .unwrap()
                    .handled
                );
                assert!(
                    dispatch_standard_intent_in_ctx(
                        &ctx,
                        &bridge,
                        &handle,
                        &InteractionIntent::LongPress {
                            target: root,
                            pointer: detail,
                        },
                    )?
                    .unwrap()
                    .handled
                );
                assert!(
                    dispatch_standard_intent_in_ctx(
                        &ctx,
                        &bridge,
                        &handle,
                        &InteractionIntent::Pointer {
                            detail,
                            dt_secs: 0.016,
                            pressed: false,
                        },
                    )?
                    .unwrap()
                    .handled
                );
                assert!(
                    dispatch_standard_intent_in_ctx(
                        &ctx,
                        &bridge,
                        &handle,
                        &InteractionIntent::TextEdit(TextEditCommand::MoveLeft { select: true }),
                    )?
                    .unwrap()
                    .handled
                );
                Ok::<_, lim_rquickjs::rquickjs::Error>(())
            })
            .expect("dispatch");
        }

        let joined: String = js.eval("globalThis.__bridge.events.join('|')").expect("log");
        assert_eq!(
            joined,
            r#"click:1:120,30:true|press:false:slop|pm:45|lp:touch|ptr:up:false|moveLeft:{"select":true}"#
        );
    }
}
