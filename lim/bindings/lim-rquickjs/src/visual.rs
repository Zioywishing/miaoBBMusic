//! Conversion from native JS `VisualSpec` / `DrawOp` objects to `lim_ui_core::VisualSpec`.

use lim_ui_core::{
    BoundsPolicy, ClipScope, Dependency, DrawOp, HitMode, ImageSource, NodeShape, Portal, Prop,
    Reactive, SaveLayerSpec, Slot, VisualSpec, skia_safe as sk,
};
use rquickjs::{Class, Object, Value};

use crate::error::BindingError;
use crate::handle::{
    EngineHandle, JsImageHandle, JsReactiveImageFilterHandle, JsReactivePaintHandle,
    JsReactivePictureHandle, JsSlotHandle,
};
use crate::skia_api::{
    get_opt_tile_mode, parse_matrix, parse_path, parse_rect, parse_rrect_from_obj,
    parse_sampling_options, parse_static_paint, require_f32,
};

/// Parses a JS `VisualSpec` object into `lim_ui_core::VisualSpec`.
pub(crate) fn parse_visual_spec(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<VisualSpec, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(VisualSpec::default());
    }
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "VisualSpec object",
            format!("{:?}", val.type_of()),
        ));
    };

    let mut spec = VisualSpec::default();

    for entry in obj.props::<String, Value<'_>>() {
        let (key, prop_val) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if prop_val.is_undefined() {
            continue;
        }
        match key.as_str() {
            "shape" => {
                if !prop_val.is_null() {
                    spec.shape = parse_node_shape_reactive(engine, &prop_val)?;
                }
            }
            "clip" => {
                if !prop_val.is_null() {
                    spec.clip = parse_clip_scope(&prop_val)?;
                }
            }
            "hit" => {
                if !prop_val.is_null() {
                    spec.hit = parse_hit_mode(&prop_val)?;
                }
            }
            "zIndex" => {
                if !prop_val.is_null() {
                    spec.z_index = parse_i32(&prop_val, "zIndex")?;
                }
            }
            "portal" => {
                spec.portal = if prop_val.is_null() {
                    None
                } else {
                    Some(parse_portal(engine, &prop_val)?)
                };
            }
            "transform" => {
                spec.transform = if prop_val.is_null() {
                    Prop::Static(sk::Matrix::new_identity())
                } else if Class::<JsSlotHandle>::from_value(&prop_val).is_ok() {
                    Prop::Slot(engine.extract_slot_matrix(&prop_val)?)
                } else {
                    Prop::Static(parse_matrix(&prop_val)?)
                };
            }
            "transformBounds" => {
                if !prop_val.is_null() {
                    spec.transform_bounds = parse_bounds_policy(&prop_val)?;
                }
            }
            "scroll" => {
                spec.scroll = if prop_val.is_null() {
                    None
                } else {
                    Some(engine.extract_slot_vec2(&prop_val)?)
                };
            }
            "layer" => {
                spec.layer = if prop_val.is_null() {
                    None
                } else {
                    Some(parse_save_layer_spec(engine, &prop_val)?)
                };
            }
            "underlay" => {
                if !prop_val.is_null() {
                    spec.underlay = parse_draw_ops(engine, &prop_val, "underlay")?;
                }
            }
            "content" => {
                if !prop_val.is_null() {
                    spec.content = parse_draw_ops(engine, &prop_val, "content")?;
                }
            }
            "overlay" => {
                if !prop_val.is_null() {
                    spec.overlay = parse_draw_ops(engine, &prop_val, "overlay")?;
                }
            }
            other => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown VisualSpec property '{other}'"
                )));
            }
        }
    }

    Ok(spec)
}

