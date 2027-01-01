//! Independent QuickJS adapter for `lim-scroll` + `lim-scroll-store` (static registration at
//! app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs`, `lim-scroll`, and `lim-scroll-store`.
//! - Installs global `__lim_scroll` via [`install`].
//! - Delegates all retained controller state and 120Hz pure-Rust physics/slot synchronization to
//!   [`lim_scroll_store::ScrollStore`], sharing the exact same store across script and Rust host
//!   interaction layers.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_rquickjs::lim_ui_core::NodeId;
use lim_rquickjs::rquickjs::function::{Opt, Rest, This};
use lim_rquickjs::rquickjs::{Array, Ctx, Exception, Function, Object, Value};
use lim_rquickjs::{BindingError, EngineHandle};
use lim_scroll::{OverscrollBehavior, ScrollAxes, ScrollConfig, ScrollPhysics};
pub use lim_scroll_store::{
    DEFAULT_PULL_PROGRESS_DISTANCE, PullOverscrollConfig, ScrollAxis, ScrollBinding,
    ScrollChangeReason, ScrollDerivedSource, ScrollStateEvent, ScrollStateSnapshot, ScrollStore,
    ScrollStoreError, ScrollTransformSpec,
};

/// Backwards-compatible alias for [`ScrollStore`].
pub type ScrollAdapterStore = ScrollStore;

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(
    ctx: &Ctx<'js>,
    res: Result<T, BindingError>,
) -> lim_rquickjs::rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn require_threshold(val: &Value<'_>, field: &str) -> Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        i as f64
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!(
            "TypeMismatch: expected number for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if raw.is_nan() || raw < 0.0 {
        return Err(format!(
            "InvalidSpec: '{field}' must be non-negative (or +Infinity)"
        ));
    }
    if raw.is_infinite() {
        return Ok(f32::INFINITY);
    }
    let f = raw as f32;
    if !f.is_finite() {
        return Ok(f32::INFINITY);
    }
    Ok(f)
}

