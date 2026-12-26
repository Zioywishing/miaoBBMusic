//! `__lim_core.engine` JS bindings and scope-token-guarded `withSpatial` bridge.

use std::cell::Cell;
use std::rc::Rc;

use lim_ui_core::{NodeId, ViewportId, skia_safe as sk};
use rquickjs::function::Opt;
use rquickjs::{Array, Ctx, Function, Null, Object, Value};
use slotmap::Key;

use crate::error::{BindingError, throw_binding_error, to_js_result};
use crate::handle::{EngineHandle, EnginePhase, SlotKind, TypedSlot};
use crate::skia_api::{get_req_f32, matrix_to_js, parse_matrix, parse_rect, require_f32};
use crate::taffy_api::parse_taffy_style;
use crate::visual::parse_visual_spec;

struct ScopeActiveGuard {
    active: Rc<Cell<bool>>,
}

impl Drop for ScopeActiveGuard {
    fn drop(&mut self) {
        self.active.set(false);
    }
}

fn parse_viewport_id(val: &Value<'_>) -> Result<ViewportId, BindingError> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(ViewportId(i as u32));
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= u32::MAX as f64
    {
        return Ok(ViewportId(f as u32));
    }
    Err(BindingError::type_mismatch(
        "non-negative integer ViewportId",
        format!("{:?}", val.type_of()),
    ))
}

fn parse_size(val: &Value<'_>) -> Result<sk::Size, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "Size ({ width, height })",
            format!("{:?}", val.type_of()),
        ));
    };
    let w = get_req_f32(obj, "width")?;
    let h = get_req_f32(obj, "height")?;
    Ok(sk::Size::new(w, h))
}

fn parse_usize(val: &Value<'_>, field: &str) -> Result<usize, BindingError> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as usize);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= usize::MAX as f64
    {
        return Ok(f as usize);
    }
    Err(BindingError::type_mismatch(
        "non-negative integer",
        format!("{:?} for '{field}'", val.type_of()),
    ))
}

fn parse_vec2(val: &Value<'_>, field: &str) -> Result<[f32; 2], BindingError> {
    let Some(arr) = val.as_array() else {
        return Err(BindingError::type_mismatch(
            "[number, number]",
            format!("{:?} for '{field}'", val.type_of()),
        ));
    };
    if arr.len() != 2 {
        return Err(BindingError::invalid_spec(format!(
            "{field} must have length 2, got {}",
            arr.len()
        )));
    }
    let x = require_f32(
        &arr.get::<Value<'_>>(0).map_err(|e| BindingError::Js(e.to_string()))?,
        field,
    )?;
    let y = require_f32(
        &arr.get::<Value<'_>>(1).map_err(|e| BindingError::Js(e.to_string()))?,
        field,
    )?;
    Ok([x, y])
}

fn parse_vec4(val: &Value<'_>, field: &str) -> Result<[f32; 4], BindingError> {
    let Some(arr) = val.as_array() else {
        return Err(BindingError::type_mismatch(
            "[number, number, number, number]",
            format!("{:?} for '{field}'", val.type_of()),
        ));
    };
    if arr.len() != 4 {
        return Err(BindingError::invalid_spec(format!(
            "{field} must have length 4, got {}",
            arr.len()
        )));
    }
    let mut out = [0.0f32; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        let v: Value<'_> = arr.get(i).map_err(|e| BindingError::Js(e.to_string()))?;
        *slot = require_f32(&v, field)?;
    }
    Ok(out)
}

fn parse_point_args(x_or_pt: &Value<'_>, y_opt: Option<&Value<'_>>) -> Result<sk::Point, BindingError> {
    if let Some(y_val) = y_opt
        && !y_val.is_undefined()
    {
        let x = require_f32(x_or_pt, "x")?;
        let y = require_f32(y_val, "y")?;
        return Ok(sk::Point::new(x, y));
    }
    if let Some(arr) = x_or_pt.as_array() {
        if arr.len() != 2 {
            return Err(BindingError::invalid_spec("point tuple must have length 2"));
        }
        let x = require_f32(
            &arr.get::<Value<'_>>(0).map_err(|e| BindingError::Js(e.to_string()))?,
            "point[0]",
        )?;
        let y = require_f32(
            &arr.get::<Value<'_>>(1).map_err(|e| BindingError::Js(e.to_string()))?,
            "point[1]",
        )?;
        return Ok(sk::Point::new(x, y));
    }
    if let Some(obj) = x_or_pt.as_object() {
        let x = get_req_f32(obj, "x")?;
        let y = get_req_f32(obj, "y")?;
        return Ok(sk::Point::new(x, y));
    }
    Err(BindingError::type_mismatch(
        "(x, y) or [x, y] or { x, y }",
        format!("{:?}", x_or_pt.type_of()),
    ))
}

