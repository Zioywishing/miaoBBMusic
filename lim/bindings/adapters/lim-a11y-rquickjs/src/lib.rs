//! Independent QuickJS adapter for `lim-a11y` (static registration at app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-a11y`.
//! - Installs global `__lim_a11y` via [`install`].
//! - Zero JS calls during 120Hz frame ticks; JS only updates semantic metadata when UI structure
//!   or state changes, and receives [`lim_a11y::accesskit::ActionRequest`] callbacks strictly on
//!   assistive-technology action events.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_a11y::accesskit::{ActionData, ActionRequest, TextDirection, TreeUpdate};
use lim_a11y::{
    A11yError, A11yTree, FocusMoveResult, ResolvedA11yAction, ScrollIntoViewPlan, SemanticNode,
    TextRunSpec, TextSelectionSpec, action_name, parse_action_name, parse_live_name,
    parse_role_name, parse_toggled_name,
};
use lim_rquickjs::lim_ui_core::{NodeId, UiEngine, ViewportId};
use lim_rquickjs::rquickjs::function::Opt;
use lim_rquickjs::rquickjs::{Array, Ctx, Exception, Function, Null, Object, Value};
use lim_rquickjs::{BindingError, EngineHandle};

const JS_ACTION_HANDLER_KEY: &str = "__lim_a11y_action_handler";

/// Retained accessibility adapter store shared between the host platform adapter and QuickJS.
#[derive(Debug)]
pub struct A11yAdapterStore {
    tree: A11yTree,
}

impl A11yAdapterStore {
    /// Creates a new [`A11yAdapterStore`] bound to `viewport` with initial accessible `title`.
    #[must_use]
    pub fn new(viewport: ViewportId, title: impl Into<String>) -> Self {
        Self {
            tree: A11yTree::new(viewport, title),
        }
    }

    /// Read-only access to the underlying [`A11yTree`].
    #[inline]
    #[must_use]
    pub fn tree(&self) -> &A11yTree {
        &self.tree
    }

    /// Mutable access to the underlying [`A11yTree`].
    #[inline]
    pub fn tree_mut(&mut self) -> &mut A11yTree {
        &mut self.tree
    }

    /// Returns `true` when assistive technology has activated the tree.
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.tree.is_active()
    }

    /// Activates the tree and computes the full initial AccessKit [`TreeUpdate`].
    pub fn build_initial_tree(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
    ) -> Result<TreeUpdate, A11yError> {
        self.tree.build_initial_tree(engine, dpr)
    }

    /// Computes an incremental AccessKit [`TreeUpdate`] if active and dirty (O(1) `None` otherwise).
    pub fn take_update(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
    ) -> Result<Option<TreeUpdate>, A11yError> {
        self.tree.take_update(engine, dpr)
    }

    /// Throttled incremental [`TreeUpdate`] suitable for 120Hz frame loops (throttles purely
    /// spatial scroll/animation updates while flushing semantic/focus/modal changes immediately).
    pub fn take_update_at(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
        now_ns: u64,
    ) -> Result<Option<TreeUpdate>, A11yError> {
        self.tree.take_update_at(engine, dpr, now_ns)
    }

    /// Moves keyboard focus forward (`Tab`) or backward (`Shift+Tab`) with modal focus trapping.
    pub fn move_focus(
        &mut self,
        engine: &mut UiEngine,
        forward: bool,
    ) -> Result<Option<FocusMoveResult>, A11yError> {
        self.tree.move_focus(engine, forward)
    }

    /// Returns the viewport-space logical rect `[x, y, w, h]` of the currently focused node.
    pub fn focused_rect(&self, engine: &mut UiEngine) -> Result<Option<[f32; 4]>, A11yError> {
        self.tree.focused_rect(engine)
    }

    /// Computes minimal scroll delta to bring `target` into its nearest scroll container's view.
    pub fn compute_scroll_into_view_delta(
        &self,
        engine: &mut UiEngine,
        target: NodeId,
        padding: f32,
    ) -> Result<Option<ScrollIntoViewPlan>, A11yError> {
        self.tree
            .compute_scroll_into_view_delta(engine, target, padding)
    }

    /// Resolves an incoming [`ActionRequest`] back to its owning `lim-ui-core` node.
    #[must_use]
    pub fn resolve_action(&self, request: &ActionRequest) -> Option<ResolvedA11yAction> {
        self.tree.resolve_action(request)
    }
}