fn require_f32(val: &Value<'_>, field: &str) -> Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        i as f64
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!(
            "TypeMismatch: expected number for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    let f = raw as f32;
    if !f.is_finite() {
        return Err(format!("InvalidSpec: '{field}' overflowed f32"));
    }
    Ok(f)
}

fn get_req_f32(obj: &Object<'_>, field: &str) -> Result<f32, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    require_f32(&val, field)
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_vec2(val: &Value<'_>, field: &str) -> Result<[f32; 2], String> {
    let Some(arr) = val.as_array() else {
        return Err(format!(
            "TypeMismatch: expected [number, number] for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if arr.len() != 2 {
        return Err(format!(
            "InvalidSpec: '{field}' must have length 2, got {}",
            arr.len()
        ));
    }
    let v0: Value<'_> = arr.get(0).map_err(|e| format!("JsError: {e}"))?;
    let v1: Value<'_> = arr.get(1).map_err(|e| format!("JsError: {e}"))?;
    Ok([require_f32(&v0, field)?, require_f32(&v1, field)?])
}

fn parse_overscroll(val: &Value<'_>) -> Result<OverscrollBehavior, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(OverscrollBehavior::Clamp);
    }
    if let Some(s) = val.as_string() {
        let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        return match name.as_str() {
            "clamp" => Ok(OverscrollBehavior::Clamp),
            other => Err(format!(
                "InvalidSpec: unsupported overscroll '{other}'; expected 'clamp' or {{ damped }}"
            )),
        };
    }
    if let Some(obj) = val.as_object() {
        let damped_val: Value<'_> = obj.get("damped").map_err(|e| format!("JsError: {e}"))?;
        let Some(damped) = damped_val.as_object() else {
            return Err("InvalidSpec: overscroll object must contain 'damped'".to_string());
        };
        let resistance = get_req_f32(damped, "resistance")?;
        let stiffness = get_req_f32(damped, "stiffness")?;
        let damping = get_req_f32(damped, "damping")?;
        return Ok(OverscrollBehavior::Damped {
            resistance,
            stiffness,
            damping,
        });
    }
    Err(format!(
        "TypeMismatch: expected 'clamp' or {{ damped }} for 'overscroll', got {:?}",
        val.type_of()
    ))
}

fn parse_physics(val: &Value<'_>) -> Result<ScrollPhysics, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(ScrollPhysics::None);
    }
    if let Some(s) = val.as_string() {
        let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        return match name.as_str() {
            "none" => Ok(ScrollPhysics::None),
            other => Err(format!(
                "InvalidSpec: unsupported physics '{other}'; expected 'none', {{ inertia }}, or {{ pageSnap }}"
            )),
        };
    }
    if let Some(obj) = val.as_object() {
        let inertia_val: Value<'_> = obj.get("inertia").map_err(|e| format!("JsError: {e}"))?;
        if !inertia_val.is_undefined() && !inertia_val.is_null() {
            let Some(inertia) = inertia_val.as_object() else {
                return Err("TypeMismatch: expected object for 'physics.inertia'".to_string());
            };
            let deceleration = get_req_f32(inertia, "deceleration")?;
            let min_velocity = get_req_f32(inertia, "minVelocity")?;
            return Ok(ScrollPhysics::Inertia {
                deceleration,
                min_velocity,
            });
        }
        let page_snap_val: Value<'_> = obj.get("pageSnap").map_err(|e| format!("JsError: {e}"))?;
        if !page_snap_val.is_undefined() && !page_snap_val.is_null() {
            let Some(ps) = page_snap_val.as_object() else {
                return Err("TypeMismatch: expected object for 'physics.pageSnap'".to_string());
            };
            let page_size_val: Value<'_> =
                ps.get("pageSize").map_err(|e| format!("JsError: {e}"))?;
            let page_size = parse_vec2(&page_size_val, "pageSize")?;
            let stiffness = get_req_f32(ps, "stiffness")?;
            let damping = get_req_f32(ps, "damping")?;
            let projection_secs = get_req_f32(ps, "projectionSecs")?;
            return Ok(ScrollPhysics::PageSnap {
                page_size,
                stiffness,
                damping,
                projection_secs,
            });
        }
        return Err(
            "InvalidSpec: physics object must contain 'inertia' or 'pageSnap'".to_string(),
        );
    }
    Err(format!(
        "TypeMismatch: expected 'none', {{ inertia }}, or {{ pageSnap }} for 'physics', got {:?}",
        val.type_of()
    ))
}

struct ParsedCreateConfig {
    config: ScrollConfig,
    node: Option<NodeId>,
    auto_bounds: bool,
    initial_offset: Option<[f32; 2]>,
    pull: Option<(PullOverscrollConfig, bool)>,
}

fn parse_axis(val: &Value<'_>, field: &str) -> Result<ScrollAxis, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected 'x' or 'y' for '{field}', got {:?}",
            val.type_of()
        ));
    };
    let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    match name.as_str() {
        "x" | "horizontal" => Ok(ScrollAxis::X),
        "y" | "vertical" => Ok(ScrollAxis::Y),
        other => Err(format!(
            "InvalidSpec: unsupported axis '{other}' for '{field}'; expected 'x' or 'y'"
        )),
    }
}

fn parse_derived_source(val: &Value<'_>, field: &str) -> Result<ScrollDerivedSource, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected source string for '{field}', got {:?}",
            val.type_of()
        ));
    };
    let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    match name.as_str() {
        "x" | "offsetX" => Ok(ScrollDerivedSource::OffsetX),
        "y" | "offsetY" => Ok(ScrollDerivedSource::OffsetY),
        "remainingX" => Ok(ScrollDerivedSource::RemainingX),
        "remainingY" => Ok(ScrollDerivedSource::RemainingY),
        "pullOffset" => Ok(ScrollDerivedSource::PullOffset),
        "pullProgress" => Ok(ScrollDerivedSource::PullProgress),
        other => Err(format!(
            "InvalidSpec: unsupported derived source '{other}' for '{field}'"
        )),
    }
}