fn parse_opt_node_id(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<Option<NodeId>, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    Ok(Some(engine.extract_node_id(val)?))
}

fn rect_to_js<'js>(ctx: &Ctx<'js>, r: sk::Rect) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("x", r.left as f64)?;
    obj.set("y", r.top as f64)?;
    obj.set("width", r.width() as f64)?;
    obj.set("height", r.height() as f64)?;
    Ok(obj)
}

fn nodes_to_js_array<'js>(
    ctx: &Ctx<'js>,
    engine: &EngineHandle,
    nodes: &[NodeId],
) -> rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    for (i, &id) in nodes.iter().enumerate() {
        arr.set(i, engine.wrap_node_id(ctx, id)?)?;
    }
    Ok(arr)
}

/// Builds the `__lim_core.engine` namespace object.
pub(crate) fn build_engine_namespace<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
) -> rquickjs::Result<Object<'js>> {
    let ns = Object::new(ctx.clone())?;

    // createViewport(id, size, dpr, rootStyle?) -> NodeHandle
    {
        let eng = engine.clone();
        ns.set(
            "createViewport",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      size_val: Value<'js>,
                      dpr_val: Value<'js>,
                      root_style_val: Opt<Value<'js>>| {
                    let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                    let size = to_js_result(&ctx, parse_size(&size_val))?;
                    let dpr = to_js_result(&ctx, require_f32(&dpr_val, "dpr"))?;
                    let root_style = match root_style_val.0 {
                        Some(v) => to_js_result(&ctx, parse_taffy_style(&v))?,
                        None => lim_ui_core::taffy::Style::DEFAULT,
                    };
                    let root = to_js_result(
                        &ctx,
                        eng.with_engine(|e| e.create_viewport(vp, size, dpr, root_style)),
                    )?;
                    match eng.wrap_node_id(&ctx, root) {
                        Ok(val) => Ok(val),
                        Err(err) => {
                            let _ = eng.with_engine(|e| e.destroy_viewport(vp));
                            Err(err)
                        }
                    }
                },
            )?,
        )?;
    }

    // destroyViewport(id) -> NodeHandle[]
    {
        let eng = engine.clone();
        ns.set(
            "destroyViewport",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| {
                let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                let removed = to_js_result(&ctx, eng.with_engine(|e| e.destroy_viewport(vp)))?;
                nodes_to_js_array(&ctx, &eng, &removed)
            })?,
        )?;
    }

    // viewportRoot(id) -> NodeHandle
    {
        let eng = engine.clone();
        ns.set(
            "viewportRoot",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| {
                let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                let root = to_js_result(&ctx, eng.with_engine_ref(|e| e.viewport_root(vp)))?;
                eng.wrap_node_id(&ctx, root)
            })?,
        )?;
    }

    // setViewportRoot(id, root) -> NodeHandle[]
    {
        let eng = engine.clone();
        ns.set(
            "setViewportRoot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, root_val: Value<'js>| {
                    let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                    let root = to_js_result(&ctx, eng.extract_node_id(&root_val))?;
                    let removed =
                        to_js_result(&ctx, eng.with_engine(|e| e.set_viewport_root(vp, root)))?;
                    nodes_to_js_array(&ctx, &eng, &removed)
                },
            )?,
        )?;
    }

    // setViewportSize(id, size, dpr)
    {
        let eng = engine.clone();
        ns.set(
            "setViewportSize",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      size_val: Value<'js>,
                      dpr_val: Value<'js>| {
                    let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                    let size = to_js_result(&ctx, parse_size(&size_val))?;
                    let dpr = to_js_result(&ctx, require_f32(&dpr_val, "dpr"))?;
                    to_js_result(&ctx, eng.with_engine(|e| e.set_viewport_size(vp, size, dpr)))
                },
            )?,
        )?;
    }

    // setViewportRoundPixels(id, round)
    {
        let eng = engine.clone();
        ns.set(
            "setViewportRoundPixels",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, round: bool| {
                    let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                    to_js_result(
                        &ctx,
                        eng.with_engine(|e| e.set_viewport_round_pixels(vp, round)),
                    )
                },
            )?,
        )?;
    }

    // viewportStats(id) -> { totalLayoutPasses, totalPlanCompiles }
    {
        let eng = engine.clone();
        ns.set(
            "viewportStats",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| {
                let vp = to_js_result(&ctx, parse_viewport_id(&id_val))?;
                let stats = to_js_result(&ctx, eng.with_engine_ref(|e| e.viewport_stats(vp)))?;
                let obj = Object::new(ctx)?;
                obj.set("totalLayoutPasses", stats.total_layout_passes as f64)?;
                obj.set("totalPlanCompiles", stats.total_plan_compiles as f64)?;
                Ok::<_, rquickjs::Error>(obj)
            })?,
        )?;
    }

    // createNode(viewport, style?, visual?) -> NodeHandle
    {
        let eng = engine.clone();
        ns.set(
            "createNode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      vp_val: Value<'js>,
                      style_val: Opt<Value<'js>>,
                      visual_val: Opt<Value<'js>>| {
                    let vp = to_js_result(&ctx, parse_viewport_id(&vp_val))?;
                    let style = match style_val.0 {
                        Some(v) => to_js_result(&ctx, parse_taffy_style(&v))?,
                        None => lim_ui_core::taffy::Style::DEFAULT,
                    };
                    let visual = match visual_val.0 {
                        Some(v) => to_js_result(&ctx, parse_visual_spec(&eng, &v))?,
                        None => lim_ui_core::VisualSpec::default(),
                    };
                    let node =
                        to_js_result(&ctx, eng.with_engine(|e| e.create_node(vp, style, visual)))?;
                    match eng.wrap_node_id(&ctx, node) {
                        Ok(val) => Ok(val),
                        Err(err) => {
                            let _ = eng.with_engine(|e| e.remove_node(node));
                            Err(err)
                        }
                    }
                },
            )?,
        )?;
    }

    // appendChild(parent, child)
    {
        let eng = engine.clone();
        ns.set(
            "appendChild",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, parent_val: Value<'js>, child_val: Value<'js>| {
                    let parent = to_js_result(&ctx, eng.extract_node_id(&parent_val))?;
                    let child = to_js_result(&ctx, eng.extract_node_id(&child_val))?;
                    to_js_result(&ctx, eng.with_engine(|e| e.append_child(parent, child)))
                },
            )?,
        )?;
    }

    // insertChild(parent, index, child)
    {
        let eng = engine.clone();
        ns.set(
            "insertChild",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      parent_val: Value<'js>,
                      index_val: Value<'js>,
                      child_val: Value<'js>| {
                    let parent = to_js_result(&ctx, eng.extract_node_id(&parent_val))?;
                    let index = to_js_result(&ctx, parse_usize(&index_val, "index"))?;
                    let child = to_js_result(&ctx, eng.extract_node_id(&child_val))?;
                    to_js_result(
                        &ctx,
                        eng.with_engine(|e| e.insert_child(parent, index, child)),
                    )
                },
            )?,
        )?;
    }

    // insertBefore(parent, child, anchor | null)
    {
        let eng = engine.clone();
        ns.set(
            "insertBefore",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      parent_val: Value<'js>,
                      child_val: Value<'js>,
                      anchor_val: Opt<Value<'js>>| {
                    let parent = to_js_result(&ctx, eng.extract_node_id(&parent_val))?;
                    let child = to_js_result(&ctx, eng.extract_node_id(&child_val))?;
                    let anchor = match anchor_val.0 {
                        Some(v) => to_js_result(&ctx, parse_opt_node_id(&eng, &v))?,
                        None => None,
                    };
                    to_js_result(
                        &ctx,
                        eng.with_engine(|e| e.insert_before(parent, child, anchor)),
                    )
                },
            )?,
        )?;
    }

    // detachNode(node)
    {
        let eng = engine.clone();
        ns.set(
            "detachNode",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                to_js_result(&ctx, eng.with_engine(|e| e.detach_node(node)))
            })?,
        )?;
    }

    // removeNode(node) -> NodeHandle[]
    {
        let eng = engine.clone();
        ns.set(
            "removeNode",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let removed = to_js_result(&ctx, eng.with_engine(|e| e.remove_node(node)))?;
                nodes_to_js_array(&ctx, &eng, &removed)
            })?,
        )?;
    }

    // parent(node) -> NodeHandle | null
    {
        let eng = engine.clone();
        ns.set(
            "parent",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let p = to_js_result(&ctx, eng.with_engine_ref(|e| e.parent(node)))?;
                match p {
                    Some(id) => eng.wrap_node_id(&ctx, id),
                    None => Ok(Value::new_null(ctx)),
                }
            })?,
        )?;
    }

    // nodeKey(node) -> stable opaque string key for JS Map/Set identity across wrapper instances
    {
        let eng = engine.clone();
        ns.set(
            "nodeKey",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                Ok::<_, rquickjs::Error>(format!("n:{}", node.data().as_ffi()))
            })?,
        )?;
    }

    // sameNode(a, b) -> boolean comparing generational NodeId identity
    {
        let eng = engine.clone();
        ns.set(
            "sameNode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, a_val: Value<'js>, b_val: Value<'js>| {
                    let a = to_js_result(&ctx, eng.extract_node_id(&a_val))?;
                    let b = to_js_result(&ctx, eng.extract_node_id(&b_val))?;
                    Ok::<_, rquickjs::Error>(a == b)
                },
            )?,
        )?;
    }

    // children(node) -> NodeHandle[]
    {
        let eng = engine.clone();
        ns.set(
            "children",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let kids = to_js_result(
                    &ctx,
                    eng.with_engine_ref(|e| e.children(node).map(|s| s.to_vec())),
                )?;
                nodes_to_js_array(&ctx, &eng, &kids)
            })?,
        )?;
    }

    // containsNode(node) -> boolean
    {
        let eng = engine.clone();
        ns.set(
            "containsNode",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                to_js_result(&ctx, eng.with_engine_ref(|e| Ok(e.contains_node(node))))
            })?,
        )?;
    }

    // nodeViewport(node) -> number
    {
        let eng = engine.clone();
        ns.set(
            "nodeViewport",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let vp = to_js_result(&ctx, eng.with_engine_ref(|e| e.node_viewport(node)))?;
                Ok::<_, rquickjs::Error>(vp.0 as f64)
            })?,
        )?;
    }

    // moveSubtreeToViewport(node, viewport)
    {
        let eng = engine.clone();
        ns.set(
            "moveSubtreeToViewport",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, node_val: Value<'js>, vp_val: Value<'js>| {
                    let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                    let vp = to_js_result(&ctx, parse_viewport_id(&vp_val))?;
                    to_js_result(
                        &ctx,
                        eng.with_engine(|e| e.move_subtree_to_viewport(node, vp)),
                    )
                },
            )?,
        )?;
    }

    // setStyle(node, style)
    {
        let eng = engine.clone();
        ns.set(
            "setStyle",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, node_val: Value<'js>, style_val: Value<'js>| {
                    let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                    let style = to_js_result(&ctx, parse_taffy_style(&style_val))?;
                    to_js_result(&ctx, eng.with_engine(|e| e.set_style(node, style)))
                },
            )?,
        )?;
    }

    // setVisual(node, visual)
    {
        let eng = engine.clone();
        ns.set(
            "setVisual",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, node_val: Value<'js>, visual_val: Value<'js>| {
                    let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                    let visual = to_js_result(&ctx, parse_visual_spec(&eng, &visual_val))?;
                    to_js_result(&ctx, eng.with_engine(|e| e.set_visual(node, visual)))
                },
            )?,
        )?;
    }

    // layout(node) -> { x, y, width, height }
    {
        let eng = engine.clone();
        ns.set(
            "layout",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let l = to_js_result(&ctx, eng.with_engine_ref(|e| e.layout(node).copied()))?;
                let obj = Object::new(ctx)?;
                obj.set("x", l.location.x as f64)?;
                obj.set("y", l.location.y as f64)?;
                obj.set("width", l.size.width as f64)?;
                obj.set("height", l.size.height as f64)?;
                Ok::<_, rquickjs::Error>(obj)
            })?,
        )?;
    }

    // invalidateNodeLayout(node)
    {
        let eng = engine.clone();
        ns.set(
            "invalidateNodeLayout",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                to_js_result(&ctx, eng.with_engine(|e| e.invalidate_node_layout(node)))
            })?,
        )?;
    }

    // invalidateNodeVisual(node, boundsChanged)
    {
        let eng = engine.clone();
        ns.set(
            "invalidateNodeVisual",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, node_val: Value<'js>, bounds_changed: bool| {
                    let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                    to_js_result(
                        &ctx,
                        eng.with_engine(|e| e.invalidate_node_visual(node, bounds_changed)),
                    )
                },
            )?,
        )?;
    }

    // createSlot(kind, initialValue) -> SlotHandle
    {
        let eng = engine.clone();
        ns.set(
            "createSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, kind_str: String, initial_val: Value<'js>| {
                    let kind = to_js_result(&ctx, SlotKind::parse(&kind_str))?;
                    let typed = match kind {
                        SlotKind::Scalar => {
                            let v = to_js_result(&ctx, require_f32(&initial_val, "scalar slot"))?;
                            let s = to_js_result(&ctx, eng.with_engine(|e| Ok(e.create_slot(v))))?;
                            TypedSlot::Scalar(s)
                        }
                        SlotKind::Vec2 => {
                            let v = to_js_result(&ctx, parse_vec2(&initial_val, "vec2 slot"))?;
                            let s = to_js_result(&ctx, eng.with_engine(|e| Ok(e.create_slot(v))))?;
                            TypedSlot::Vec2(s)
                        }
                        SlotKind::Vec4 => {
                            let v = to_js_result(&ctx, parse_vec4(&initial_val, "vec4 slot"))?;
                            let s = to_js_result(&ctx, eng.with_engine(|e| Ok(e.create_slot(v))))?;
                            TypedSlot::Vec4(s)
                        }
                        SlotKind::Matrix => {
                            let v = to_js_result(&ctx, parse_matrix(&initial_val))?;
                            let s = to_js_result(&ctx, eng.with_engine(|e| Ok(e.create_slot(v))))?;
                            TypedSlot::Matrix(s)
                        }
                        SlotKind::Image => {
                            let img = if initial_val.is_undefined() || initial_val.is_null() {
                                None
                            } else {
                                Some(to_js_result(&ctx, eng.extract_image(&initial_val))?)
                            };
                            let s =
                                to_js_result(&ctx, eng.with_engine(|e| Ok(e.create_slot(img))))?;
                            TypedSlot::Image(s)
                        }
                    };
                    match eng.wrap_slot(&ctx, typed) {
                        Ok(val) => Ok(val),
                        Err(err) => {
                            let _ = eng.with_engine(|e| match typed {
                                TypedSlot::Scalar(s) => e.destroy_slot(s),
                                TypedSlot::Vec2(s) => e.destroy_slot(s),
                                TypedSlot::Vec4(s) => e.destroy_slot(s),
                                TypedSlot::Matrix(s) => e.destroy_slot(s),
                                TypedSlot::Image(s) => e.destroy_slot(s),
                            });
                            Err(err)
                        }
                    }
                },
            )?,
        )?;
    }

    // getSlot(slot) -> value
    {
        let eng = engine.clone();
        ns.set(
            "getSlot",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, slot_val: Value<'js>| {
                let slot = to_js_result(&ctx, eng.extract_slot(&slot_val))?;
                match slot {
                    TypedSlot::Scalar(s) => {
                        let v = to_js_result(&ctx, eng.with_engine_ref(|e| e.get_slot(s).copied()))?;
                        Ok(Value::new_float(ctx, v as f64))
                    }
                    TypedSlot::Vec2(s) => {
                        let v = to_js_result(&ctx, eng.with_engine_ref(|e| e.get_slot(s).copied()))?;
                        let arr = Array::new(ctx)?;
                        arr.set(0, v[0] as f64)?;
                        arr.set(1, v[1] as f64)?;
                        Ok(arr.into_value())
                    }
                    TypedSlot::Vec4(s) => {
                        let v = to_js_result(&ctx, eng.with_engine_ref(|e| e.get_slot(s).copied()))?;
                        let arr = Array::new(ctx)?;
                        for (i, c) in v.iter().enumerate() {
                            arr.set(i, *c as f64)?;
                        }
                        Ok(arr.into_value())
                    }
                    TypedSlot::Matrix(s) => {
                        let m = to_js_result(&ctx, eng.with_engine_ref(|e| e.get_slot(s).copied()))?;
                        Ok(matrix_to_js(&ctx, &m)?.into_value())
                    }
                    TypedSlot::Image(s) => {
                        let img = to_js_result(&ctx, eng.with_engine_ref(|e| e.get_slot(s).cloned()))?;
                        match img {
                            Some(i) => eng.wrap_image(&ctx, i),
                            None => Ok(Value::new_null(ctx)),
                        }
                    }
                }
            })?,
        )?;
    }

    // setSlot(slot, value) -> boolean
    {
        let eng = engine.clone();
        ns.set(
            "setSlot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, slot_val: Value<'js>, val: Value<'js>| {
                    let slot = to_js_result(&ctx, eng.extract_slot(&slot_val))?;
                    match slot {
                        TypedSlot::Scalar(s) => {
                            let v = to_js_result(&ctx, require_f32(&val, "scalar slot"))?;
                            to_js_result(&ctx, eng.with_engine(|e| e.set_slot(s, v)))
                        }
                        TypedSlot::Vec2(s) => {
                            let v = to_js_result(&ctx, parse_vec2(&val, "vec2 slot"))?;
                            to_js_result(&ctx, eng.with_engine(|e| e.set_slot(s, v)))
                        }
                        TypedSlot::Vec4(s) => {
                            let v = to_js_result(&ctx, parse_vec4(&val, "vec4 slot"))?;
                            to_js_result(&ctx, eng.with_engine(|e| e.set_slot(s, v)))
                        }
                        TypedSlot::Matrix(s) => {
                            let v = to_js_result(&ctx, parse_matrix(&val))?;
                            to_js_result(&ctx, eng.with_engine(|e| e.set_slot(s, v)))
                        }
                        TypedSlot::Image(s) => {
                            let img = if val.is_undefined() || val.is_null() {
                                None
                            } else {
                                Some(to_js_result(&ctx, eng.extract_image(&val))?)
                            };
                            to_js_result(&ctx, eng.with_engine(|e| e.set_slot(s, img)))
                        }
                    }
                },
            )?,
        )?;
    }

    // destroySlot(slot)
    {
        let eng = engine.clone();
        ns.set(
            "destroySlot",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, slot_val: Value<'js>| {
                let (key, slot) = to_js_result(&ctx, eng.extract_slot_with_key(&slot_val))?;
                let res = eng.with_engine(|e| match slot {
                    TypedSlot::Scalar(s) => e.destroy_slot(s),
                    TypedSlot::Vec2(s) => e.destroy_slot(s),
                    TypedSlot::Vec4(s) => e.destroy_slot(s),
                    TypedSlot::Matrix(s) => e.destroy_slot(s),
                    TypedSlot::Image(s) => e.destroy_slot(s),
                });
                to_js_result(&ctx, res)?;
                to_js_result(
                    &ctx,
                    eng.with_resources_mut(|r| {
                        r.remove_slot(key);
                        Ok(())
                    }),
                )
            })?,
        )?;
    }

    // slotCount() -> number
    {
        let eng = engine.clone();
        ns.set(
            "slotCount",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
                let count = to_js_result(&ctx, eng.with_engine_ref(|e| Ok(e.slot_count())))?;
                Ok::<_, rquickjs::Error>(count as f64)
            })?,
        )?;
    }

    // resourceStats() -> EngineResourceStats
    {
        let eng = engine.clone();
        ns.set(
            "resourceStats",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
                let stats = to_js_result(&ctx, eng.resource_stats())?;
                let obj = Object::new(ctx)?;
                obj.set("slots", stats.slots as f64)?;
                obj.set("jsSlots", stats.js_slots as f64)?;
                obj.set("runtimeEffects", stats.runtime_effects as f64)?;
                obj.set("pictures", stats.pictures as f64)?;
                obj.set("reactivePictures", stats.reactive_pictures as f64)?;
                obj.set("reactivePaints", stats.reactive_paints as f64)?;
                obj.set("reactiveFilters", stats.reactive_filters as f64)?;
                Ok::<_, rquickjs::Error>(obj)
            })?,
        )?;
    }

    // withSpatial(viewport, callback) -> T
    {
        let eng = engine;
        ns.set(
            "withSpatial",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, vp_val: Value<'js>, callback: Function<'js>| {
                    let vp = to_js_result(&ctx, parse_viewport_id(&vp_val))?;
                    let _phase = to_js_result(&ctx, eng.enter_phase(EnginePhase::SpatialQuery))?;
                    to_js_result(&ctx, eng.sync_viewport_for_spatial(vp))?;

                    let active = Rc::new(Cell::new(true));
                    let _scope_guard = ScopeActiveGuard {
                        active: Rc::clone(&active),
                    };

                    let snapshot_obj = build_spatial_snapshot_obj(&ctx, eng.clone(), vp, active)?;
                    callback.call::<_, Value<'js>>((snapshot_obj,))
                },
            )?,
        )?;
    }

    Ok(ns)
}