fn parse_i32(val: &Value<'_>, field: &str) -> Result<i32, BindingError> {
    if let Some(i) = val.as_int() {
        return Ok(i);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= i32::MIN as f64
        && f <= i32::MAX as f64
    {
        return Ok(f as i32);
    }
    Err(BindingError::type_mismatch(
        "integer",
        format!("{:?} for '{field}'", val.type_of()),
    ))
}

fn parse_non_negative_f32(val: &Value<'_>, field: &str) -> Result<f32, BindingError> {
    let n = require_f32(val, field)?;
    if n < 0.0 {
        return Err(BindingError::invalid_spec(format!(
            "'{field}' must be >= 0, got {n}"
        )));
    }
    Ok(n)
}

#[derive(Clone, Copy)]
enum SelfRRectScalar {
    Static(f32),
    Slot(Slot<f32>),
}

impl SelfRRectScalar {
    fn resolve(self, ctx: &lim_ui_core::ResolveCtx<'_>) -> Result<f32, lim_ui_core::ResolveError> {
        match self {
            Self::Static(v) => Ok(v),
            Self::Slot(slot) => {
                let v = *ctx.read(slot)?;
                Ok(if v.is_finite() { v.max(0.0) } else { 0.0 })
            }
        }
    }
}

fn parse_self_rrect_scalar(
    engine: &EngineHandle,
    val: &Value<'_>,
    field: &str,
) -> Result<SelfRRectScalar, BindingError> {
    if Class::<JsSlotHandle>::from_value(val).is_ok() {
        Ok(SelfRRectScalar::Slot(engine.extract_slot_scalar(val)?))
    } else {
        Ok(SelfRRectScalar::Static(parse_non_negative_f32(val, field)?))
    }
}

fn push_unique_scalar_dep(deps: &mut Vec<Dependency>, src: SelfRRectScalar) {
    if let SelfRRectScalar::Slot(s) = src {
        let dep = Dependency::from(s);
        if !deps.contains(&dep) {
            deps.push(dep);
        }
    }
}

fn parse_self_rrect_reactive_from_obj(
    engine: &EngineHandle,
    obj: &Object<'_>,
) -> Result<Reactive<NodeShape>, BindingError> {
    let inset_val: Value<'_> = obj
        .get("inset")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let inset = if inset_val.is_undefined() || inset_val.is_null() {
        0.0
    } else {
        parse_non_negative_f32(&inset_val, "selfRRect.inset")?
    };

    let radii_val: Value<'_> = obj
        .get("radii")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !radii_val.is_undefined() && !radii_val.is_null() {
        let Some(arr) = radii_val.as_array() else {
            return Err(BindingError::type_mismatch(
                "radii (number | SlotHandle<'scalar'>)[8]",
                format!("{:?}", radii_val.type_of()),
            ));
        };
        if arr.len() != 8 {
            return Err(BindingError::invalid_spec(
                "selfRRect.radii must have 8 entries [tlx, tly, trx, try, brx, bry, blx, bly]",
            ));
        }
        let mut r = [SelfRRectScalar::Static(0.0); 8];
        let mut deps = Vec::new();
        for (i, slot) in r.iter_mut().enumerate() {
            let v: Value<'_> = arr.get(i).map_err(|e| BindingError::Js(e.to_string()))?;
            let parsed = parse_self_rrect_scalar(engine, &v, "selfRRect.radii")?;
            push_unique_scalar_dep(&mut deps, parsed);
            *slot = parsed;
        }
        if deps.is_empty() {
            let vals = r.map(|s| match s {
                SelfRRectScalar::Static(v) => v,
                SelfRRectScalar::Slot(_) => 0.0,
            });
            let corners = [
                sk::Vector::new(vals[0], vals[1]),
                sk::Vector::new(vals[2], vals[3]),
                sk::Vector::new(vals[4], vals[5]),
                sk::Vector::new(vals[6], vals[7]),
            ];
            return Ok(Reactive::Static(NodeShape::self_rrect_inset(corners, inset)));
        }
        return Ok(Reactive::dynamic(deps, move |ctx| {
            let corners = [
                sk::Vector::new(r[0].resolve(ctx)?, r[1].resolve(ctx)?),
                sk::Vector::new(r[2].resolve(ctx)?, r[3].resolve(ctx)?),
                sk::Vector::new(r[4].resolve(ctx)?, r[5].resolve(ctx)?),
                sk::Vector::new(r[6].resolve(ctx)?, r[7].resolve(ctx)?),
            ];
            Ok(NodeShape::self_rrect_inset(corners, inset))
        }));
    }

    let radius_val: Value<'_> = obj
        .get("radius")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !radius_val.is_undefined() && !radius_val.is_null() {
        return match parse_self_rrect_scalar(engine, &radius_val, "selfRRect.radius")? {
            SelfRRectScalar::Static(r) => {
                Ok(Reactive::Static(NodeShape::self_rrect_inset([sk::Vector::new(r, r); 4], inset)))
            }
            SelfRRectScalar::Slot(slot) => Ok(Reactive::dynamic([Dependency::from(slot)], move |ctx| {
                let raw = *ctx.read(slot)?;
                let r = if raw.is_finite() { raw.max(0.0) } else { 0.0 };
                Ok(NodeShape::self_rrect_inset([sk::Vector::new(r, r); 4], inset))
            })),
        };
    }

    let rx_val: Value<'_> = obj.get("rx").map_err(|e| BindingError::Js(e.to_string()))?;
    let rx = if rx_val.is_undefined() || rx_val.is_null() {
        SelfRRectScalar::Static(0.0)
    } else {
        parse_self_rrect_scalar(engine, &rx_val, "selfRRect.rx")?
    };
    let ry_val: Value<'_> = obj.get("ry").map_err(|e| BindingError::Js(e.to_string()))?;
    let ry = if ry_val.is_undefined() || ry_val.is_null() {
        rx
    } else {
        parse_self_rrect_scalar(engine, &ry_val, "selfRRect.ry")?
    };
    let mut deps = Vec::with_capacity(2);
    push_unique_scalar_dep(&mut deps, rx);
    push_unique_scalar_dep(&mut deps, ry);
    if deps.is_empty() {
        let (x, y) = match (rx, ry) {
            (SelfRRectScalar::Static(x), SelfRRectScalar::Static(y)) => (x, y),
            _ => (0.0, 0.0),
        };
        return Ok(Reactive::Static(NodeShape::self_rrect_inset(
            [sk::Vector::new(x, y); 4],
            inset,
        )));
    }
    Ok(Reactive::dynamic(deps, move |ctx| {
        let x = rx.resolve(ctx)?;
        let y = ry.resolve(ctx)?;
        Ok(NodeShape::self_rrect_inset([sk::Vector::new(x, y); 4], inset))
    }))
}

enum SlotRRectRadius {
    Capsule,
    Static(f32),
    Slot(Slot<f32>),
}

fn parse_slot_rrect_from_obj(
    engine: &EngineHandle,
    obj: &Object<'_>,
) -> Result<Reactive<NodeShape>, BindingError> {
    let rect_val: Value<'_> = obj
        .get("rect")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if rect_val.is_undefined() || rect_val.is_null() {
        return Err(BindingError::invalid_spec(
            "SlotRRect requires SlotHandle<'vec4'> 'rect'",
        ));
    }
    let rect_slot = engine.extract_slot_vec4(&rect_val)?;

    let radius_val: Value<'_> = obj
        .get("radius")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let radius_src = if radius_val.is_undefined() || radius_val.is_null() {
        SlotRRectRadius::Capsule
    } else if Class::<JsSlotHandle>::from_value(&radius_val).is_ok() {
        SlotRRectRadius::Slot(engine.extract_slot_scalar(&radius_val)?)
    } else {
        SlotRRectRadius::Static(parse_non_negative_f32(&radius_val, "slotRRect.radius")?)
    };

    let inset_val: Value<'_> = obj
        .get("inset")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let inset = if inset_val.is_undefined() || inset_val.is_null() {
        0.0
    } else {
        parse_non_negative_f32(&inset_val, "slotRRect.inset")?
    };

    let mut deps = Vec::with_capacity(2);
    deps.push(Dependency::from(rect_slot));
    if let SlotRRectRadius::Slot(r_slot) = radius_src {
        deps.push(Dependency::from(r_slot));
    }

    Ok(Reactive::dynamic(deps, move |ctx| {
        let [x, y, w, h] = *ctx.read(rect_slot)?;
        if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() {
            return Ok(NodeShape::RRect(sk::RRect::new_empty()));
        }
        let ix = x + inset;
        let iy = y + inset;
        let iw = w - 2.0 * inset;
        let ih = h - 2.0 * inset;
        if !ix.is_finite()
            || !iy.is_finite()
            || !iw.is_finite()
            || !ih.is_finite()
            || iw <= 0.0
            || ih <= 0.0
        {
            return Ok(NodeShape::RRect(sk::RRect::new_empty()));
        }
        let raw_r = match radius_src {
            SlotRRectRadius::Capsule => w.min(h) * 0.5,
            SlotRRectRadius::Static(r) => r,
            SlotRRectRadius::Slot(r_slot) => {
                let v = *ctx.read(r_slot)?;
                if v.is_finite() { v.max(0.0) } else { 0.0 }
            }
        };
        let r = (raw_r - inset).clamp(0.0, iw.min(ih) * 0.5);
        Ok(NodeShape::RRect(sk::RRect::new_rect_xy(
            sk::Rect::from_xywh(ix, iy, iw, ih),
            r,
            r,
        )))
    }))
}

fn parse_node_shape_reactive(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<Reactive<NodeShape>, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "NodeShape object",
            format!("{:?}", val.type_of()),
        ));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::invalid_spec(
            "NodeShape requires string 'kind' ('SelfBox'|'SelfRRect'|'Rect'|'RRect'|'Path'|'SlotRRect')",
        )
    })?;
    if kind == "SelfRRect" {
        return parse_self_rrect_reactive_from_obj(engine, obj);
    }
    if kind == "SlotRRect" {
        return parse_slot_rrect_from_obj(engine, obj);
    }
    Ok(Reactive::Static(parse_node_shape(val)?))
}