fn parse_transform_spec(val: &Value<'_>) -> Result<ScrollTransformSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: expected transform spec object, got {:?}",
            val.type_of()
        ));
    };
    let kind_val: Value<'_> = obj.get("kind").map_err(|e| format!("JsError: {e}"))?;
    let Some(kind_s) = kind_val.as_string() else {
        return Err("TypeMismatch: transform spec requires string 'kind'".to_string());
    };
    let kind = kind_s.to_string().map_err(|e| format!("JsError: {e}"))?;
    match kind.as_str() {
        "sticky" => {
            let axis_val: Value<'_> = obj.get("axis").map_err(|e| format!("JsError: {e}"))?;
            let axis = parse_axis(&axis_val, "sticky.axis")?;
            let threshold = get_req_f32(obj, "threshold")?;
            Ok(ScrollTransformSpec::Sticky { axis, threshold })
        }
        "translate" => {
            let src_val: Value<'_> = obj.get("source").map_err(|e| format!("JsError: {e}"))?;
            let source = parse_derived_source(&src_val, "translate.source")?;
            let axis_val: Value<'_> = obj.get("axis").map_err(|e| format!("JsError: {e}"))?;
            let axis = parse_axis(&axis_val, "translate.axis")?;
            let factor_val: Value<'_> = obj.get("factor").map_err(|e| format!("JsError: {e}"))?;
            let factor = if factor_val.is_undefined() || factor_val.is_null() {
                1.0
            } else {
                require_f32(&factor_val, "translate.factor")?
            };
            let offset_val: Value<'_> = obj.get("offset").map_err(|e| format!("JsError: {e}"))?;
            let offset = if offset_val.is_undefined() || offset_val.is_null() {
                0.0
            } else {
                require_f32(&offset_val, "translate.offset")?
            };
            Ok(ScrollTransformSpec::Translate {
                source,
                axis,
                factor,
                offset,
            })
        }
        "scale" => {
            let src_val: Value<'_> = obj.get("source").map_err(|e| format!("JsError: {e}"))?;
            let source = parse_derived_source(&src_val, "scale.source")?;
            let from = get_req_f32(obj, "from")?;
            let to = get_req_f32(obj, "to")?;
            let start = get_req_f32(obj, "start")?;
            let end = get_req_f32(obj, "end")?;
            let pivot_val: Value<'_> = obj.get("pivot").map_err(|e| format!("JsError: {e}"))?;
            let pivot = if pivot_val.is_undefined() || pivot_val.is_null() {
                [0.0, 0.0]
            } else {
                parse_vec2(&pivot_val, "scale.pivot")?
            };
            Ok(ScrollTransformSpec::Scale {
                source,
                from,
                to,
                start,
                end,
                pivot,
            })
        }
        "rotate" => {
            let src_val: Value<'_> = obj.get("source").map_err(|e| format!("JsError: {e}"))?;
            let source = parse_derived_source(&src_val, "rotate.source")?;
            let from_deg = get_req_f32(obj, "fromDeg")?;
            let to_deg = get_req_f32(obj, "toDeg")?;
            let start = get_req_f32(obj, "start")?;
            let end = get_req_f32(obj, "end")?;
            let pivot_val: Value<'_> = obj.get("pivot").map_err(|e| format!("JsError: {e}"))?;
            let pivot = if pivot_val.is_undefined() || pivot_val.is_null() {
                [0.0, 0.0]
            } else {
                parse_vec2(&pivot_val, "rotate.pivot")?
            };
            Ok(ScrollTransformSpec::Rotate {
                source,
                from_deg,
                to_deg,
                start,
                end,
                pivot,
            })
        }
        other => Err(format!(
            "InvalidSpec: unsupported scroll transform kind '{other}'"
        )),
    }
}