fn to_js_err<'js, T, E: std::fmt::Display>(
    ctx: &Ctx<'js>,
    res: Result<T, E>,
) -> lim_rquickjs::rquickjs::Result<T> {
    res.map_err(|err| Exception::throw_type(ctx, &err.to_string()))
}

fn opt_string<'js>(obj: &Object<'js>, key: &str) -> Result<Option<String>, String> {
    let val: Value<'js> = obj.get(key).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    if let Some(s) = val.as_string() {
        s.to_string()
            .map(Some)
            .map_err(|e| format!("JsError: {e}"))
    } else {
        Err(format!("TypeMismatch: expected string for '{key}'"))
    }
}

fn opt_bool<'js>(obj: &Object<'js>, key: &str) -> Result<Option<bool>, String> {
    let val: Value<'js> = obj.get(key).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    val.as_bool()
        .map(Some)
        .ok_or_else(|| format!("TypeMismatch: expected boolean for '{key}'"))
}

fn opt_f64<'js>(obj: &Object<'js>, key: &str) -> Result<Option<f64>, String> {
    let val: Value<'js> = obj.get(key).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    val.as_number()
        .map(Some)
        .ok_or_else(|| format!("TypeMismatch: expected number for '{key}'"))
}

fn parse_semantic_node<'js>(val: &Value<'js>) -> Result<SemanticNode, String> {
    let obj = val
        .as_object()
        .ok_or_else(|| "TypeMismatch: semantic spec must be an object".to_string())?;

    let role_str = opt_string(obj, "role")?
        .ok_or_else(|| "InvalidSpec: semantic spec missing required string 'role'".to_string())?;
    let role = parse_role_name(&role_str).map_err(|e| e.to_string())?;
    let mut node = SemanticNode::new(role);

    node.label = opt_string(obj, "label")?;
    node.value = opt_string(obj, "value")?;
    node.description = opt_string(obj, "description")?;
    node.placeholder = opt_string(obj, "placeholder")?;
    node.role_description = opt_string(obj, "roleDescription")?;

    let toggled_val: Value<'js> = obj.get("toggled").map_err(|e| format!("JsError: {e}"))?;
    if !(toggled_val.is_undefined() || toggled_val.is_null()) {
        if let Some(b) = toggled_val.as_bool() {
            node.toggled = Some(if b {
                lim_a11y::accesskit::Toggled::True
            } else {
                lim_a11y::accesskit::Toggled::False
            });
        } else if let Some(s) = toggled_val.as_string() {
            let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
            node.toggled = Some(parse_toggled_name(&name).map_err(|e| e.to_string())?);
        } else {
            return Err("TypeMismatch: expected boolean or string for 'toggled'".to_string());
        }
    }

    node.selected = opt_bool(obj, "selected")?;
    node.expanded = opt_bool(obj, "expanded")?;
    node.disabled = opt_bool(obj, "disabled")?.unwrap_or(false);
    node.read_only = opt_bool(obj, "readOnly")?.unwrap_or(false);
    node.hidden = opt_bool(obj, "hidden")?.unwrap_or(false);
    node.modal = opt_bool(obj, "modal")?.unwrap_or(false);
    node.clips_children = opt_bool(obj, "clipsChildren")?.unwrap_or(false);
    node.merge_descendants = opt_bool(obj, "mergeDescendants")?;

    if let Some(lvl) = opt_f64(obj, "level")? {
        if !lvl.is_finite() || lvl < 1.0 || lvl.fract() != 0.0 {
            return Err("InvalidSpec: 'level' must be a positive integer".to_string());
        }
        node.level = Some(lvl as usize);
    }

    if let Some(live_name) = opt_string(obj, "live")? {
        node.live = Some(parse_live_name(&live_name).map_err(|e| e.to_string())?);
    }

    node.numeric_value = opt_f64(obj, "numericValue")?;
    node.min_numeric_value = opt_f64(obj, "minNumericValue")?;
    node.max_numeric_value = opt_f64(obj, "maxNumericValue")?;
    node.numeric_value_step = opt_f64(obj, "numericValueStep")?;

    node.scroll_x = opt_f64(obj, "scrollX")?;
    node.scroll_x_min = opt_f64(obj, "scrollXMin")?;
    node.scroll_x_max = opt_f64(obj, "scrollXMax")?;
    node.scroll_y = opt_f64(obj, "scrollY")?;
    node.scroll_y_min = opt_f64(obj, "scrollYMin")?;
    node.scroll_y_max = opt_f64(obj, "scrollYMax")?;

    let actions_val: Value<'js> = obj.get("actions").map_err(|e| format!("JsError: {e}"))?;
    if !(actions_val.is_undefined() || actions_val.is_null()) {
        let arr = actions_val
            .as_array()
            .ok_or_else(|| "TypeMismatch: 'actions' must be an array of strings".to_string())?;
        for idx in 0..arr.len() {
            let item: Value<'js> = arr.get(idx).map_err(|e| format!("JsError: {e}"))?;
            let Some(s) = item.as_string() else {
                return Err("TypeMismatch: each entry in 'actions' must be a string".to_string());
            };
            let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
            let action = parse_action_name(&name).map_err(|e| e.to_string())?;
            if !node.actions.contains(&action) {
                node.actions.push(action);
            }
        }
    }

    let runs_val: Value<'js> = obj.get("textRuns").map_err(|e| format!("JsError: {e}"))?;
    if !(runs_val.is_undefined() || runs_val.is_null()) {
        let arr = runs_val
            .as_array()
            .ok_or_else(|| "TypeMismatch: 'textRuns' must be an array".to_string())?;
        for idx in 0..arr.len() {
            let item: Value<'js> = arr.get(idx).map_err(|e| format!("JsError: {e}"))?;
            let run_obj = item
                .as_object()
                .ok_or_else(|| "TypeMismatch: each textRun entry must be an object".to_string())?;
            let text = opt_string(run_obj, "text")?.unwrap_or_default();
            let rect_val: Value<'js> = run_obj.get("bounds").map_err(|e| format!("JsError: {e}"))?;
            let bounds = if let Some(rarr) = rect_val.as_array()
                && rarr.len() == 4
            {
                let mut out = [0.0f32; 4];
                for (i, slot) in out.iter_mut().enumerate() {
                    let v: Value<'js> = rarr.get(i).map_err(|e| format!("JsError: {e}"))?;
                    let n = v
                        .as_number()
                        .ok_or_else(|| "TypeMismatch: textRun.bounds must contain 4 numbers".to_string())?;
                    *slot = n as f32;
                }
                out
            } else {
                [0.0, 0.0, 0.0, 0.0]
            };
            let mut run = TextRunSpec::from_simple_text(text, bounds);
            run.direction = TextDirection::LeftToRight;
            let pos_val: Value<'js> = run_obj
                .get("characterPositions")
                .map_err(|e| format!("JsError: {e}"))?;
            if let Some(parr) = pos_val.as_array() {
                let mut positions = Vec::with_capacity(parr.len());
                for i in 0..parr.len() {
                    let v: Value<'js> = parr.get(i).map_err(|e| format!("JsError: {e}"))?;
                    positions.push(v.as_number().unwrap_or(0.0) as f32);
                }
                if positions.len() == run.character_lengths.len() {
                    run.character_positions = positions;
                }
            }
            let width_val: Value<'js> = run_obj
                .get("characterWidths")
                .map_err(|e| format!("JsError: {e}"))?;
            if let Some(warr) = width_val.as_array() {
                let mut widths = Vec::with_capacity(warr.len());
                for i in 0..warr.len() {
                    let v: Value<'js> = warr.get(i).map_err(|e| format!("JsError: {e}"))?;
                    widths.push(v.as_number().unwrap_or(0.0) as f32);
                }
                if widths.len() == run.character_lengths.len() {
                    run.character_widths = widths;
                }
            }
            node.text_runs.push(run);
        }
    }

    let sel_val: Value<'js> = obj
        .get("textSelection")
        .map_err(|e| format!("JsError: {e}"))?;
    if !(sel_val.is_undefined() || sel_val.is_null()) {
        let sel_obj = sel_val
            .as_object()
            .ok_or_else(|| "TypeMismatch: 'textSelection' must be an object".to_string())?;
        let anchor_run = opt_f64(sel_obj, "anchorRun")?.unwrap_or(0.0).max(0.0) as usize;
        let anchor_offset = opt_f64(sel_obj, "anchorOffset")?.unwrap_or(0.0).max(0.0) as usize;
        let focus_run = opt_f64(sel_obj, "focusRun")?.unwrap_or(0.0).max(0.0) as usize;
        let focus_offset = opt_f64(sel_obj, "focusOffset")?.unwrap_or(0.0).max(0.0) as usize;
        node.text_selection = Some(TextSelectionSpec {
            anchor_run,
            anchor_offset,
            focus_run,
            focus_offset,
        });
    }

    node.validate().map_err(|e| e.to_string())?;
    Ok(node)
}