fn parse_node_shape(val: &Value<'_>) -> Result<NodeShape, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "NodeShape object",
            format!("{:?}", val.type_of()),
        ));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::invalid_spec(
            "NodeShape requires string 'kind' ('SelfBox'|'SelfRRect'|'Rect'|'RRect'|'Path')",
        )
    })?;
    match kind.as_str() {
        "SelfBox" => Ok(NodeShape::SelfBox),
        "Rect" => {
            let rv: Value<'_> = obj.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(NodeShape::Rect(parse_rect(&rv, "shape.rect")?))
        }
        "RRect" => Ok(NodeShape::RRect(parse_rrect_from_obj(obj)?)),
        "Path" => {
            let pv: Value<'_> = obj.get("path").map_err(|e| BindingError::Js(e.to_string()))?;
            if pv.is_undefined() || pv.is_null() {
                Ok(NodeShape::Path(parse_path(val)?))
            } else {
                Ok(NodeShape::Path(parse_path(&pv)?))
            }
        }
        other => Err(BindingError::invalid_spec(format!(
            "unknown NodeShape kind '{other}'"
        ))),
    }
}

fn parse_clip_scope(val: &Value<'_>) -> Result<ClipScope, BindingError> {
    let s = val
        .as_string()
        .ok_or_else(|| BindingError::type_mismatch("ClipScope string", format!("{:?}", val.type_of())))?
        .to_string()
        .map_err(|e| BindingError::Js(e.to_string()))?;
    match s.as_str() {
        "None" => Ok(ClipScope::None),
        "Self" | "Content" => Ok(ClipScope::Content),
        "Children" => Ok(ClipScope::Children),
        "All" | "ContentAndChildren" => Ok(ClipScope::ContentAndChildren),
        other => Err(BindingError::invalid_spec(format!(
            "unknown ClipScope '{other}'"
        ))),
    }
}