fn parse_pull_config(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<Option<(PullOverscrollConfig, bool)>, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: expected pull config object, got {:?}",
            val.type_of()
        ));
    };
    let deadzone = get_req_f32(obj, "deadzone")?;
    let trigger_distance = get_req_f32(obj, "triggerDistance")?;
    let cancel_distance = get_req_f32(obj, "cancelDistance")?;
    let resistance = get_req_f32(obj, "resistance")?;
    let max_offset = get_req_f32(obj, "maxOffset")?;
    let pd_val: Value<'_> = obj
        .get("progressDistance")
        .map_err(|e| format!("JsError: {e}"))?;
    let progress_distance = if pd_val.is_undefined() || pd_val.is_null() {
        DEFAULT_PULL_PROGRESS_DISTANCE
    } else {
        require_f32(&pd_val, "pull.progressDistance")?
    };
    let offset_val: Value<'_> = obj.get("offsetSlot").map_err(|e| format!("JsError: {e}"))?;
    let progress_val: Value<'_> = obj
        .get("progressSlot")
        .map_err(|e| format!("JsError: {e}"))?;
    let armed_val: Value<'_> = obj.get("armedSlot").map_err(|e| format!("JsError: {e}"))?;
    let offset_slot = engine
        .extract_slot_scalar(&offset_val)
        .map_err(|e| e.to_string())?;
    let progress_slot = engine
        .extract_slot_scalar(&progress_val)
        .map_err(|e| e.to_string())?;
    let armed_slot = engine
        .extract_slot_scalar(&armed_val)
        .map_err(|e| e.to_string())?;
    let enabled_val: Value<'_> = obj.get("enabled").map_err(|e| format!("JsError: {e}"))?;
    let enabled = enabled_val.as_bool().unwrap_or(true);
    let cfg = PullOverscrollConfig {
        deadzone,
        trigger_distance,
        cancel_distance,
        resistance,
        max_offset,
        progress_distance,
        offset_slot,
        progress_slot,
        armed_slot,
    };
    cfg.validate().map_err(|e| e.to_string())?;
    Ok(Some((cfg, enabled)))
}

fn parse_create_config(
    engine: &EngineHandle,
    val: Option<Value<'_>>,
) -> Result<ParsedCreateConfig, String> {
    let Some(v) = val else {
        return Ok(ParsedCreateConfig {
            config: ScrollConfig::default(),
            node: None,
            auto_bounds: false,
            initial_offset: None,
            pull: None,
        });
    };
    if v.is_undefined() || v.is_null() {
        return Ok(ParsedCreateConfig {
            config: ScrollConfig::default(),
            node: None,
            auto_bounds: false,
            initial_offset: None,
            pull: None,
        });
    }
    let Some(obj) = v.as_object() else {
        return Err(format!(
            "TypeMismatch: expected scroll config object, got {:?}",
            v.type_of()
        ));
    };

    let axes_val: Value<'_> = obj.get("axes").map_err(|e| format!("JsError: {e}"))?;
    let axes = if axes_val.is_undefined() || axes_val.is_null() {
        ScrollAxes::Vertical
    } else if let Some(s) = axes_val.as_string() {
        let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        match name.as_str() {
            "vertical" => ScrollAxes::Vertical,
            "horizontal" => ScrollAxes::Horizontal,
            "both" => ScrollAxes::Both,
            other => {
                return Err(format!(
                    "InvalidSpec: unsupported axes '{other}'; expected 'vertical', 'horizontal', or 'both'"
                ));
            }
        }
    } else {
        return Err(format!(
            "TypeMismatch: expected string for 'axes', got {:?}",
            axes_val.type_of()
        ));
    };

    let overscroll_val: Value<'_> = obj.get("overscroll").map_err(|e| format!("JsError: {e}"))?;
    let overscroll = parse_overscroll(&overscroll_val)?;

    let physics_val: Value<'_> = obj.get("physics").map_err(|e| format!("JsError: {e}"))?;
    let physics = parse_physics(&physics_val)?;

    let node_val: Value<'_> = obj.get("node").map_err(|e| format!("JsError: {e}"))?;
    let node = if node_val.is_undefined() || node_val.is_null() {
        None
    } else {
        Some(engine.extract_node_id(&node_val).map_err(|e| e.to_string())?)
    };

    let auto_val: Value<'_> = obj.get("autoBounds").map_err(|e| format!("JsError: {e}"))?;
    let auto_bounds = auto_val.as_bool().unwrap_or(false);

    let init_val: Value<'_> = obj
        .get("initialOffset")
        .map_err(|e| format!("JsError: {e}"))?;
    let initial_offset = if init_val.is_undefined() || init_val.is_null() {
        None
    } else {
        Some(parse_vec2(&init_val, "initialOffset")?)
    };

    let pull_val: Value<'_> = obj.get("pull").map_err(|e| format!("JsError: {e}"))?;
    let pull = parse_pull_config(engine, &pull_val)?;

    Ok(ParsedCreateConfig {
        config: ScrollConfig {
            axes,
            overscroll,
            physics,
        },
        node,
        auto_bounds,
        initial_offset,
        pull,
    })
}