fn check_scope_active<'js>(ctx: &Ctx<'js>, active: &Cell<bool>) -> rquickjs::Result<()> {
    if !active.get() {
        return Err(throw_binding_error(
            ctx,
            BindingError::ExpiredScope("SpatialSnapshot cannot escape withSpatial"),
        ));
    }
    Ok(())
}

fn build_spatial_snapshot_obj<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    viewport: ViewportId,
    active: Rc<Cell<bool>>,
) -> rquickjs::Result<Object<'js>> {
    let snap = Object::new(ctx.clone())?;

    // viewport() -> number
    {
        let act = Rc::clone(&active);
        snap.set(
            "viewport",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
                check_scope_active(&ctx, &act)?;
                Ok::<_, rquickjs::Error>(viewport.0 as f64)
            })?,
        )?;
    }

    // hitTestTop(x, y | point) -> NodeHandle | null
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "hitTestTop",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, x_val: Value<'js>, y_val: Opt<Value<'js>>| {
                    check_scope_active(&ctx, &act)?;
                    let pt = to_js_result(&ctx, parse_point_args(&x_val, y_val.0.as_ref()))?;
                    let hit = to_js_result(
                        &ctx,
                        eng.with_active_spatial(|e| {
                            let s = e.spatial_snapshot(viewport)?;
                            Ok(s.hit_test_top(pt).map(|h| h.node))
                        }),
                    )?;
                    match hit {
                        Some(id) => eng.wrap_node_id(&ctx, id),
                        None => Ok(Null.into_value(ctx)),
                    }
                },
            )?,
        )?;
    }

    // hitTest(x, y | point) -> { node: NodeHandle, localPosition: { x, y } }[]
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "hitTest",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, x_val: Value<'js>, y_val: Opt<Value<'js>>| {
                    check_scope_active(&ctx, &act)?;
                    let pt = to_js_result(&ctx, parse_point_args(&x_val, y_val.0.as_ref()))?;
                    let hits = to_js_result(
                        &ctx,
                        eng.with_active_spatial(|e| {
                            let s = e.spatial_snapshot(viewport)?;
                            Ok(s.hit_test(pt))
                        }),
                    )?;
                    let arr = Array::new(ctx.clone())?;
                    for (i, h) in hits.iter().enumerate() {
                        let entry = Object::new(ctx.clone())?;
                        entry.set("node", eng.wrap_node_id(&ctx, h.node)?)?;
                        let local = Object::new(ctx.clone())?;
                        local.set("x", h.local_position.x as f64)?;
                        local.set("y", h.local_position.y as f64)?;
                        entry.set("localPosition", local)?;
                        arr.set(i, entry)?;
                    }
                    Ok::<_, rquickjs::Error>(arr)
                },
            )?,
        )?;
    }

    // mapPoint(from, to, x, y) -> [x, y]
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "mapPoint",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      from_val: Value<'js>,
                      to_val: Value<'js>,
                      x_val: Value<'js>,
                      y_val: Opt<Value<'js>>| {
                    check_scope_active(&ctx, &act)?;
                    let from = to_js_result(&ctx, parse_opt_node_id(&eng, &from_val))?;
                    let to = to_js_result(&ctx, parse_opt_node_id(&eng, &to_val))?;
                    let pt = to_js_result(&ctx, parse_point_args(&x_val, y_val.0.as_ref()))?;
                    let mapped = to_js_result(
                        &ctx,
                        eng.with_active_spatial(|e| {
                            let s = e.spatial_snapshot(viewport)?;
                            Ok(s.map_point(from, to, pt).map_err(lim_ui_core::EngineError::from)?)
                        }),
                    )?;
                    let arr = Array::new(ctx)?;
                    arr.set(0, mapped.x as f64)?;
                    arr.set(1, mapped.y as f64)?;
                    Ok::<_, rquickjs::Error>(arr)
                },
            )?,
        )?;
    }

    // mapRect(from, to, rect) -> { x, y, width, height }
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "mapRect",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      from_val: Value<'js>,
                      to_val: Value<'js>,
                      rect_val: Value<'js>| {
                    check_scope_active(&ctx, &act)?;
                    let from = to_js_result(&ctx, parse_opt_node_id(&eng, &from_val))?;
                    let to = to_js_result(&ctx, parse_opt_node_id(&eng, &to_val))?;
                    let rect = to_js_result(&ctx, parse_rect(&rect_val, "mapRect.rect"))?;
                    let mapped = to_js_result(
                        &ctx,
                        eng.with_active_spatial(|e| {
                            let s = e.spatial_snapshot(viewport)?;
                            Ok(s.map_rect(from, to, rect).map_err(lim_ui_core::EngineError::from)?)
                        }),
                    )?;
                    rect_to_js(&ctx, mapped)
                },
            )?,
        )?;
    }

    // worldMatrix(node) -> number[] (9-element row-major Skia 3x3 matrix)
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "worldMatrix",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                check_scope_active(&ctx, &act)?;
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let matrix = to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.world_matrix(node)
                            .map_err(lim_ui_core::EngineError::from)?)
                    }),
                )?;
                matrix_to_js(&ctx, &matrix)
            })?,
        )?;
    }

    // worldRect(node) -> { x, y, width, height }
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "worldRect",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                check_scope_active(&ctx, &act)?;
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let rect = to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let l = *e.layout(node)?;
                        let local = sk::Rect::from_wh(l.size.width, l.size.height);
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.map_rect(Some(node), None, local)
                            .map_err(lim_ui_core::EngineError::from)?)
                    }),
                )?;
                rect_to_js(&ctx, rect)
            })?,
        )?;
    }

    // version() -> number
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "version",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
                check_scope_active(&ctx, &act)?;
                let ver = to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.version())
                    }),
                )?;
                Ok::<_, rquickjs::Error>(ver as f64)
            })?,
        )?;
    }

    // spatialVersion() -> number
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "spatialVersion",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
                check_scope_active(&ctx, &act)?;
                let ver = to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.version())
                    }),
                )?;
                Ok::<_, rquickjs::Error>(ver as f64)
            })?,
        )?;
    }

    // contains(node) -> boolean
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "contains",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                check_scope_active(&ctx, &act)?;
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.contains(node))
                    }),
                )
            })?,
        )?;
    }

    // visualParent(node) -> NodeHandle | null
    {
        let eng = engine.clone();
        let act = Rc::clone(&active);
        snap.set(
            "visualParent",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                check_scope_active(&ctx, &act)?;
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let p = to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.visual_parent(node).map_err(lim_ui_core::EngineError::from)?)
                    }),
                )?;
                match p {
                    Some(id) => eng.wrap_node_id(&ctx, id),
                    None => Ok(Null.into_value(ctx)),
                }
            })?,
        )?;
    }

    // visualPath(node) -> NodeHandle[]
    {
        let eng = engine;
        let act = active;
        snap.set(
            "visualPath",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node_val: Value<'js>| {
                check_scope_active(&ctx, &act)?;
                let node = to_js_result(&ctx, eng.extract_node_id(&node_val))?;
                let path = to_js_result(
                    &ctx,
                    eng.with_active_spatial(|e| {
                        let s = e.spatial_snapshot(viewport)?;
                        Ok(s.visual_path(node).map_err(lim_ui_core::EngineError::from)?)
                    }),
                )?;
                nodes_to_js_array(&ctx, &eng, &path)
            })?,
        )?;
    }

    Ok(snap)
}