fn parse_hit_mode(val: &Value<'_>) -> Result<HitMode, BindingError> {
    let s = val
        .as_string()
        .ok_or_else(|| BindingError::type_mismatch("HitMode string", format!("{:?}", val.type_of())))?
        .to_string()
        .map_err(|e| BindingError::Js(e.to_string()))?;
    match s.as_str() {
        "Auto" | "SelfOnly" | "Opaque" => Ok(HitMode::Auto),
        "PassThrough" | "PassThroughSelf" => Ok(HitMode::PassThroughSelf),
        "None" | "IgnoreSubtree" => Ok(HitMode::IgnoreSubtree),
        other => Err(BindingError::invalid_spec(format!(
            "unknown HitMode '{other}'"
        ))),
    }
}

fn parse_portal(engine: &EngineHandle, val: &Value<'_>) -> Result<Portal, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "Portal object ({ target, anchor? })",
            format!("{:?}", val.type_of()),
        ));
    };
    let target_val: Value<'_> = obj
        .get("target")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let target = engine.extract_node_id(&target_val)?;
    let anchor_val: Value<'_> = obj
        .get("anchor")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let anchor = if anchor_val.is_undefined() || anchor_val.is_null() {
        None
    } else {
        Some(engine.extract_node_id(&anchor_val)?)
    };
    Ok(Portal { target, anchor })
}