fn vec2_to_js<'js>(ctx: &Ctx<'js>, v: [f32; 2]) -> lim_rquickjs::rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    arr.set(0, f64::from(v[0]))?;
    arr.set(1, f64::from(v[1]))?;
    Ok(arr)
}

/// Converts a [`ScrollStateEvent`] into its standard JS object representation with fields
/// `id`, `offset`, `targetOffset`, `viewport`, `content`, `maxOffset`, `reason`, `active`,
/// and `settled`.
pub fn scroll_event_to_js<'js>(
    ctx: &Ctx<'js>,
    event: &ScrollStateEvent,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("id", event.id)?;
    obj.set("offset", vec2_to_js(ctx, event.offset)?)?;
    obj.set("targetOffset", vec2_to_js(ctx, event.target_offset)?)?;
    obj.set("viewport", vec2_to_js(ctx, event.viewport)?)?;
    obj.set("content", vec2_to_js(ctx, event.content)?)?;
    obj.set("maxOffset", vec2_to_js(ctx, event.max_offset)?)?;
    obj.set("reason", event.reason.as_str())?;
    obj.set("active", event.active)?;
    obj.set("settled", event.settled)?;
    obj.set("pullActive", event.pull_active)?;
    obj.set("pullEngaged", event.pull_engaged)?;
    obj.set("pullArmed", event.pull_armed)?;
    obj.set("pullTriggered", event.pull_triggered)?;
    obj.set("pullOffset", f64::from(event.pull_offset))?;
    Ok(obj)
}

fn scroll_snapshot_to_js<'js>(
    ctx: &Ctx<'js>,
    snap: &ScrollStateSnapshot,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("offset", vec2_to_js(ctx, snap.offset)?)?;
    obj.set("targetOffset", vec2_to_js(ctx, snap.target_offset)?)?;
    obj.set("viewport", vec2_to_js(ctx, snap.viewport)?)?;
    obj.set("content", vec2_to_js(ctx, snap.content)?)?;
    obj.set("maxOffset", vec2_to_js(ctx, snap.max_offset)?)?;
    obj.set("active", snap.active)?;
    obj.set("dragging", snap.dragging)?;
    obj.set("animating", snap.animating)?;
    obj.set("pullActive", snap.pull_active)?;
    obj.set("pullEngaged", snap.pull_engaged)?;
    obj.set("pullArmed", snap.pull_armed)?;
    obj.set("pullOffset", f64::from(snap.pull_offset))?;
    obj.set("pullEnabled", snap.pull_enabled)?;
    Ok(obj)
}

/// Dispatches `events` to `bridge.dispatchScrollEvents(events)` when `events` is non-empty and
/// `bridge.dispatchScrollEvents` is a function.
///
/// Returns `Ok(true)` if the bridge callback was invoked, or `Ok(false)` when `events` is empty
/// or `bridge.dispatchScrollEvents` is missing or not a function.
pub fn dispatch_scroll_events_in_ctx<'js>(
    ctx: &Ctx<'js>,
    bridge: &Object<'js>,
    events: &[ScrollStateEvent],
) -> lim_rquickjs::rquickjs::Result<bool> {
    if events.is_empty() {
        return Ok(false);
    }
    let Ok(dispatch_fn) = bridge.get::<_, Function<'js>>("dispatchScrollEvents") else {
        return Ok(false);
    };
    let arr = Array::new(ctx.clone())?;
    for (idx, event) in events.iter().enumerate() {
        arr.set(idx, scroll_event_to_js(ctx, event)?)?;
    }
    let _: Value<'js> = dispatch_fn.call((This(bridge.clone()), arr))?;
    Ok(true)
}

