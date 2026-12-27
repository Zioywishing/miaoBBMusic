//! Independent QuickJS adapter for `lim-liquid-glass` (`globalThis.__lim_liquid_glass`).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary (`AGENTS.md` §4.2):
//! - Depends ONLY on `lim-rquickjs`, `lim-liquid-glass`, and `slotmap`.
//! - `lim-rquickjs` has ZERO knowledge of Liquid Glass; this adapter registers pure-Rust
//!   `Reactive<ImageFilter>` / `Reactive<Paint>` factories via [`EngineHandle::register_reactive_filter`]
//!   and [`EngineHandle::register_reactive_paint`], returning standard `ReactiveImageFilterHandle` /
//!   `ReactivePaintHandle` values disposable via `__lim_core.skia.destroyReactive(handle)`.
//! - NEVER creates or destroys caller `Slot`s; all slot ownership remains with the caller.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_liquid_glass::{
    GLASS_SHADOW_PAD, GlassBackdropSlots, GlassBackdropSpec, GlassEffects, GlassMaterial,
    GlassShadowSlots, GlassTier,
};
use lim_rquickjs::lim_ui_core::skia_safe as sk;
use lim_rquickjs::rquickjs::{Array, Ctx, Exception, Function, Object, Value};
use lim_rquickjs::{BindingError, EngineHandle};

/// Per-runtime store of compiled [`GlassEffects`] handles exposed to JS as monotonic numeric IDs.
#[derive(Default)]
pub struct LiquidGlassAdapterStore {
    next_id: u32,
    effects: HashMap<u32, GlassEffects>,
}

impl LiquidGlassAdapterStore {
    /// Creates an empty adapter store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of currently live compiled `GlassEffects` instances.
    #[inline]
    pub fn live_effects_count(&self) -> usize {
        self.effects.len()
    }

    fn insert(&mut self, eff: GlassEffects) -> u32 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        while self.effects.contains_key(&self.next_id) {
            self.next_id = self.next_id.wrapping_add(1).max(1);
        }
        let id = self.next_id;
        self.effects.insert(id, eff);
        id
    }

    fn get(&self, id: u32) -> Option<GlassEffects> {
        self.effects.get(&id).cloned()
    }

    fn remove(&mut self, id: u32) -> bool {
        self.effects.remove(&id).is_some()
    }
}

fn throw_err<'js>(ctx: &Ctx<'js>, msg: impl Into<String>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, &msg.into())
}

fn map_binding_err<'js>(ctx: &Ctx<'js>, err: BindingError) -> lim_rquickjs::rquickjs::Error {
    throw_err(ctx, err.to_string())
}

fn req_field<'js>(
    ctx: &Ctx<'js>,
    obj: &Object<'js>,
    field: &str,
) -> lim_rquickjs::rquickjs::Result<Value<'js>> {
    let val: Value<'js> = obj.get(field)?;
    if val.is_undefined() || val.is_null() {
        return Err(throw_err(
            ctx,
            format!("lim-liquid-glass: missing required field '{field}'"),
        ));
    }
    Ok(val)
}

fn parse_rect<'js>(ctx: &Ctx<'js>, val: &Value<'js>) -> lim_rquickjs::rquickjs::Result<sk::Rect> {
    let Some(arr) = val.as_array() else {
        return Err(throw_err(
            ctx,
            "lim-liquid-glass: 'envelope' must be a 4-number tuple [left, top, right, bottom]",
        ));
    };
    if arr.len() != 4 {
        return Err(throw_err(
            ctx,
            format!("lim-liquid-glass: 'envelope' expected 4 numbers, got {}", arr.len()),
        ));
    }
    let l: f64 = arr.get(0)?;
    let t: f64 = arr.get(1)?;
    let r: f64 = arr.get(2)?;
    let b: f64 = arr.get(3)?;
    Ok(sk::Rect::new(l as f32, t as f32, r as f32, b as f32))
}