pub(crate) fn parse_bounds_policy(val: &Value<'_>) -> Result<BoundsPolicy, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(BoundsPolicy::Auto);
    }
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "BoundsPolicy object",
            format!("{:?}", val.type_of()),
        ));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::invalid_spec("BoundsPolicy requires string 'kind' ('Auto'|'Envelope'|'Unbounded')")
    })?;
    match kind.as_str() {
        "Auto" => Ok(BoundsPolicy::Auto),
        "Envelope" => {
            let rv: Value<'_> = obj.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
            Ok(BoundsPolicy::Envelope(parse_rect(&rv, "BoundsPolicy.rect")?))
        }
        "Unbounded" => Ok(BoundsPolicy::Unbounded),
        other => Err(BindingError::invalid_spec(format!(
            "unknown BoundsPolicy kind '{other}'"
        ))),
    }
}

fn parse_paint_or_reactive(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<Reactive<sk::Paint>, BindingError> {
    if Class::<JsReactivePaintHandle>::from_value(val).is_ok() {
        let key = engine.extract_reactive_paint_key(val)?;
        let spec = engine.with_resources_ref(|res| {
            res.reactive_paints
                .get(key)
                .cloned()
                .ok_or(BindingError::InvalidHandle(
                    "ReactivePaintHandle has been destroyed",
                ))
        })?;
        return spec.build_reactive();
    }
    Ok(Reactive::Static(parse_static_paint(val)?))
}

fn parse_reactive_filter(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<Reactive<sk::ImageFilter>, BindingError> {
    if Class::<JsReactiveImageFilterHandle>::from_value(val).is_ok() {
        let key = engine.extract_reactive_filter_key(val)?;
        let spec = engine.with_resources_ref(|res| {
            res.reactive_filters
                .get(key)
                .cloned()
                .ok_or(BindingError::InvalidHandle(
                    "ReactiveImageFilterHandle has been destroyed",
                ))
        })?;
        return spec.build_reactive();
    }
    Err(BindingError::type_mismatch(
        "ReactiveImageFilterHandle (created via skia.bindBackdropFilter)",
        format!("{:?}", val.type_of()),
    ))
}

fn parse_save_layer_spec(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<SaveLayerSpec, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "SaveLayerSpec object",
            format!("{:?}", val.type_of()),
        ));
    };
    let mut layer = SaveLayerSpec::default();

    let opacity_val: Value<'_> = obj
        .get("opacity")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !opacity_val.is_undefined() && !opacity_val.is_null() {
        layer.opacity = if Class::<JsSlotHandle>::from_value(&opacity_val).is_ok() {
            Prop::Slot(engine.extract_slot_scalar(&opacity_val)?)
        } else {
            Prop::Static(require_f32(&opacity_val, "layer.opacity")?)
        };
    }

    let paint_val: Value<'_> = obj
        .get("paint")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !paint_val.is_undefined() && !paint_val.is_null() {
        layer.paint = Some(parse_paint_or_reactive(engine, &paint_val)?);
    }

    let backdrop_val: Value<'_> = obj
        .get("backdrop")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !backdrop_val.is_undefined() && !backdrop_val.is_null() {
        layer.backdrop = Some(parse_reactive_filter(engine, &backdrop_val)?);
    }

    let tm_val: Value<'_> = obj
        .get("backdropTileMode")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !tm_val.is_undefined() && !tm_val.is_null() {
        layer.backdrop_tile_mode = crate::skia_api::parse_tile_mode(&tm_val, sk::TileMode::Clamp)?;
    } else {
        layer.backdrop_tile_mode = get_opt_tile_mode(obj, "tileMode", sk::TileMode::Clamp)?;
    }

    let bh_val: Value<'_> = obj
        .get("boundsHint")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !bh_val.is_undefined() && !bh_val.is_null() {
        layer.bounds_hint = Some(parse_rect(&bh_val, "layer.boundsHint")?);
    }

    let bounds_val: Value<'_> = obj
        .get("bounds")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !bounds_val.is_undefined() && !bounds_val.is_null() {
        layer.bounds = parse_bounds_policy(&bounds_val)?;
    }

    Ok(layer)
}