/// Installs the global `__lim_scroll` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<ScrollStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // create(slot: SlotHandle<'vec2'>, config?) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "create",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      config_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_vec2(&slot_val))?;
                    let ParsedCreateConfig {
                        config,
                        node,
                        auto_bounds,
                        initial_offset,
                        pull,
                    } = parse_create_config(&eng, config_val.0).map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            let id = match guard.create(
                                e,
                                slot,
                                config,
                                node,
                                auto_bounds,
                                initial_offset,
                            ) {
                                Ok(id) => id,
                                Err(err) => return Ok(Err(err.to_string())),
                            };
                            if let Some((pull_cfg, pull_enabled)) = pull {
                                if let Err(err) = guard.set_pull_config(id, e, Some(pull_cfg)) {
                                    let _ = guard.destroy(id);
                                    return Ok(Err(err.to_string()));
                                }
                                if !pull_enabled
                                    && let Err(err) = guard.set_pull_enabled(id, e, false)
                                {
                                    let _ = guard.destroy(id);
                                    return Ok(Err(err.to_string()));
                                }
                            }
                            Ok(Ok(id))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // setBounds(id, viewport, content)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setBounds",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      viewport_val: Value<'js>,
                      content_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let viewport =
                        parse_vec2(&viewport_val, "viewport").map_err(|m| throw_js(&ctx, m))?;
                    let content =
                        parse_vec2(&content_val, "content").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .set_bounds(id, e, viewport, content)
                                .map(|_| ())
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // scrollTo(id, offset)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "scrollTo",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, offset_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let target =
                        parse_vec2(&offset_val, "offset").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .scroll_to(id, e, target)
                                .map(|_| ())
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // cancel(id)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "cancel",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    if !guard.contains(id) {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown scroll id {id}"),
                        ));
                    }
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            Ok(guard
                                .cancel(id, e)
                                .map_err(|err| format!("ScrollError: {err}")))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // animateTo(id, target, stiffness, damping)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "animateTo",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      target_val: Value<'js>,
                      stiffness_val: Value<'js>,
                      damping_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let target =
                        parse_vec2(&target_val, "target").map_err(|m| throw_js(&ctx, m))?;
                    let stiffness =
                        require_f32(&stiffness_val, "stiffness").map_err(|m| throw_js(&ctx, m))?;
                    let damping =
                        require_f32(&damping_val, "damping").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .animate_to(id, e, target, stiffness, damping)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // offset(id) -> [number, number]
    {
        let st = Rc::clone(&store);
        ns.set(
            "offset",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    let off = guard.offset(id).map_err(|e| throw_js(&ctx, e.to_string()))?;
                    vec2_to_js(&ctx, off)
                },
            )?,
        )?;
    }

    // subscribe(id, threshold?) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "subscribe",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      threshold_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let threshold = match threshold_val.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            require_threshold(&v, "threshold").map_err(|m| throw_js(&ctx, m))?
                        }
                        _ => 0.0,
                    };
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    guard
                        .subscribe(id, threshold)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    Ok(())
                },
            )?,
        )?;
    }

    // unsubscribe(id) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "unsubscribe",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    guard
                        .unsubscribe(id)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    Ok(())
                },
            )?,
        )?;
    }

    // setEventThreshold(id, threshold) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "setEventThreshold",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      threshold_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let threshold =
                        require_threshold(&threshold_val, "threshold").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    guard
                        .set_event_threshold(id, threshold)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    Ok(())
                },
            )?,
        )?;
    }

    // state(id) -> { offset, targetOffset, viewport, content, maxOffset, active, dragging, animating }
    {
        let st = Rc::clone(&store);
        ns.set(
            "state",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    let snap = guard
                        .state_snapshot(id)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    scroll_snapshot_to_js(&ctx, &snap)
                },
            )?,
        )?;
    }

    // drainEvents() -> ScrollStateEvent[]
    {
        let st = Rc::clone(&store);
        ns.set(
            "drainEvents",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let events = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                        guard.drain_events()
                    };
                    let arr = Array::new(ctx.clone())?;
                    for (idx, event) in events.iter().enumerate() {
                        arr.set(idx, scroll_event_to_js(&ctx, event)?)?;
                    }
                    Ok(arr)
                },
            )?,
        )?;
    }

    // setPullEnabled(id, enabled) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setPullEnabled",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      enabled_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let Some(enabled) = enabled_val.as_bool() else {
                        return Err(throw_js(
                            &ctx,
                            format!(
                                "TypeMismatch: expected boolean for 'enabled', got {:?}",
                                enabled_val.type_of()
                            ),
                        ));
                    };
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .set_pull_enabled(id, e, enabled)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // resetPull(id) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "resetPull",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard.reset_pull(id, e).map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // bindStickyTransform(id, matrixSlot, axis, threshold) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindStickyTransform",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      slot_val: Value<'js>,
                      axis_val: Value<'js>,
                      threshold_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_matrix(&slot_val))?;
                    let axis = parse_axis(&axis_val, "axis").map_err(|m| throw_js(&ctx, m))?;
                    let threshold =
                        require_threshold(&threshold_val, "threshold").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .bind_sticky_transform(id, e, slot, axis, threshold)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // updateStickyTransform(id, bindingId, threshold) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "updateStickyTransform",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      bid_val: Value<'js>,
                      threshold_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let bid = parse_u32(&bid_val, "bindingId").map_err(|m| throw_js(&ctx, m))?;
                    let threshold =
                        require_threshold(&threshold_val, "threshold").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .update_sticky_transform(id, bid, e, threshold)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // bindScrollRamp(id, scalarSlot, source, from, to, start, end) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindScrollRamp",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      slot_val: Value<'js>,
                      source_val: Value<'js>,
                      rest: Rest<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    if rest.0.len() < 4 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: bindScrollRamp requires (id, scalarSlot, source, from, to, start, end)",
                        ));
                    }
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_scalar(&slot_val))?;
                    let source =
                        parse_derived_source(&source_val, "source").map_err(|m| throw_js(&ctx, m))?;
                    let from = require_f32(&rest.0[0], "from").map_err(|m| throw_js(&ctx, m))?;
                    let to = require_f32(&rest.0[1], "to").map_err(|m| throw_js(&ctx, m))?;
                    let start = require_f32(&rest.0[2], "start").map_err(|m| throw_js(&ctx, m))?;
                    let end = require_f32(&rest.0[3], "end").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .bind_scroll_ramp(id, e, slot, source, from, to, start, end)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // updateScrollRamp(id, bindingId, from, to, start, end) -> void
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "updateScrollRamp",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      bid_val: Value<'js>,
                      from_val: Value<'js>,
                      to_val: Value<'js>,
                      start_val: Value<'js>,
                      end_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let bid = parse_u32(&bid_val, "bindingId").map_err(|m| throw_js(&ctx, m))?;
                    let from = require_f32(&from_val, "from").map_err(|m| throw_js(&ctx, m))?;
                    let to = require_f32(&to_val, "to").map_err(|m| throw_js(&ctx, m))?;
                    let start = require_f32(&start_val, "start").map_err(|m| throw_js(&ctx, m))?;
                    let end = require_f32(&end_val, "end").map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .update_scroll_ramp(id, bid, e, from, to, start, end)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // bindScrollTransform(id, matrixSlot, spec) -> number
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "bindScrollTransform",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      slot_val: Value<'js>,
                      spec_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_matrix(&slot_val))?;
                    let spec = parse_transform_spec(&spec_val).map_err(|m| throw_js(&ctx, m))?;
                    let res = to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            let mut guard = match st.try_borrow_mut() {
                                Ok(g) => g,
                                Err(_) => {
                                    return Ok(Err("ReentrantBorrow: ScrollStore".to_string()));
                                }
                            };
                            Ok(guard
                                .bind_scroll_transform(id, e, slot, spec)
                                .map_err(|err| err.to_string()))
                        }),
                    )?;
                    res.map_err(|m| throw_js(&ctx, m))
                },
            )?,
        )?;
    }

    // unbindDerived(id, bindingId) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "unbindDerived",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      bid_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let bid = parse_u32(&bid_val, "bindingId").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    guard
                        .unbind_derived(id, bid)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    Ok(())
                },
            )?,
        )?;
    }

    // destroy(id)
    {
        let st = store;
        ns.set(
            "destroy",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: ScrollStore"))?;
                    guard
                        .destroy(id)
                        .map_err(|e| throw_js(&ctx, e.to_string()))?;
                    Ok(())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_scroll", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId, skia_safe as sk, taffy};
    use lim_rquickjs::{EnginePhase, LimJsRuntime, TypedSlot};

    use super::*;

    #[test]
    fn scroll_rquickjs_subscribe_state_drain_and_dispatch_bridge() {
        let mut eng = UiEngine::new();
        let _root = eng
            .create_viewport(
                ViewportId(0),
                sk::Size::new(400.0, 600.0),
                1.0,
                taffy::Style::default(),
            )
            .expect("vp");
        let slot = eng.create_slot([0.0f32, 0.0]);
        let handle = EngineHandle::new(eng);
        let js = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(ScrollStore::new()));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| {
                install(&ctx, handle.clone(), Rc::clone(&store))?;
                let slot_h = handle.wrap_slot(&ctx, TypedSlot::Vec2(slot))?;
                ctx.globals().set("__slot", slot_h)?;
                Ok::<_, lim_rquickjs::rquickjs::Error>(())
            })
            .expect("install");
        }

        let summary: String = js
            .eval(
                r#"
                const id = __lim_scroll.create(__slot, { axes: 'vertical' });
                __lim_scroll.setBounds(id, [400, 600], [400, 1800]);
                __lim_scroll.subscribe(id);
                const init = __lim_scroll.drainEvents();
                __lim_scroll.subscribe(id, null);
                __lim_scroll.drainEvents();
                __lim_scroll.setEventThreshold(id, 12);
                __lim_scroll.animateTo(id, [0, 300], 200, 28);
                const snap = __lim_scroll.state(id);
                __lim_scroll.scrollTo(id, [0, 5000]);
                const jumped = __lim_scroll.drainEvents();
                globalThis.__scrollId = id;
                globalThis.__emptyBridge = {};
                globalThis.__bridge = {
                    received: [],
                    dispatchScrollEvents(events) {
                        for (const ev of events) {
                            this.received.push(
                                `${ev.id}:${ev.reason}:${ev.offset[1]}:${ev.targetOffset[1]}:${ev.maxOffset[1]}:${ev.active}:${ev.settled}`
                            );
                        }
                    },
                };
                JSON.stringify({
                    initLen: init.length,
                    initReason: init[0].reason,
                    initSettled: init[0].settled,
                    snapOffset: snap.offset[1],
                    snapTarget: snap.targetOffset[1],
                    snapMax: snap.maxOffset[1],
                    snapActive: snap.active,
                    snapAnimating: snap.animating,
                    snapDragging: snap.dragging,
                    jumpOffset: jumped[0].offset[1],
                    jumpTarget: jumped[0].targetOffset[1],
                    jumpReason: jumped[0].reason,
                    jumpSettled: jumped[0].settled,
                });
                "#,
            )
            .expect("eval");

        assert_eq!(
            summary,
            r#"{"initLen":1,"initReason":"bounds","initSettled":true,"snapOffset":0,"snapTarget":300,"snapMax":1200,"snapActive":true,"snapAnimating":true,"snapDragging":false,"jumpOffset":1200,"jumpTarget":5000,"jumpReason":"jump","jumpSettled":true}"#
        );

        let sample_event = ScrollStateEvent {
            id: 1,
            offset: [0.0, 240.0],
            target_offset: [0.0, 240.0],
            viewport: [400.0, 600.0],
            content: [400.0, 1800.0],
            max_offset: [0.0, 1200.0],
            reason: ScrollChangeReason::Wheel,
            active: false,
            settled: true,
            pull_active: false,
            pull_engaged: false,
            pull_armed: false,
            pull_triggered: false,
            pull_offset: 0.0,
        };

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| {
                let empty_bridge: Object<'_> = ctx.globals().get("__emptyBridge")?;
                let bridge: Object<'_> = ctx.globals().get("__bridge")?;
                assert!(!dispatch_scroll_events_in_ctx(&ctx, &bridge, &[])?);
                assert!(!dispatch_scroll_events_in_ctx(
                    &ctx,
                    &empty_bridge,
                    &[sample_event],
                )?);
                assert!(dispatch_scroll_events_in_ctx(
                    &ctx,
                    &bridge,
                    &[sample_event],
                )?);
                Ok::<_, lim_rquickjs::rquickjs::Error>(())
            })
            .expect("dispatch_scroll_events");
        }

        let delivered: String = js
            .eval(
                r#"
                __lim_scroll.unsubscribe(__scrollId);
                __lim_scroll.scrollTo(__scrollId, [0, 100]);
                const afterUnsub = __lim_scroll.drainEvents().length;
                __lim_scroll.destroy(__scrollId);
                globalThis.__bridge.received.join('|') + '#' + afterUnsub;
                "#,
            )
            .expect("verify");
        assert_eq!(delivered, "1:wheel:240:240:1200:false:true#0");
    }
}