fn parse_backdrop_spec<'js>(
    ctx: &Ctx<'js>,
    obj: &Object<'js>,
) -> lim_rquickjs::rquickjs::Result<GlassBackdropSpec> {
    let tier_str: String = obj.get("tier")?;
    let tier = GlassTier::parse(&tier_str).map_err(|e| throw_err(ctx, e.to_string()))?;

    let material_str: String = obj.get("material")?;
    let material =
        GlassMaterial::parse(&material_str).map_err(|e| throw_err(ctx, e.to_string()))?;

    let env_val = req_field(ctx, obj, "envelope")?;
    let envelope = parse_rect(ctx, &env_val)?;

    let sigma_val: Value<'js> = obj.get("sigmaOverride")?;
    let sigma_override = if sigma_val.is_undefined() || sigma_val.is_null() {
        None
    } else {
        let v: f64 = obj.get("sigmaOverride")?;
        Some(v as f32)
    };

    let dpr_val: Value<'js> = obj.get("dpr")?;
    let dpr = if dpr_val.is_undefined() || dpr_val.is_null() {
        1.0
    } else {
        let v: f64 = obj.get("dpr")?;
        v as f32
    };

    let spec = GlassBackdropSpec {
        tier,
        material,
        envelope,
        sigma_override,
        dpr,
    };
    spec.validate().map_err(|e| throw_err(ctx, e.to_string()))?;
    Ok(spec)
}

fn parse_backdrop_slots<'js>(
    ctx: &Ctx<'js>,
    engine: &EngineHandle,
    obj: &Object<'js>,
) -> lim_rquickjs::rquickjs::Result<GlassBackdropSlots> {
    let get_v4 = |name: &str| -> lim_rquickjs::rquickjs::Result<_> {
        let val = req_field(ctx, obj, name)?;
        engine
            .extract_slot_vec4(&val)
            .map_err(|e| map_binding_err(ctx, e))
    };
    let lift_val = req_field(ctx, obj, "lensLift")?;
    let lens_lift = engine
        .extract_slot_scalar(&lift_val)
        .map_err(|e| map_binding_err(ctx, e))?;

    Ok(GlassBackdropSlots {
        viewport_meta: get_v4("viewportMeta")?,
        track_geom: get_v4("trackGeom")?,
        lens_geom: get_v4("lensGeom")?,
        lens_state: get_v4("lensState")?,
        lens_lift,
        orb_geom: get_v4("orbGeom")?,
        optics_a: get_v4("opticsA")?,
        optics_b: get_v4("opticsB")?,
        pointer_light: get_v4("pointerLight")?,
        rim_color: get_v4("rimColor")?,
    })
}

fn parse_shadow_slots<'js>(
    ctx: &Ctx<'js>,
    engine: &EngineHandle,
    obj: &Object<'js>,
) -> lim_rquickjs::rquickjs::Result<GlassShadowSlots> {
    let get_v4 = |name: &str| -> lim_rquickjs::rquickjs::Result<_> {
        let val = req_field(ctx, obj, name)?;
        engine
            .extract_slot_vec4(&val)
            .map_err(|e| map_binding_err(ctx, e))
    };
    Ok(GlassShadowSlots {
        track_geom: get_v4("trackGeom")?,
        orb_geom: get_v4("orbGeom")?,
        meta: get_v4("meta")?,
    })
}