fn parse_draw_ops(
    engine: &EngineHandle,
    val: &Value<'_>,
    stage_name: &str,
) -> Result<Vec<DrawOp>, BindingError> {
    let Some(arr) = val.as_array() else {
        return Err(BindingError::type_mismatch(
            "DrawOp array",
            format!("{:?} for '{stage_name}'", val.type_of()),
        ));
    };
    let mut ops = Vec::with_capacity(arr.len());
    for item in arr.iter::<Value<'_>>() {
        let v = item.map_err(|e| BindingError::Js(e.to_string()))?;
        let Some(obj) = v.as_object() else {
            return Err(BindingError::type_mismatch(
                "DrawOp object",
                format!("{:?}", v.type_of()),
            ));
        };
        ops.push(parse_single_draw_op(engine, obj)?);
    }
    Ok(ops)
}

fn parse_single_draw_op(engine: &EngineHandle, obj: &Object<'_>) -> Result<DrawOp, BindingError> {
    let op: String = obj.get("op").map_err(|_| {
        BindingError::invalid_spec("DrawOp requires string 'op' ('shape'|'image'|'picture'|'backdrop')")
    })?;
    let bounds_val: Value<'_> = obj
        .get("bounds")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let bounds = parse_bounds_policy(&bounds_val)?;

    match op.as_str() {
        "shape" => {
            let geom_val: Value<'_> = obj
                .get("geometry")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let geometry = if geom_val.is_undefined() || geom_val.is_null() {
                None
            } else {
                Some(parse_node_shape_reactive(engine, &geom_val)?)
            };
            let paint_val: Value<'_> = obj
                .get("paint")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            if paint_val.is_undefined() || paint_val.is_null() {
                return Err(BindingError::invalid_spec("shape DrawOp requires 'paint'"));
            }
            let paint = parse_paint_or_reactive(engine, &paint_val)?;
            Ok(DrawOp::Shape {
                geometry,
                paint,
                bounds,
            })
        }
        "image" => {
            let src_val: Value<'_> = obj
                .get("source")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let image = if Class::<JsSlotHandle>::from_value(&src_val).is_ok() {
                ImageSource::Slot(engine.extract_slot_image(&src_val)?)
            } else if Class::<JsImageHandle>::from_value(&src_val).is_ok() {
                ImageSource::Static(engine.extract_image(&src_val)?)
            } else {
                return Err(BindingError::type_mismatch(
                    "SlotHandle<'image'> or ImageHandle",
                    format!("{:?}", src_val.type_of()),
                ));
            };

            let src_rect_val: Value<'_> = obj
                .get("src")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let src = if src_rect_val.is_undefined() || src_rect_val.is_null() {
                None
            } else if let Some(sobj) = src_rect_val.as_object() {
                let rv: Value<'_> = sobj.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
                let rect = if rv.is_undefined() || rv.is_null() {
                    parse_rect(&src_rect_val, "image.src")?
                } else {
                    parse_rect(&rv, "image.src.rect")?
                };
                let c_val: Value<'_> = sobj
                    .get("constraint")
                    .map_err(|e| BindingError::Js(e.to_string()))?;
                let constraint = if let Some(cs) = c_val.as_string() {
                    match cs.to_string().map_err(|e| BindingError::Js(e.to_string()))?.as_str() {
                        "strict" | "Strict" => sk::canvas::SrcRectConstraint::Strict,
                        "fast" | "Fast" => sk::canvas::SrcRectConstraint::Fast,
                        other => {
                            return Err(BindingError::invalid_spec(format!(
                                "unknown SrcRectConstraint '{other}'"
                            )));
                        }
                    }
                } else {
                    sk::canvas::SrcRectConstraint::Fast
                };
                Some((rect, constraint))
            } else {
                Some((
                    parse_rect(&src_rect_val, "image.src")?,
                    sk::canvas::SrcRectConstraint::Fast,
                ))
            };

            let dst_val: Value<'_> = obj.get("dst").map_err(|e| BindingError::Js(e.to_string()))?;
            let dst = if dst_val.is_undefined() || dst_val.is_null() {
                None
            } else {
                Some(Reactive::Static(parse_rect(&dst_val, "image.dst")?))
            };

            let samp_val: Value<'_> = obj
                .get("sampling")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let sampling = parse_sampling_options(
                &samp_val,
                sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
            )?;

            let paint_val: Value<'_> = obj
                .get("paint")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let paint = if paint_val.is_undefined() || paint_val.is_null() {
                None
            } else {
                Some(parse_paint_or_reactive(engine, &paint_val)?)
            };

            Ok(DrawOp::Image {
                image,
                src,
                dst,
                sampling,
                paint,
                bounds,
            })
        }
        "picture" => {
            let h_val: Value<'_> = obj
                .get("handle")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let picture = if Class::<JsReactivePictureHandle>::from_value(&h_val).is_ok() {
                let key = engine.extract_reactive_picture_key(&h_val)?;
                let factory = engine.with_resources_ref(|res| {
                    res.reactive_pictures.get(key).cloned().ok_or(
                        BindingError::InvalidHandle("ReactivePictureHandle has been destroyed"),
                    )
                })?;
                factory()
            } else {
                let key = engine.extract_picture_key(&h_val)?;
                let pic = engine.with_resources_ref(|res| {
                    res.pictures.get(key).cloned().ok_or(
                        BindingError::InvalidHandle("PictureHandle has been destroyed"),
                    )
                })?;
                Reactive::Static(pic)
            };

            let mat_val: Value<'_> = obj
                .get("matrix")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let matrix = if mat_val.is_undefined() || mat_val.is_null() {
                None
            } else if Class::<JsSlotHandle>::from_value(&mat_val).is_ok() {
                Some(Prop::Slot(engine.extract_slot_matrix(&mat_val)?))
            } else {
                Some(Prop::Static(parse_matrix(&mat_val)?))
            };

            let paint_val: Value<'_> = obj
                .get("paint")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let paint = if paint_val.is_undefined() || paint_val.is_null() {
                None
            } else {
                Some(parse_paint_or_reactive(engine, &paint_val)?)
            };

            Ok(DrawOp::Picture {
                picture,
                matrix,
                paint,
                bounds,
            })
        }
        "backdrop" => {
            let filter_val: Value<'_> = obj
                .get("filter")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let filter = parse_reactive_filter(engine, &filter_val)?;
            let tile_mode = get_opt_tile_mode(obj, "tileMode", sk::TileMode::Clamp)?;
            Ok(DrawOp::Backdrop {
                filter,
                tile_mode,
                bounds,
            })
        }
        other => Err(BindingError::invalid_spec(format!(
            "unknown DrawOp '{other}'"
        ))),
    }
}