/// Installs the global `__lim_a11y` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<A11yAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // setNode(nodeHandle, spec) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setNode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node_val: Value<'js>,
                      spec_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let node = to_js_err(&ctx, eng.extract_node_id(&node_val))?;
                    let spec = to_js_err(&ctx, parse_semantic_node(&spec_val))?;
                    to_js_err(&ctx, st.borrow_mut().tree_mut().set_node(node, spec))
                },
            )?,
        )?;
    }

    // removeNode(nodeHandle) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "removeNode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, node_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let node = to_js_err(&ctx, eng.extract_node_id(&node_val))?;
                    st.borrow_mut().tree_mut().remove_node(node);
                    Ok(())
                },
            )?,
        )?;
    }

    // setFocus(nodeHandle | null) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setFocus",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, node_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let target = if node_val.is_null() || node_val.is_undefined() {
                        None
                    } else {
                        Some(to_js_err(&ctx, eng.extract_node_id(&node_val))?)
                    };
                    st.borrow_mut().tree_mut().set_focus(target);
                    Ok(())
                },
            )?,
        )?;
    }

    // setTitle(title: string) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "setTitle",
            Function::new(
                ctx.clone(),
                move |title: String| -> lim_rquickjs::rquickjs::Result<()> {
                    st.borrow_mut().tree_mut().set_title(title);
                    Ok(())
                },
            )?,
        )?;
    }

    // announce(message: string, polite?: boolean) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "announce",
            Function::new(
                ctx.clone(),
                move |message: String, polite: Opt<bool>| -> lim_rquickjs::rquickjs::Result<()> {
                    st.borrow_mut()
                        .tree_mut()
                        .announce(message, polite.0.unwrap_or(true));
                    Ok(())
                },
            )?,
        )?;
    }

    // isActive() -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "isActive",
            Function::new(ctx.clone(), move || -> lim_rquickjs::rquickjs::Result<bool> {
                Ok(st.borrow().is_active())
            })?,
        )?;
    }

    // nodeCount() -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "nodeCount",
            Function::new(ctx.clone(), move || -> lim_rquickjs::rquickjs::Result<usize> {
                Ok(st.borrow().tree().semantic_node_count())
            })?,
        )?;
    }

    // setScrollBounds(nodeHandle, maxX, maxY) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setScrollBounds",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node_val: Value<'js>,
                      max_x: f64,
                      max_y: f64|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let node = to_js_err(&ctx, eng.extract_node_id(&node_val))?;
                    to_js_err(
                        &ctx,
                        st.borrow_mut().tree_mut().set_scroll_bounds(node, max_x, max_y),
                    )
                },
            )?,
        )?;
    }

    // moveFocus(direction: 'next' | 'prev') -> { node, rect: [x, y, w, h] } | null
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "moveFocus",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      direction: Opt<String>|
                      -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let forward = match direction.0.as_deref() {
                        None | Some("next") | Some("forward") => true,
                        Some("prev") | Some("previous") | Some("backward") => false,
                        Some(other) => {
                            return Err(Exception::throw_type(
                                &ctx,
                                &format!("InvalidSpec: unsupported moveFocus direction '{other}'"),
                            ));
                        }
                    };
                    let moved = to_js_err(
                        &ctx,
                        eng.with_engine(|e| Ok(st.borrow_mut().move_focus(e, forward))),
                    )?;
                    let moved = to_js_err(&ctx, moved)?;
                    let Some(res) = moved else {
                        return Null.into_js(&ctx);
                    };
                    let out = Object::new(ctx.clone())?;
                    out.set("node", eng.wrap_node_id(&ctx, res.node)?)?;
                    let rect = Array::new(ctx.clone())?;
                    for (i, v) in res.rect.iter().enumerate() {
                        rect.set(i, f64::from(*v))?;
                    }
                    out.set("rect", rect)?;
                    Ok(out.into_value())
                },
            )?,
        )?;
    }

    // focusedRect() -> [x, y, w, h] | null
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "focusedRect",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let rect_opt = to_js_err(
                        &ctx,
                        eng.with_engine(|e| Ok(st.borrow().focused_rect(e))),
                    )?;
                    let rect_opt = to_js_err(&ctx, rect_opt)?;
                    let Some(r) = rect_opt else {
                        return Null.into_js(&ctx);
                    };
                    let arr = Array::new(ctx.clone())?;
                    for (i, v) in r.iter().enumerate() {
                        arr.set(i, f64::from(*v))?;
                    }
                    Ok(arr.into_value())
                },
            )?,
        )?;
    }

    // scrollIntoViewDelta(nodeHandle, padding?) -> { scrollNode, dx, dy } | null
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "scrollIntoViewDelta",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node_val: Value<'js>,
                      padding: Opt<f64>|
                      -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let node = to_js_err(&ctx, eng.extract_node_id(&node_val))?;
                    let pad = padding.0.unwrap_or(16.0) as f32;
                    let plan = to_js_err(
                        &ctx,
                        eng.with_engine(|e| {
                            Ok(st
                                .borrow()
                                .compute_scroll_into_view_delta(e, node, pad))
                        }),
                    )?;
                    let plan = to_js_err(&ctx, plan)?;
                    let Some(p) = plan else {
                        return Null.into_js(&ctx);
                    };
                    let out = Object::new(ctx.clone())?;
                    out.set("scrollNode", eng.wrap_node_id(&ctx, p.scroll_node)?)?;
                    out.set("dx", f64::from(p.delta[0]))?;
                    out.set("dy", f64::from(p.delta[1]))?;
                    Ok(out.into_value())
                },
            )?,
        )?;
    }

    // setActionHandler(fn | null) -> void
    {
        ns.set(
            "setActionHandler",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, cb: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let globals = ctx.globals();
                    if cb.is_null() || cb.is_undefined() {
                        globals.remove(JS_ACTION_HANDLER_KEY)?;
                        return Ok(());
                    }
                    if !cb.is_function() {
                        return Err(Exception::throw_type(
                            &ctx,
                            "TypeMismatch: __lim_a11y.setActionHandler expects a function or null",
                        ));
                    }
                    globals.set(JS_ACTION_HANDLER_KEY, cb)?;
                    Ok(())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_a11y", ns)?;
    Ok(())
}

/// Dispatches a previously resolved [`ResolvedA11yAction`] into the JS handler registered via
/// `__lim_a11y.setActionHandler((nodeHandle, action, payload) => boolean)` without re-resolving
/// the [`ActionRequest`].
///
/// Returns `Ok(true)` if the JS handler accepted and handled the action.
pub fn dispatch_resolved_action_in_ctx<'js>(
    ctx: &Ctx<'js>,
    engine: &EngineHandle,
    resolved: &ResolvedA11yAction,
) -> Result<bool, BindingError> {
    let globals = ctx.globals();
    let handler_val: Value<'js> = globals
        .get(JS_ACTION_HANDLER_KEY)
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let Some(func) = handler_val.as_function() else {
        return Ok(false);
    };

    let node_arg: Value<'js> = match resolved.node {
        Some(node_id) => engine
            .wrap_node_id(ctx, node_id)
            .map_err(|e| BindingError::Js(e.to_string()))?,
        None => Null
            .into_js(ctx)
            .map_err(|e| BindingError::Js(e.to_string()))?,
    };

    let action_str = action_name(resolved.action);
    let payload_arg: Value<'js> = match &resolved.data {
        None => Null
            .into_js(ctx)
            .map_err(|e| BindingError::Js(e.to_string()))?,
        Some(ActionData::Value(s)) => s
            .as_ref()
            .into_js(ctx)
            .map_err(|e| BindingError::Js(e.to_string()))?,
        Some(ActionData::NumericValue(v)) => v
            .into_js(ctx)
            .map_err(|e| BindingError::Js(e.to_string()))?,
        Some(ActionData::SetTextSelection(sel)) => {
            let obj = Object::new(ctx.clone())
                .map_err(|e| BindingError::Js(e.to_string()))?;
            obj.set("anchorOffset", sel.anchor.character_index)
                .map_err(|e| BindingError::Js(e.to_string()))?;
            obj.set("focusOffset", sel.focus.character_index)
                .map_err(|e| BindingError::Js(e.to_string()))?;
            obj.into_value()
        }
        Some(ActionData::ScrollToPoint(pt)) | Some(ActionData::SetScrollOffset(pt)) => {
            let arr = Array::new(ctx.clone())
                .map_err(|e| BindingError::Js(e.to_string()))?;
            arr.set(0, pt.x)
                .map_err(|e| BindingError::Js(e.to_string()))?;
            arr.set(1, pt.y)
                .map_err(|e| BindingError::Js(e.to_string()))?;
            arr.into_value()
        }
        _ => Null
            .into_js(ctx)
            .map_err(|e| BindingError::Js(e.to_string()))?,
    };

    let ret: Value<'js> = func
        .call((node_arg, action_str, payload_arg))
        .map_err(|e| BindingError::Js(e.to_string()))?;
    Ok(ret.as_bool().unwrap_or(false))
}

/// Dispatches an [`ActionRequest`] by resolving it against `store` and invoking
/// [`dispatch_resolved_action_in_ctx`].
///
/// Returns `Ok(true)` if the JS handler accepted and handled the action.
pub fn dispatch_action_in_ctx<'js>(
    ctx: &Ctx<'js>,
    engine: &EngineHandle,
    store: &Rc<RefCell<A11yAdapterStore>>,
    request: &ActionRequest,
) -> Result<bool, BindingError> {
    let Some(resolved) = store.borrow().resolve_action(request) else {
        return Ok(false);
    };
    dispatch_resolved_action_in_ctx(ctx, engine, &resolved)
}

use lim_rquickjs::rquickjs::IntoJs;