/// Installs `globalThis.__lim_liquid_glass` backed by `engine` and `store`.
///
/// Exposed API:
/// - `GLASS_SHADOW_PAD: number` (`24`)
/// - `compileEffects(): number`
/// - `destroyEffects(effectsId: number): void`
/// - `bindBackdrop(effectsId: number, spec: GlassBackdropSpec, slots: GlassBackdropSlots): ReactiveImageFilterHandle`
/// - `bindDeviceBackdrop(effectsId, spec, slots)` for an aligned physical-pixel layer
/// - `bindShadow(effectsId: number, slots: GlassShadowSlots): ReactivePaintHandle`
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<LiquidGlassAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;
    ns.set("GLASS_SHADOW_PAD", GLASS_SHADOW_PAD as f64)?;

    // compileEffects() -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "compileEffects",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<u32> {
                let eff = GlassEffects::compile().map_err(|e| throw_err(&ctx, e.to_string()))?;
                Ok(st.borrow_mut().insert(eff))
            })?,
        )?;
    }

    // destroyEffects(id) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroyEffects",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id: u32| -> lim_rquickjs::rquickjs::Result<()> {
                    if !st.borrow_mut().remove(id) {
                        return Err(throw_err(
                            &ctx,
                            format!("lim-liquid-glass: invalid or already destroyed effects id {id}"),
                        ));
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // Same slots and optical units. The device variant expects a pixel-aligned layer.
    for name in ["bindBackdrop", "bindDeviceBackdrop"] {
        let build = if name == "bindDeviceBackdrop" {
            GlassEffects::build_device_backdrop
        } else {
            GlassEffects::build_backdrop
        };
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            name,
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      effects_id: u32,
                      spec_obj: Object<'js>,
                      slots_obj: Object<'js>|
                      -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let eff = st.borrow().get(effects_id).ok_or_else(|| {
                        throw_err(
                            &ctx,
                            format!("lim-liquid-glass: invalid effects id {effects_id}"),
                        )
                    })?;
                    let spec = parse_backdrop_spec(&ctx, &spec_obj)?;
                    let slots = parse_backdrop_slots(&ctx, &eng, &slots_obj)?;
                    // Validate eagerly before registering the factory so errors throw synchronously.
                    let _ =
                        build(&eff, &spec, &slots).map_err(|e| throw_err(&ctx, e.to_string()))?;
                    eng.register_reactive_filter(&ctx, move || {
                        build(&eff, &spec, &slots)
                            .expect("validated GlassBackdropSpec cannot fail on rebuild")
                    })
                },
            )?,
        )?;
    }

    // bindShadow(effectsId, slots) -> ReactivePaintHandle
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "bindShadow",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      effects_id: u32,
                      slots_obj: Object<'js>|
                      -> lim_rquickjs::rquickjs::Result<Value<'js>> {
                    let eff = st.borrow().get(effects_id).ok_or_else(|| {
                        throw_err(
                            &ctx,
                            format!("lim-liquid-glass: invalid effects id {effects_id}"),
                        )
                    })?;
                    let slots = parse_shadow_slots(&ctx, &eng, &slots_obj)?;
                    let _ = eff
                        .build_shadow(&slots)
                        .map_err(|e| throw_err(&ctx, e.to_string()))?;
                    eng.register_reactive_paint(&ctx, move || {
                        eff.build_shadow(&slots)
                            .expect("validated GlassShadowSlots cannot fail on rebuild")
                    })
                },
            )?,
        )?;
    }

    // Optional optics helper (pure math parity check)
    ns.set(
        "opticsVectors",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>,
             material_str: String,
             corner_radius: f64,
             tier_str: String,
             extra_veil: Value<'js>|
             -> lim_rquickjs::rquickjs::Result<Object<'js>> {
                let material = GlassMaterial::parse(&material_str)
                    .map_err(|e| throw_err(&ctx, e.to_string()))?;
                let tier =
                    GlassTier::parse(&tier_str).map_err(|e| throw_err(&ctx, e.to_string()))?;
                let extra = if extra_veil.is_undefined() || extra_veil.is_null() {
                    None
                } else {
                    Some(extra_veil.as_number().ok_or_else(|| {
                        throw_err(&ctx, "lim-liquid-glass: extraVeil must be a number")
                    })? as f32)
                };
                let (a, b) = lim_liquid_glass::glass_optics_vectors(
                    material,
                    corner_radius as f32,
                    tier,
                    extra,
                );
                let arr_a = Array::new(ctx.clone())?;
                let arr_b = Array::new(ctx.clone())?;
                for i in 0..4 {
                    arr_a.set(i, a[i] as f64)?;
                    arr_b.set(i, b[i] as f64)?;
                }
                let out = Object::new(ctx)?;
                out.set("opticsA", arr_a)?;
                out.set("opticsB", arr_b)?;
                Ok(out)
            },
        )?,
    )?;

    ctx.globals().set("__lim_liquid_glass", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_rquickjs::lim_ui_core::{
        Background, RepaintRegion, ReplayRequest, UiEngine, ViewportId, skia_safe as sk,
    };
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};

    use super::*;

    #[test]
    fn liquid_glass_rquickjs_end_to_end_bind_render_and_clean_disposal() {
        let handle = EngineHandle::new(UiEngine::new());
        let js = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(LiquidGlassAdapterStore::new()));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            js.with_ctx(|ctx| install(&ctx, handle.clone(), Rc::clone(&store)))
                .expect("install");
        }

        let script = r#"
            const { engine, skia, taffy } = __lim_core;
            const lg = __lim_liquid_glass;
            const root = engine.createViewport(1, { width: 200, height: 120 }, 2.0, {});
            const effId = lg.compileEffects();
            const mkV4 = (v) => engine.createSlot('vec4', v);
            const slots = {
                viewportMeta: mkV4([20, 20, 0, 0]),
                trackGeom: mkV4([70, 30, 69, 29]),
                lensGeom: mkV4([0, 0, 0, 0]),
                lensState: mkV4([0, 0, 6, 0]),
                lensLift: engine.createSlot('scalar', 0.0),
                orbGeom: mkV4([0, 0, 0, 0]),
                opticsA: mkV4([20, 21, 0.58, 29]),
                opticsB: mkV4([0.46, 0.62, 1.28, 0]),
                pointerLight: mkV4([0, 0, 0, 0]),
                rimColor: mkV4([1, 0.99, 0.97, 1]),
            };
            const shadowSlots = {
                trackGeom: mkV4([94, 54, 69, 29]),
                orbGeom: mkV4([0, 0, 0, 0]),
                meta: mkV4([29, 0, 1, 0]),
            };
            const filter = lg.bindBackdrop(
                effId,
                { tier: 'ultra', material: 'regular', envelope: [-4, -4, 144, 64], dpr: 2.0 },
                slots,
            );
            const device = lg.bindDeviceBackdrop(
                effId, { tier: 'ultra', material: 'clear', envelope: [0, 0, 140, 60], dpr: 2.25 }, slots,
            );
            skia.destroyReactive(device);
            const shadow = lg.bindShadow(effId, shadowSlots);
            const glassNode = engine.createNode(1, {
                size: { width: taffy.Dimension.length(140), height: taffy.Dimension.length(60) }
            }, {
                underlay: [{ op: 'backdrop', filter, tileMode: 'Clamp', bounds: { kind: 'Envelope', rect: [-4, -4, 144, 64] } }]
            });
            const shadowNode = engine.createNode(1, {
                size: { width: taffy.Dimension.length(188), height: taffy.Dimension.length(108) }
            }, {
                content: [{ op: 'shape', paint: shadow, bounds: { kind: 'Envelope', rect: [0, 0, 188, 108] } }]
            });
            engine.appendChild(root, shadowNode);
            engine.appendChild(root, glassNode);
            globalThis.__cleanup = () => {
                engine.removeNode(glassNode);
                engine.removeNode(shadowNode);
                skia.destroyReactive(filter);
                skia.destroyReactive(shadow);
                lg.destroyEffects(effId);
                for (const s of Object.values(slots)) engine.destroySlot(s);
                for (const s of Object.values(shadowSlots)) engine.destroySlot(s);
                engine.destroyViewport(1);
            };
            lg.GLASS_SHADOW_PAD
        "#;
        let pad: f64 = js.eval(script).expect("eval setup");
        assert_eq!(pad, 24.0);
        assert_eq!(store.borrow().live_effects_count(), 1);
        let stats_live = handle.resource_stats().unwrap();
        assert_eq!(stats_live.reactive_filters, 1);
        assert_eq!(stats_live.reactive_paints, 1);
        assert_eq!(stats_live.slots, 13);

        // Render a real frame via lim-ui-core!
        {
            let mut surface = sk::surfaces::raster_n32_premul((400, 240)).expect("surface");
            handle
                .with_engine(|eng| {
                    let frame = eng.prepare_frame(ViewportId(1))?;
                    frame.replay_frame(
                        surface.canvas(),
                        ReplayRequest {
                            repaint: RepaintRegion::Full,
                            background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
                        },
                    )?;
                    frame.commit_frame();
                    Ok(())
                })
                .expect("render");
        }

        // Clean ordered disposal leaves ZERO leaked resources!
        let _: () = js.eval("__cleanup()").expect("cleanup");
        assert_eq!(store.borrow().live_effects_count(), 0);
        let stats_after = handle.resource_stats().unwrap();
        assert_eq!(stats_after.reactive_filters, 0);
        assert_eq!(stats_after.reactive_paints, 0);
        assert_eq!(stats_after.slots, 0);
    }
}
