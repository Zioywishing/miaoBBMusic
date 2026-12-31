//! Native Skia JS helpers and 120fps zero-JS-reentry `Reactive<Paint>` / `Reactive<ImageFilter>`
//! bindings.

use lim_ui_core::skia_safe as sk;
use lim_ui_core::{Dependency, Reactive, ResolveCtx, ResolveError, Slot};
use rquickjs::function::Opt;
use rquickjs::{Array, Class, Ctx, Function, Object, Value};

use crate::error::{BindingError, throw_binding_error, to_js_result};
use crate::handle::{
    EngineHandle, JsReactiveImageFilterHandle, JsReactivePaintHandle, JsReactivePictureHandle,
    JsSlotHandle, StoredReactiveFilter, StoredReactivePaint, TypedSlot,
};

// ============================================================================
// Retained Pure-Rust Specs (Cloneable, Zero QuickJS Re-entry at Resolve Time!)
// ============================================================================

/// Kind of a compiled `skia_safe::RuntimeEffect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeEffectKind {
    /// Compiled via `RuntimeEffect::make_for_shader`.
    Shader,
    /// Compiled via `RuntimeEffect::make_for_blender`.
    Blender,
}

impl RuntimeEffectKind {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Shader => "RuntimeShader",
            Self::Blender => "RuntimeBlender",
        }
    }
}

#[derive(Clone)]
pub(crate) struct StoredRuntimeEffect {
    pub kind: RuntimeEffectKind,
    pub effect: sk::RuntimeEffect,
}

#[derive(Clone)]
pub(crate) enum UniformSource {
    StaticFloat(Vec<f32>),
    StaticInt(Vec<i32>),
    SlotScalar(Slot<f32>),
    SlotVec2(Slot<[f32; 2]>),
    SlotVec4(Slot<[f32; 4]>),
    SlotMatrix(Slot<sk::Matrix>),
    BuiltinSelfSize,
}

#[derive(Clone)]
pub(crate) struct UniformBinding {
    pub name: String,
    pub offset: usize,
    pub size_in_bytes: usize,
    pub source: UniformSource,
}

#[derive(Clone)]
pub(crate) struct ImageChildBinding {
    pub name: String,
    pub slot: Slot<Option<sk::Image>>,
    pub tile_mode: (sk::TileMode, sk::TileMode),
    pub sampling: sk::SamplingOptions,
}

#[derive(Clone)]
pub(crate) struct ReactivePaintSpec {
    pub effect: sk::RuntimeEffect,
    pub uniforms: Vec<UniformBinding>,
    pub children: Vec<ImageChildBinding>,
    pub base_paint: sk::Paint,
    pub deps: Vec<Dependency>,
}

impl ReactivePaintSpec {
    pub fn build_reactive(&self) -> Result<Reactive<sk::Paint>, BindingError> {
        let spec = self.clone();
        if spec.deps.is_empty() {
            let paint = evaluate_paint_static(&spec).map_err(|e| BindingError::InvalidSpec(e.to_string()))?;
            return Ok(Reactive::Static(paint));
        }
        let deps = spec.deps.clone();
        Ok(Reactive::dynamic(deps, move |ctx| evaluate_paint_reactive(&spec, ctx)))
    }
}

#[derive(Clone)]
pub(crate) enum CropSpec {
    None,
    Static(sk::Rect),
    SelfBoxOutset(f32, f32),
}

impl CropSpec {
    fn uses_self_size(&self) -> bool {
        matches!(self, Self::SelfBoxOutset(_, _))
    }

    fn resolve_rect(&self, ctx: Option<&ResolveCtx<'_>>) -> Option<sk::Rect> {
        match *self {
            Self::None => None,
            Self::Static(r) => Some(r),
            Self::SelfBoxOutset(ox, oy) => {
                let size = ctx.map(|c| c.self_size()).unwrap_or(sk::Size::new(0.0, 0.0));
                Some(sk::Rect::from_wh(size.width, size.height).with_outset((ox, oy)))
            }
        }
    }

    fn resolve_crop_rect(&self, ctx: Option<&ResolveCtx<'_>>) -> sk::image_filters::CropRect {
        match self.resolve_rect(ctx) {
            Some(r) => sk::image_filters::CropRect::from(r),
            None => sk::image_filters::CropRect::NO_CROP_RECT,
        }
    }
}

#[derive(Clone)]
pub(crate) enum MatrixSpec {
    Static(sk::Matrix),
    Slot(Slot<sk::Matrix>),
}

#[derive(Clone)]
pub(crate) enum FilterNodeSpec {
    Blur {
        sigma_x: f32,
        sigma_y: f32,
        tile_mode: sk::TileMode,
        crop: CropSpec,
        input: Option<Box<FilterNodeSpec>>,
    },
    Crop {
        rect: CropSpec,
        tile_mode: sk::TileMode,
        input: Option<Box<FilterNodeSpec>>,
    },
    MatrixTransform {
        matrix: MatrixSpec,
        sampling: sk::SamplingOptions,
        input: Option<Box<FilterNodeSpec>>,
    },
    RuntimeShader {
        effect: sk::RuntimeEffect,
        sample_radius: f32,
        child_shader_name: String,
        restrict_output_to_input_bounds: bool,
        uniforms: Vec<UniformBinding>,
        input: Option<Box<FilterNodeSpec>>,
    },
    Blend {
        blender: sk::RuntimeEffect,
        uniforms: Vec<UniformBinding>,
        background: Option<Box<FilterNodeSpec>>,
        foreground: Option<Box<FilterNodeSpec>>,
        crop: CropSpec,
    },
    Shader {
        effect: sk::RuntimeEffect,
        uniforms: Vec<UniformBinding>,
        crop: CropSpec,
    },
}

#[derive(Clone)]
pub(crate) struct ReactiveFilterSpec {
    pub root: FilterNodeSpec,
    pub deps: Vec<Dependency>,
}

impl ReactiveFilterSpec {
    pub fn build_reactive(&self) -> Result<Reactive<sk::ImageFilter>, BindingError> {
        let spec = self.clone();
        if spec.deps.is_empty() {
            let filter = evaluate_filter_node(&spec.root, None)
                .map_err(|e| BindingError::InvalidSpec(e.to_string()))?;
            return Ok(Reactive::Static(filter));
        }
        let deps = spec.deps.clone();
        Ok(Reactive::dynamic(deps, move |ctx| {
            evaluate_filter_node(&spec.root, Some(ctx))
        }))
    }
}

// ============================================================================
// Pure-Rust Evaluation Functions (Zero QuickJS Re-entry!)
// ============================================================================

fn apply_uniforms_to_builder(
    builder: &mut sk::runtime_effect::RuntimeShaderBuilder,
    uniforms: &[UniformBinding],
    ctx: Option<&ResolveCtx<'_>>,
) -> Result<(), ResolveError> {
    for u in uniforms {
        match &u.source {
            UniformSource::StaticFloat(vals) => {
                builder
                    .set_uniform_float(&u.name, vals)
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
            UniformSource::StaticInt(vals) => {
                builder
                    .set_uniform_int(&u.name, vals)
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
            UniformSource::SlotScalar(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let v = *c.read(*slot)?;
                builder
                    .set_uniform_float(&u.name, &[v])
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
            UniformSource::SlotVec2(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let v = *c.read(*slot)?;
                builder
                    .set_uniform_float(&u.name, &v)
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
            UniformSource::SlotVec4(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let v = *c.read(*slot)?;
                builder
                    .set_uniform_float(&u.name, &v)
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
            UniformSource::SlotMatrix(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let m = *c.read(*slot)?;
                let mut arr = [0.0f32; 9];
                m.get_9(&mut arr);
                builder
                    .set_uniform_float(&u.name, &arr)
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
            UniformSource::BuiltinSelfSize => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let sz = c.self_size();
                builder
                    .set_uniform_float(&u.name, &[sz.width, sz.height])
                    .map_err(|e| ResolveError::message(format!("uniform '{}': {e:?}", u.name)))?;
            }
        }
    }
    Ok(())
}

fn pack_uniforms_bytes(
    effect: &sk::RuntimeEffect,
    uniforms: &[UniformBinding],
    ctx: Option<&ResolveCtx<'_>>,
) -> Result<Vec<u8>, ResolveError> {
    let mut buf = vec![0u8; effect.uniform_size()];
    for u in uniforms {
        let write_f32s = |dst: &mut [u8], vals: &[f32]| -> Result<(), ResolveError> {
            let need = std::mem::size_of_val(vals);
            if u.offset + need > dst.len() || need != u.size_in_bytes {
                return Err(ResolveError::message(format!(
                    "uniform '{}' byte size mismatch (need {need}, slot {})",
                    u.name, u.size_in_bytes
                )));
            }
            for (i, f) in vals.iter().enumerate() {
                let start = u.offset + i * 4;
                dst[start..start + 4].copy_from_slice(&f.to_ne_bytes());
            }
            Ok(())
        };
        match &u.source {
            UniformSource::StaticFloat(vals) => write_f32s(&mut buf, vals)?,
            UniformSource::StaticInt(vals) => {
                let need = std::mem::size_of_val(vals.as_slice());
                if u.offset + need > buf.len() || need != u.size_in_bytes {
                    return Err(ResolveError::message(format!(
                        "uniform '{}' int byte size mismatch",
                        u.name
                    )));
                }
                for (i, n) in vals.iter().enumerate() {
                    let start = u.offset + i * 4;
                    buf[start..start + 4].copy_from_slice(&n.to_ne_bytes());
                }
            }
            UniformSource::SlotScalar(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let v = *c.read(*slot)?;
                write_f32s(&mut buf, &[v])?;
            }
            UniformSource::SlotVec2(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let v = *c.read(*slot)?;
                write_f32s(&mut buf, &v)?;
            }
            UniformSource::SlotVec4(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let v = *c.read(*slot)?;
                write_f32s(&mut buf, &v)?;
            }
            UniformSource::SlotMatrix(slot) => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let m = *c.read(*slot)?;
                let mut arr = [0.0f32; 9];
                m.get_9(&mut arr);
                write_f32s(&mut buf, &arr)?;
            }
            UniformSource::BuiltinSelfSize => {
                let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                let sz = c.self_size();
                write_f32s(&mut buf, &[sz.width, sz.height])?;
            }
        }
    }
    Ok(buf)
}

fn evaluate_paint_static(spec: &ReactivePaintSpec) -> Result<sk::Paint, ResolveError> {
    let mut builder = sk::runtime_effect::RuntimeShaderBuilder::new(spec.effect.clone());
    apply_uniforms_to_builder(&mut builder, &spec.uniforms, None)?;
    let shader = builder
        .make_shader(&sk::Matrix::new_identity())
        .ok_or(ResolveError::InvalidSkiaObject("RuntimeShader"))?;
    let mut paint = spec.base_paint.clone();
    paint.set_shader(shader);
    Ok(paint)
}

fn evaluate_paint_reactive(
    spec: &ReactivePaintSpec,
    ctx: &ResolveCtx<'_>,
) -> Result<sk::Paint, ResolveError> {
    let mut builder = sk::runtime_effect::RuntimeShaderBuilder::new(spec.effect.clone());
    apply_uniforms_to_builder(&mut builder, &spec.uniforms, Some(ctx))?;
    for child in &spec.children {
        let img_opt = ctx.read(child.slot)?;
        let shader = match img_opt {
            Some(img) => img
                .to_shader(child.tile_mode, child.sampling, None)
                .ok_or(ResolveError::InvalidSkiaObject("ImageShader"))?,
            None => sk::shaders::color(sk::Color::TRANSPARENT),
        };
        builder
            .set_child(&child.name, shader)
            .map_err(|e| ResolveError::message(format!("child '{}': {e:?}", child.name)))?;
    }
    let shader = builder
        .make_shader(&sk::Matrix::new_identity())
        .ok_or(ResolveError::InvalidSkiaObject("RuntimeShader"))?;
    let mut paint = spec.base_paint.clone();
    paint.set_shader(shader);
    Ok(paint)
}

fn evaluate_filter_node(
    node: &FilterNodeSpec,
    ctx: Option<&ResolveCtx<'_>>,
) -> Result<sk::ImageFilter, ResolveError> {
    match node {
        FilterNodeSpec::Blur {
            sigma_x,
            sigma_y,
            tile_mode,
            crop,
            input,
        } => {
            let input_filter = match input {
                Some(child) => Some(evaluate_filter_node(child, ctx)?),
                None => None,
            };
            let crop_rect = crop.resolve_crop_rect(ctx);
            sk::image_filters::blur((*sigma_x, *sigma_y), *tile_mode, input_filter, crop_rect)
                .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::blur"))
        }
        FilterNodeSpec::Crop {
            rect,
            tile_mode,
            input,
        } => {
            let input_filter = match input {
                Some(child) => Some(evaluate_filter_node(child, ctx)?),
                None => None,
            };
            let r = rect
                .resolve_rect(ctx)
                .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::crop rect"))?;
            sk::image_filters::crop(r, *tile_mode, input_filter)
                .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::crop"))
        }
        FilterNodeSpec::MatrixTransform {
            matrix,
            sampling,
            input,
        } => {
            let input_filter = match input {
                Some(child) => Some(evaluate_filter_node(child, ctx)?),
                None => None,
            };
            let mat = match matrix {
                MatrixSpec::Static(m) => *m,
                MatrixSpec::Slot(slot) => {
                    let c = ctx.ok_or(ResolveError::SlotUnavailable)?;
                    *c.read(*slot)?
                }
            };
            sk::image_filters::matrix_transform(&mat, *sampling, input_filter)
                .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::matrix_transform"))
        }
        FilterNodeSpec::RuntimeShader {
            effect,
            sample_radius,
            child_shader_name,
            restrict_output_to_input_bounds,
            uniforms,
            input,
        } => {
            let input_filter = match input {
                Some(child) => Some(evaluate_filter_node(child, ctx)?),
                None => None,
            };
            let mut builder = sk::runtime_effect::RuntimeShaderBuilder::new(effect.clone());
            apply_uniforms_to_builder(&mut builder, uniforms, ctx)?;
            sk::image_filters::runtime_shader_with_options(
                &builder,
                *sample_radius,
                child_shader_name,
                input_filter,
                *restrict_output_to_input_bounds,
            )
            .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::runtime_shader"))
        }
        FilterNodeSpec::Blend {
            blender,
            uniforms,
            background,
            foreground,
            crop,
        } => {
            let bg = match background {
                Some(child) => Some(evaluate_filter_node(child, ctx)?),
                None => None,
            };
            let fg = match foreground {
                Some(child) => Some(evaluate_filter_node(child, ctx)?),
                None => None,
            };
            let bytes = pack_uniforms_bytes(blender, uniforms, ctx)?;
            let sk_blender = blender
                .make_blender(sk::Data::new_copy(&bytes), None)
                .ok_or(ResolveError::InvalidSkiaObject("RuntimeBlender"))?;
            let crop_rect = crop.resolve_crop_rect(ctx);
            sk::image_filters::blend(sk_blender, bg, fg, crop_rect)
                .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::blend"))
        }
        FilterNodeSpec::Shader {
            effect,
            uniforms,
            crop,
        } => {
            let mut builder = sk::runtime_effect::RuntimeShaderBuilder::new(effect.clone());
            apply_uniforms_to_builder(&mut builder, uniforms, ctx)?;
            let shader = builder
                .make_shader(&sk::Matrix::new_identity())
                .ok_or(ResolveError::InvalidSkiaObject("RuntimeShader"))?;
            let crop_rect = crop.resolve_crop_rect(ctx);
            sk::image_filters::shader(shader, crop_rect)
                .ok_or(ResolveError::InvalidSkiaObject("ImageFilter::shader"))
        }
    }
}

// ============================================================================
// Install `__lim_core.skia`
// ============================================================================

/// Builds the `__lim_core.skia` namespace object.
pub(crate) fn build_skia_namespace<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
) -> rquickjs::Result<Object<'js>> {
    let ns = Object::new(ctx.clone())?;

    // Color4f(r, g, b, a)
    ns.set(
        "Color4f",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, r: f64, g: f64, b: f64, a: f64| {
                let obj = Object::new(ctx)?;
                obj.set("r", r)?;
                obj.set("g", g)?;
                obj.set("b", b)?;
                obj.set("a", a)?;
                Ok::<_, rquickjs::Error>(obj)
            },
        )?,
    )?;

    // Matrix helpers
    let matrix = Object::new(ctx.clone())?;
    matrix.set(
        "identity",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| {
            matrix_to_js(&ctx, &sk::Matrix::new_identity())
        })?,
    )?;
    matrix.set(
        "translate",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, dx: f64, dy: f64| {
            matrix_to_js(&ctx, &sk::Matrix::translate((dx as f32, dy as f32)))
        })?,
    )?;
    matrix.set(
        "scale",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, sx: f64, sy: f64| {
            matrix_to_js(&ctx, &sk::Matrix::scale((sx as f32, sy as f32)))
        })?,
    )?;
    matrix.set(
        "rotate",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, deg: f64, px: Opt<f64>, py: Opt<f64>| {
                let m = match (px.0, py.0) {
                    (Some(x), Some(y)) => {
                        sk::Matrix::rotate_deg_pivot(deg as f32, (x as f32, y as f32))
                    }
                    _ => sk::Matrix::rotate_deg(deg as f32),
                };
                matrix_to_js(&ctx, &m)
            },
        )?,
    )?;
    ns.set("Matrix", matrix)?;

    // compileRuntimeShader(sksl)
    {
        let eng = engine.clone();
        ns.set(
            "compileRuntimeShader",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, sksl: String| {
                let effect = sk::RuntimeEffect::make_for_shader(sksl, None)
                    .map_err(|msg| throw_binding_error(&ctx, BindingError::SkslCompile(msg)))?;
                let key = to_js_result(
                    &ctx,
                    eng.with_resources_mut(|res| {
                        Ok(res.runtime_effects.insert(StoredRuntimeEffect {
                            kind: RuntimeEffectKind::Shader,
                            effect,
                        }))
                    }),
                )?;
                match eng.wrap_effect_key(&ctx, key, RuntimeEffectKind::Shader) {
                    Ok(val) => Ok(val),
                    Err(err) => {
                        let _ = eng.with_resources_mut(|res| {
                            res.runtime_effects.remove(key);
                            Ok(())
                        });
                        Err(err)
                    }
                }
            })?,
        )?;
    }

    // compileRuntimeBlender(sksl)
    {
        let eng = engine.clone();
        ns.set(
            "compileRuntimeBlender",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, sksl: String| {
                let effect = sk::RuntimeEffect::make_for_blender(sksl, None)
                    .map_err(|msg| throw_binding_error(&ctx, BindingError::SkslCompile(msg)))?;
                let key = to_js_result(
                    &ctx,
                    eng.with_resources_mut(|res| {
                        Ok(res.runtime_effects.insert(StoredRuntimeEffect {
                            kind: RuntimeEffectKind::Blender,
                            effect,
                        }))
                    }),
                )?;
                match eng.wrap_effect_key(&ctx, key, RuntimeEffectKind::Blender) {
                    Ok(val) => Ok(val),
                    Err(err) => {
                        let _ = eng.with_resources_mut(|res| {
                            res.runtime_effects.remove(key);
                            Ok(())
                        });
                        Err(err)
                    }
                }
            })?,
        )?;
    }

    // destroyRuntimeEffect(handle)
    {
        let eng = engine.clone();
        ns.set(
            "destroyRuntimeEffect",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, handle: Value<'js>| {
                let (key, _) = to_js_result(&ctx, eng.extract_effect_key(&handle, None))?;
                to_js_result(
                    &ctx,
                    eng.with_resources_mut(|res| {
                        res.runtime_effects.remove(key).ok_or(
                            BindingError::InvalidHandle("RuntimeEffectHandle already destroyed"),
                        )?;
                        Ok(())
                    }),
                )
            })?,
        )?;
    }

    // bindShaderPaint(spec) -> ReactivePaintHandle
    {
        let eng = engine.clone();
        ns.set(
            "bindShaderPaint",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, spec_val: Value<'js>| {
                let spec = to_js_result(&ctx, parse_bind_shader_paint(&eng, &spec_val))?;
                let key = to_js_result(
                    &ctx,
                    eng.with_resources_mut(|res| {
                        Ok(res.reactive_paints.insert(StoredReactivePaint::Spec(spec)))
                    }),
                )?;
                match eng.wrap_reactive_paint_key(&ctx, key) {
                    Ok(val) => Ok(val),
                    Err(err) => {
                        let _ = eng.with_resources_mut(|res| {
                            res.reactive_paints.remove(key);
                            Ok(())
                        });
                        Err(err)
                    }
                }
            })?,
        )?;
    }

    // bindBackdropFilter(spec) -> ReactiveImageFilterHandle
    {
        let eng = engine.clone();
        ns.set(
            "bindBackdropFilter",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, spec_val: Value<'js>| {
                let spec = to_js_result(&ctx, parse_bind_backdrop_filter(&eng, &spec_val))?;
                let key = to_js_result(
                    &ctx,
                    eng.with_resources_mut(|res| {
                        Ok(res
                            .reactive_filters
                            .insert(StoredReactiveFilter::Spec(spec)))
                    }),
                )?;
                match eng.wrap_reactive_filter_key(&ctx, key) {
                    Ok(val) => Ok(val),
                    Err(err) => {
                        let _ = eng.with_resources_mut(|res| {
                            res.reactive_filters.remove(key);
                            Ok(())
                        });
                        Err(err)
                    }
                }
            })?,
        )?;
    }

    // destroyReactive(handle)
    {
        let eng = engine.clone();
        ns.set(
            "destroyReactive",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, handle: Value<'js>| {
                if Class::<JsReactivePaintHandle>::from_value(&handle).is_ok() {
                    let key = to_js_result(&ctx, eng.extract_reactive_paint_key(&handle))?;
                    return to_js_result(
                        &ctx,
                        eng.with_resources_mut(|res| {
                            res.reactive_paints.remove(key).ok_or(
                                BindingError::InvalidHandle("ReactivePaintHandle already destroyed"),
                            )?;
                            Ok(())
                        }),
                    );
                }
                if Class::<JsReactiveImageFilterHandle>::from_value(&handle).is_ok() {
                    let key = to_js_result(&ctx, eng.extract_reactive_filter_key(&handle))?;
                    return to_js_result(
                        &ctx,
                        eng.with_resources_mut(|res| {
                            res.reactive_filters.remove(key).ok_or(
                                BindingError::InvalidHandle(
                                    "ReactiveImageFilterHandle already destroyed",
                                ),
                            )?;
                            Ok(())
                        }),
                    );
                }
                if Class::<JsReactivePictureHandle>::from_value(&handle).is_ok() {
                    let key = to_js_result(&ctx, eng.extract_reactive_picture_key(&handle))?;
                    return to_js_result(
                        &ctx,
                        eng.with_resources_mut(|res| {
                            res.reactive_pictures.remove(key).ok_or(
                                BindingError::InvalidHandle(
                                    "ReactivePictureHandle already destroyed",
                                ),
                            )?;
                            Ok(())
                        }),
                    );
                }
                Err(throw_binding_error(
                    &ctx,
                    BindingError::type_mismatch(
                        "ReactivePaintHandle, ReactiveImageFilterHandle, or ReactivePictureHandle",
                        format!("{:?}", handle.type_of()),
                    ),
                ))
            })?,
        )?;
    }

    // recordPicture(commands, cullRect?) -> PictureHandle
    {
        let eng = engine.clone();
        ns.set(
            "recordPicture",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, commands: Value<'js>, bounds: Opt<Value<'js>>| {
                    let pic = to_js_result(&ctx, record_picture_from_js(&commands, bounds.0.as_ref()))?;
                    let key = to_js_result(
                        &ctx,
                        eng.with_resources_mut(|res| Ok(res.pictures.insert(pic))),
                    )?;
                    match eng.wrap_picture_key(&ctx, key) {
                        Ok(val) => Ok(val),
                        Err(err) => {
                            let _ = eng.with_resources_mut(|res| {
                                res.pictures.remove(key);
                                Ok(())
                            });
                            Err(err)
                        }
                    }
                },
            )?,
        )?;
    }

    // destroyPicture(handle)
    {
        let eng = engine;
        ns.set(
            "destroyPicture",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, handle: Value<'js>| {
                if Class::<JsReactivePictureHandle>::from_value(&handle).is_ok() {
                    let key = to_js_result(&ctx, eng.extract_reactive_picture_key(&handle))?;
                    return to_js_result(
                        &ctx,
                        eng.with_resources_mut(|res| {
                            res.reactive_pictures.remove(key).ok_or(
                                BindingError::InvalidHandle(
                                    "ReactivePictureHandle already destroyed",
                                ),
                            )?;
                            Ok(())
                        }),
                    );
                }
                let key = to_js_result(&ctx, eng.extract_picture_key(&handle))?;
                to_js_result(
                    &ctx,
                    eng.with_resources_mut(|res| {
                        res.pictures.remove(key).ok_or(BindingError::InvalidHandle(
                            "PictureHandle already destroyed",
                        ))?;
                        Ok(())
                    }),
                )
            })?,
        )?;
    }

    Ok(ns)
}

// ============================================================================
// Parsing & Upfront Validation of Reactive Shaders & ImageFilter DAGs
// ============================================================================

fn push_dep_unique(deps: &mut Vec<Dependency>, dep: Dependency) {
    if !deps.contains(&dep) {
        deps.push(dep);
    }
}

fn lookup_runtime_effect(
    engine: &EngineHandle,
    val: &Value<'_>,
    expected_kind: RuntimeEffectKind,
) -> Result<sk::RuntimeEffect, BindingError> {
    let (eff_key, _) = engine.extract_effect_key(val, Some(expected_kind))?;
    engine.with_resources_ref(|res| {
        let stored = res
            .runtime_effects
            .get(eff_key)
            .ok_or(BindingError::InvalidHandle(
                "RuntimeEffectHandle has been destroyed",
            ))?;
        if stored.kind != expected_kind {
            return Err(BindingError::type_mismatch(
                expected_kind.as_str(),
                stored.kind.as_str(),
            ));
        }
        Ok(stored.effect.clone())
    })
}

fn parse_bind_shader_paint(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<ReactivePaintSpec, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "bindShaderPaint spec object",
            format!("{:?}", val.type_of()),
        ));
    };
    let eff_val: Value<'_> = obj
        .get("effect")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let effect = lookup_runtime_effect(engine, &eff_val, RuntimeEffectKind::Shader)?;

    let mut deps = Vec::new();
    let uniforms_val: Value<'_> = obj
        .get("uniforms")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let uniforms = parse_uniforms_map(engine, &effect, &uniforms_val, &mut deps)?;

    let children_val: Value<'_> = obj
        .get("children")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let children = parse_children_map(engine, &effect, &children_val, &mut deps)?;

    let paint_val: Value<'_> = obj
        .get("paint")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let base_paint = if paint_val.is_undefined() || paint_val.is_null() {
        let mut p = sk::Paint::default();
        p.set_anti_alias(true);
        p
    } else {
        parse_static_paint(&paint_val)?
    };

    Ok(ReactivePaintSpec {
        effect,
        uniforms,
        children,
        base_paint,
        deps,
    })
}

fn parse_bind_backdrop_filter(
    engine: &EngineHandle,
    val: &Value<'_>,
) -> Result<ReactiveFilterSpec, BindingError> {
    let mut deps = Vec::new();
    let root = parse_filter_node(engine, val, &mut deps)?;
    Ok(ReactiveFilterSpec { root, deps })
}

fn parse_filter_node(
    engine: &EngineHandle,
    val: &Value<'_>,
    deps: &mut Vec<Dependency>,
) -> Result<FilterNodeSpec, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "ImageFilterNode object",
            format!("{:?}", val.type_of()),
        ));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::invalid_spec("ImageFilterNode requires string 'kind'")
    })?;
    match kind.as_str() {
        "blur" => {
            let sigma_x = get_req_f32(obj, "sigmaX")?;
            let sigma_y = get_req_f32(obj, "sigmaY")?;
            if sigma_x < 0.0 || sigma_y < 0.0 {
                return Err(BindingError::invalid_spec("blur sigmaX/sigmaY must be >= 0"));
            }
            let tile_mode = get_opt_tile_mode(obj, "tileMode", sk::TileMode::Clamp)?;
            let crop = parse_opt_crop_spec(obj, "crop", deps)?;
            let input = parse_opt_child_filter(engine, obj, "input", deps)?;
            Ok(FilterNodeSpec::Blur {
                sigma_x,
                sigma_y,
                tile_mode,
                crop,
                input,
            })
        }
        "crop" => {
            let rect_val: Value<'_> = obj
                .get("rect")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let rect = parse_crop_spec(&rect_val, "crop.rect", deps)?;
            if matches!(rect, CropSpec::None) {
                return Err(BindingError::invalid_spec("crop node requires 'rect'"));
            }
            let tile_mode = get_opt_tile_mode(obj, "tileMode", sk::TileMode::Clamp)?;
            let input = parse_opt_child_filter(engine, obj, "input", deps)?;
            Ok(FilterNodeSpec::Crop {
                rect,
                tile_mode,
                input,
            })
        }
        "matrixTransform" => {
            let mat_val: Value<'_> = obj
                .get("matrix")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let matrix = if !mat_val.is_undefined() && !mat_val.is_null() {
                if Class::<JsSlotHandle>::from_value(&mat_val).is_ok() {
                    let slot = engine.extract_slot_matrix(&mat_val)?;
                    push_dep_unique(deps, slot.into());
                    MatrixSpec::Slot(slot)
                } else {
                    MatrixSpec::Static(parse_matrix(&mat_val)?)
                }
            } else {
                let sx = get_req_f32(obj, "scaleX")?;
                let sy = get_req_f32(obj, "scaleY")?;
                MatrixSpec::Static(sk::Matrix::scale((sx, sy)))
            };
            let sampling_val: Value<'_> = obj
                .get("sampling")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let sampling = parse_sampling_options(
                &sampling_val,
                sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
            )?;
            let input = parse_opt_child_filter(engine, obj, "input", deps)?;
            Ok(FilterNodeSpec::MatrixTransform {
                matrix,
                sampling,
                input,
            })
        }
        "runtimeShader" => {
            let eff_val: Value<'_> = obj
                .get("effect")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let effect = lookup_runtime_effect(engine, &eff_val, RuntimeEffectKind::Shader)?;
            let sample_radius = get_req_f32(obj, "sampleRadius")?;
            if sample_radius < 0.0 {
                return Err(BindingError::invalid_spec("sampleRadius must be >= 0"));
            }
            let child_shader_name: String = obj.get("childShaderName").map_err(|_| {
                BindingError::invalid_spec("runtimeShader requires string 'childShaderName'")
            })?;
            if effect.find_child(&child_shader_name).is_none() {
                return Err(BindingError::invalid_spec(format!(
                    "SkSL runtimeShader has no child shader named '{child_shader_name}'"
                )));
            }
            let restrict_val: Value<'_> = obj
                .get("restrictOutputToInputBounds")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let restrict_output_to_input_bounds = if restrict_val.is_undefined() || restrict_val.is_null() {
                false
            } else {
                restrict_val.as_bool().ok_or_else(|| {
                    BindingError::type_mismatch(
                        "boolean restrictOutputToInputBounds",
                        format!("{:?}", restrict_val.type_of()),
                    )
                })?
            };
            let uniforms_val: Value<'_> = obj
                .get("uniforms")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let uniforms = parse_uniforms_map(engine, &effect, &uniforms_val, deps)?;
            let input = parse_opt_child_filter(engine, obj, "input", deps)?;
            Ok(FilterNodeSpec::RuntimeShader {
                effect,
                sample_radius,
                child_shader_name,
                restrict_output_to_input_bounds,
                uniforms,
                input,
            })
        }
        "blend" => {
            let blender_val: Value<'_> = obj
                .get("blender")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let blender = lookup_runtime_effect(engine, &blender_val, RuntimeEffectKind::Blender)?;
            let uniforms_val: Value<'_> = obj
                .get("uniforms")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let uniforms = parse_uniforms_map(engine, &blender, &uniforms_val, deps)?;
            let background = parse_opt_child_filter(engine, obj, "background", deps)?;
            let foreground = parse_opt_child_filter(engine, obj, "foreground", deps)?;
            let crop = parse_opt_crop_spec(obj, "crop", deps)?;
            Ok(FilterNodeSpec::Blend {
                blender,
                uniforms,
                background,
                foreground,
                crop,
            })
        }
        "shader" => {
            let eff_val: Value<'_> = obj
                .get("effect")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let effect = lookup_runtime_effect(engine, &eff_val, RuntimeEffectKind::Shader)?;
            let uniforms_val: Value<'_> = obj
                .get("uniforms")
                .map_err(|e| BindingError::Js(e.to_string()))?;
            let uniforms = parse_uniforms_map(engine, &effect, &uniforms_val, deps)?;
            let crop = parse_opt_crop_spec(obj, "crop", deps)?;
            Ok(FilterNodeSpec::Shader {
                effect,
                uniforms,
                crop,
            })
        }
        other => Err(BindingError::invalid_spec(format!(
            "unknown ImageFilterNode kind '{other}'"
        ))),
    }
}

fn parse_opt_child_filter(
    engine: &EngineHandle,
    obj: &Object<'_>,
    key: &str,
    deps: &mut Vec<Dependency>,
) -> Result<Option<Box<FilterNodeSpec>>, BindingError> {
    let val: Value<'_> = obj.get(key).map_err(|e| BindingError::Js(e.to_string()))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    Ok(Some(Box::new(parse_filter_node(engine, &val, deps)?)))
}

fn parse_opt_crop_spec(
    obj: &Object<'_>,
    key: &str,
    deps: &mut Vec<Dependency>,
) -> Result<CropSpec, BindingError> {
    let val: Value<'_> = obj.get(key).map_err(|e| BindingError::Js(e.to_string()))?;
    parse_crop_spec(&val, key, deps)
}

fn parse_crop_spec(
    val: &Value<'_>,
    field: &str,
    deps: &mut Vec<Dependency>,
) -> Result<CropSpec, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(CropSpec::None);
    }
    if let Some(s) = val.as_string() {
        let txt = s.to_string().map_err(|e| BindingError::Js(e.to_string()))?;
        if txt == "selfBox" {
            push_dep_unique(deps, Dependency::SelfSize);
            return Ok(CropSpec::SelfBoxOutset(0.0, 0.0));
        }
        return Err(BindingError::invalid_spec(format!(
            "invalid crop string '{txt}' for '{field}'"
        )));
    }
    if let Some(obj) = val.as_object()
        && !val.is_array()
    {
        let outset_val: Value<'_> = obj
            .get("outset")
            .map_err(|e| BindingError::Js(e.to_string()))?;
        if !outset_val.is_undefined() && !outset_val.is_null() {
            let o = require_f32(&outset_val, "crop.outset")?;
            push_dep_unique(deps, Dependency::SelfSize);
            return Ok(CropSpec::SelfBoxOutset(o, o));
        }
        let ox_val: Value<'_> = obj
            .get("outsetX")
            .map_err(|e| BindingError::Js(e.to_string()))?;
        let oy_val: Value<'_> = obj
            .get("outsetY")
            .map_err(|e| BindingError::Js(e.to_string()))?;
        if !ox_val.is_undefined() || !oy_val.is_undefined() {
            let ox = if ox_val.is_undefined() {
                0.0
            } else {
                require_f32(&ox_val, "crop.outsetX")?
            };
            let oy = if oy_val.is_undefined() {
                0.0
            } else {
                require_f32(&oy_val, "crop.outsetY")?
            };
            push_dep_unique(deps, Dependency::SelfSize);
            return Ok(CropSpec::SelfBoxOutset(ox, oy));
        }
    }
    let rect = parse_rect(val, field)?;
    let crop = CropSpec::Static(rect);
    if crop.uses_self_size() {
        push_dep_unique(deps, Dependency::SelfSize);
    }
    Ok(crop)
}

fn uniform_component_info(ty: sk::runtime_effect::uniform::Type) -> (bool, usize) {
    use sk::runtime_effect::uniform::Type;
    match ty {
        Type::Float => (true, 1),
        Type::Float2 => (true, 2),
        Type::Float3 => (true, 3),
        Type::Float4 => (true, 4),
        Type::Float2x2 => (true, 4),
        Type::Float3x3 => (true, 9),
        Type::Float4x4 => (true, 16),
        Type::Int => (false, 1),
        Type::Int2 => (false, 2),
        Type::Int3 => (false, 3),
        Type::Int4 => (false, 4),
    }
}

fn parse_uniforms_map(
    engine: &EngineHandle,
    effect: &sk::RuntimeEffect,
    val: &Value<'_>,
    deps: &mut Vec<Dependency>,
) -> Result<Vec<UniformBinding>, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(Vec::new());
    }
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "uniforms record object",
            format!("{:?}", val.type_of()),
        ));
    };

    let mut out = Vec::new();
    for entry in obj.props::<String, Value<'_>>() {
        let (name, uval) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if uval.is_undefined() {
            continue;
        }
        let Some(uinfo) = effect.find_uniform(&name) else {
            return Err(BindingError::invalid_spec(format!(
                "unknown SkSL uniform '{name}'"
            )));
        };
        let (is_float, elem_components) = uniform_component_info(uinfo.ty());
        let expected_len = elem_components * (uinfo.count().max(1) as usize);

        let source = if Class::<JsSlotHandle>::from_value(&uval).is_ok() {
            let slot = engine.extract_slot(&uval)?;
            if !is_float {
                return Err(BindingError::invalid_spec(format!(
                    "cannot bind float Slot to integer uniform '{name}'"
                )));
            }
            match (slot, expected_len) {
                (TypedSlot::Scalar(s), 1) => {
                    push_dep_unique(deps, s.into());
                    UniformSource::SlotScalar(s)
                }
                (TypedSlot::Vec2(s), 2) => {
                    push_dep_unique(deps, s.into());
                    UniformSource::SlotVec2(s)
                }
                (TypedSlot::Vec4(s), 4) => {
                    push_dep_unique(deps, s.into());
                    UniformSource::SlotVec4(s)
                }
                (TypedSlot::Matrix(s), 9) => {
                    push_dep_unique(deps, s.into());
                    UniformSource::SlotMatrix(s)
                }
                (other, len) => {
                    return Err(BindingError::invalid_spec(format!(
                        "slot kind '{}' does not match SkSL uniform '{}' (expects {len} float components)",
                        other.kind().as_str(),
                        name
                    )));
                }
            }
        } else if let Some(uobj) = uval.as_object()
            && !uval.is_array()
        {
            let builtin: Option<String> = uobj.get("builtin").ok();
            match builtin.as_deref() {
                Some("selfSize") => {
                    if !is_float || expected_len != 2 {
                        return Err(BindingError::invalid_spec(format!(
                            "builtin 'selfSize' requires float2 uniform, but '{name}' expects {expected_len} components"
                        )));
                    }
                    push_dep_unique(deps, Dependency::SelfSize);
                    UniformSource::BuiltinSelfSize
                }
                Some(other) => {
                    return Err(BindingError::invalid_spec(format!(
                        "unknown uniform builtin '{other}' for '{name}'"
                    )));
                }
                None => {
                    return Err(BindingError::invalid_spec(format!(
                        "invalid uniform object for '{name}'; expected number, number[], SlotHandle, or {{ builtin: 'selfSize' }}"
                    )));
                }
            }
        } else if let Some(n) = uval.as_number() {
            if !n.is_finite() {
                return Err(BindingError::invalid_spec(format!(
                    "non-finite number for uniform '{name}'"
                )));
            }
            if expected_len != 1 {
                return Err(BindingError::invalid_spec(format!(
                    "uniform '{name}' expects {expected_len} components, got scalar number"
                )));
            }
            if is_float {
                UniformSource::StaticFloat(vec![n as f32])
            } else {
                UniformSource::StaticInt(vec![n as i32])
            }
        } else if let Some(arr) = uval.as_array() {
            if arr.len() != expected_len {
                return Err(BindingError::invalid_spec(format!(
                    "uniform '{name}' expects {expected_len} components, got array of length {}",
                    arr.len()
                )));
            }
            if is_float {
                let mut vals = Vec::with_capacity(expected_len);
                for item in arr.iter::<Value<'_>>() {
                    let v = item.map_err(|e| BindingError::Js(e.to_string()))?;
                    vals.push(require_f32(&v, &name)?);
                }
                UniformSource::StaticFloat(vals)
            } else {
                let mut vals = Vec::with_capacity(expected_len);
                for item in arr.iter::<Value<'_>>() {
                    let v = item.map_err(|e| BindingError::Js(e.to_string()))?;
                    let f = require_f32(&v, &name)?;
                    vals.push(f as i32);
                }
                UniformSource::StaticInt(vals)
            }
        } else {
            return Err(BindingError::type_mismatch(
                "number | number[] | SlotHandle | { builtin: 'selfSize' }",
                format!("{:?}", uval.type_of()),
            ));
        };

        out.push(UniformBinding {
            name,
            offset: uinfo.offset(),
            size_in_bytes: uinfo.size_in_bytes(),
            source,
        });
    }

    Ok(out)
}

fn parse_children_map(
    engine: &EngineHandle,
    effect: &sk::RuntimeEffect,
    val: &Value<'_>,
    deps: &mut Vec<Dependency>,
) -> Result<Vec<ImageChildBinding>, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(Vec::new());
    }
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "children record object",
            format!("{:?}", val.type_of()),
        ));
    };
    let mut out = Vec::new();
    for entry in obj.props::<String, Value<'_>>() {
        let (name, cval) = entry.map_err(|e| BindingError::Js(e.to_string()))?;
        if cval.is_undefined() {
            continue;
        }
        if effect.find_child(&name).is_none() {
            return Err(BindingError::invalid_spec(format!(
                "unknown SkSL child '{name}'"
            )));
        }
        let slot = engine.extract_slot_image(&cval)?;
        push_dep_unique(deps, slot.into());
        out.push(ImageChildBinding {
            name,
            slot,
            tile_mode: (sk::TileMode::Clamp, sk::TileMode::Clamp),
            sampling: sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
        });
    }
    Ok(out)
}

// ============================================================================
// Picture Recording (`recordPicture`)
// ============================================================================

fn record_picture_from_js(
    commands_val: &Value<'_>,
    bounds_val: Option<&Value<'_>>,
) -> Result<sk::Picture, BindingError> {
    let Some(arr) = commands_val.as_array() else {
        return Err(BindingError::type_mismatch(
            "Picture command array",
            format!("{:?}", commands_val.type_of()),
        ));
    };

    enum Cmd {
        Rect(sk::Rect, sk::Paint),
        RRect(sk::RRect, sk::Paint),
        Circle(sk::Point, f32, sk::Paint),
        Line(sk::Point, sk::Point, sk::Paint),
        Path(sk::Path, sk::Paint),
        #[cfg(feature = "textlayout")]
        Text {
            text: String,
            x: f32,
            y: f32,
            font_size: f32,
            color: sk::Color4f,
            max_width: f32,
            font_family: Option<String>,
        },
    }

    let mut parsed = Vec::with_capacity(arr.len());
    let mut union_rect: Option<sk::Rect> = None;
    let mut expand_union = |r: sk::Rect| {
        if r.is_finite() {
            union_rect = Some(match union_rect {
                Some(prev) => sk::Rect::join2(prev, r),
                None => r,
            });
        }
    };

    for item in arr.iter::<Value<'_>>() {
        let v = item.map_err(|e| BindingError::Js(e.to_string()))?;
        let Some(obj) = v.as_object() else {
            return Err(BindingError::type_mismatch(
                "Picture command object",
                format!("{:?}", v.type_of()),
            ));
        };
        let op: String = obj.get("op").map_err(|_| {
            BindingError::invalid_spec("Picture command requires string 'op'")
        })?;
        match op.as_str() {
            "drawRect" => {
                let rval: Value<'_> = obj.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
                let rect = parse_rect(&rval, "drawRect.rect")?;
                let pval: Value<'_> = obj.get("paint").map_err(|e| BindingError::Js(e.to_string()))?;
                let paint = parse_static_paint(&pval)?;
                expand_union(rect.with_outset((paint.stroke_width() + 2.0, paint.stroke_width() + 2.0)));
                parsed.push(Cmd::Rect(rect, paint));
            }
            "drawRRect" => {
                let rrect = parse_rrect_from_obj(obj)?;
                let pval: Value<'_> = obj.get("paint").map_err(|e| BindingError::Js(e.to_string()))?;
                let paint = parse_static_paint(&pval)?;
                expand_union(
                    rrect
                        .bounds()
                        .with_outset((paint.stroke_width() + 2.0, paint.stroke_width() + 2.0)),
                );
                parsed.push(Cmd::RRect(rrect, paint));
            }
            "drawCircle" => {
                let cx = get_req_f32(obj, "cx")?;
                let cy = get_req_f32(obj, "cy")?;
                let radius = get_req_f32(obj, "radius")?;
                let pval: Value<'_> = obj.get("paint").map_err(|e| BindingError::Js(e.to_string()))?;
                let paint = parse_static_paint(&pval)?;
                let pad = radius.abs() + paint.stroke_width() + 2.0;
                expand_union(sk::Rect::from_ltrb(cx - pad, cy - pad, cx + pad, cy + pad));
                parsed.push(Cmd::Circle(sk::Point::new(cx, cy), radius, paint));
            }
            "drawLine" => {
                let x0 = get_req_f32(obj, "x0")?;
                let y0 = get_req_f32(obj, "y0")?;
                let x1 = get_req_f32(obj, "x1")?;
                let y1 = get_req_f32(obj, "y1")?;
                let pval: Value<'_> = obj.get("paint").map_err(|e| BindingError::Js(e.to_string()))?;
                let paint = parse_static_paint(&pval)?;
                let pad = paint.stroke_width() + 2.0;
                expand_union(sk::Rect::from_ltrb(
                    x0.min(x1) - pad,
                    y0.min(y1) - pad,
                    x0.max(x1) + pad,
                    y0.max(y1) + pad,
                ));
                parsed.push(Cmd::Line(sk::Point::new(x0, y0), sk::Point::new(x1, y1), paint));
            }
            "drawPath" => {
                let path_val: Value<'_> =
                    obj.get("path").map_err(|e| BindingError::Js(e.to_string()))?;
                let path = parse_path(&path_val)?;
                let pval: Value<'_> = obj.get("paint").map_err(|e| BindingError::Js(e.to_string()))?;
                let paint = parse_static_paint(&pval)?;
                expand_union(
                    path.bounds()
                        .with_outset((paint.stroke_width() + 2.0, paint.stroke_width() + 2.0)),
                );
                parsed.push(Cmd::Path(path, paint));
            }
            "drawText" => {
                #[cfg(not(feature = "textlayout"))]
                {
                    return Err(BindingError::invalid_spec(
                        "drawText requires lim-rquickjs feature 'textlayout'",
                    ));
                }
                #[cfg(feature = "textlayout")]
                {
                    let text: String = obj.get("text").map_err(|_| {
                        BindingError::invalid_spec("drawText requires string 'text'")
                    })?;
                    let x = get_opt_f32(obj, "x", 0.0)?;
                    let y = get_opt_f32(obj, "y", 0.0)?;
                    let font_size = get_opt_f32(obj, "fontSize", 16.0)?;
                    let max_width = get_opt_f32(obj, "maxWidth", 10_000.0)?;
                    let color_val: Value<'_> =
                        obj.get("color").map_err(|e| BindingError::Js(e.to_string()))?;
                    let color = if color_val.is_undefined() || color_val.is_null() {
                        let pval: Value<'_> =
                            obj.get("paint").map_err(|e| BindingError::Js(e.to_string()))?;
                        if pval.is_undefined() || pval.is_null() {
                            sk::Color4f::new(1.0, 1.0, 1.0, 1.0)
                        } else {
                            parse_static_paint(&pval)?.color4f()
                        }
                    } else {
                        parse_color4f(&color_val)?
                    };
                    let ff_val: Value<'_> = obj
                        .get("fontFamily")
                        .map_err(|e| BindingError::Js(e.to_string()))?;
                    let font_family = if ff_val.is_undefined() || ff_val.is_null() {
                        None
                    } else {
                        Some(
                            ff_val
                                .as_string()
                                .ok_or_else(|| {
                                    BindingError::type_mismatch(
                                        "string fontFamily",
                                        format!("{:?}", ff_val.type_of()),
                                    )
                                })?
                                .to_string()
                                .map_err(|e| BindingError::Js(e.to_string()))?,
                        )
                    };
                    expand_union(sk::Rect::from_xywh(
                        x,
                        y,
                        max_width.min((text.chars().count().max(1) as f32) * font_size * 1.5),
                        font_size * 2.0,
                    ));
                    parsed.push(Cmd::Text {
                        text,
                        x,
                        y,
                        font_size,
                        color,
                        max_width,
                        font_family,
                    });
                }
            }
            other => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown recordPicture command op '{other}'"
                )));
            }
        }
    }

    let cull_rect = match bounds_val {
        Some(v) if !v.is_undefined() && !v.is_null() => parse_rect(v, "recordPicture.bounds")?,
        _ => union_rect.unwrap_or_else(|| sk::Rect::from_wh(1.0, 1.0)),
    };

    let mut recorder = sk::PictureRecorder::new();
    let canvas = recorder.begin_recording(cull_rect, false);

    for cmd in parsed {
        match cmd {
            Cmd::Rect(r, p) => {
                canvas.draw_rect(r, &p);
            }
            Cmd::RRect(rr, p) => {
                canvas.draw_rrect(rr, &p);
            }
            Cmd::Circle(c, rad, p) => {
                canvas.draw_circle(c, rad, &p);
            }
            Cmd::Line(a, b, p) => {
                canvas.draw_line(a, b, &p);
            }
            Cmd::Path(path, p) => {
                canvas.draw_path(&path, &p);
            }
            #[cfg(feature = "textlayout")]
            Cmd::Text {
                text,
                x,
                y,
                font_size,
                color,
                max_width,
                font_family,
            } => {
                let mut font_collection = sk::textlayout::FontCollection::new();
                font_collection.set_default_font_manager(sk::FontMgr::new(), None);
                let para_style = sk::textlayout::ParagraphStyle::new();
                let mut ts = sk::textlayout::TextStyle::new();
                ts.set_font_size(font_size);
                ts.set_color(color.to_color());
                if let Some(fam) = font_family {
                    ts.set_font_families(&[fam.as_str()]);
                }
                let mut builder =
                    sk::textlayout::ParagraphBuilder::new(&para_style, font_collection);
                builder.push_style(&ts);
                builder.add_text(&text);
                let mut paragraph = builder.build();
                paragraph.layout(max_width.max(1.0));
                paragraph.paint(canvas, (x, y));
            }
        }
    }

    recorder
        .finish_recording_as_picture(Some(&cull_rect))
        .ok_or_else(|| BindingError::invalid_spec("failed to finish Skia Picture recording"))
}

// ============================================================================
// Shared Native Skia Value Parsers & Formatters
// ============================================================================

pub(crate) fn require_f32(val: &Value<'_>, field: &str) -> Result<f32, BindingError> {
    let n = val.as_number().ok_or_else(|| {
        BindingError::type_mismatch(
            "finite number",
            format!("{:?} for '{field}'", val.type_of()),
        )
    })? as f32;
    if !n.is_finite() {
        return Err(BindingError::invalid_spec(format!(
            "non-finite number for '{field}'"
        )));
    }
    Ok(n)
}

pub(crate) fn get_req_f32(obj: &Object<'_>, key: &str) -> Result<f32, BindingError> {
    let val: Value<'_> = obj.get(key).map_err(|e| BindingError::Js(e.to_string()))?;
    require_f32(&val, key)
}

pub(crate) fn get_opt_f32(obj: &Object<'_>, key: &str, default: f32) -> Result<f32, BindingError> {
    let val: Value<'_> = obj.get(key).map_err(|e| BindingError::Js(e.to_string()))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    require_f32(&val, key)
}

pub(crate) fn parse_color4f(val: &Value<'_>) -> Result<sk::Color4f, BindingError> {
    if let Some(arr) = val.as_array() {
        if arr.len() != 4 {
            return Err(BindingError::invalid_spec("Color4f array must have length 4"));
        }
        let r = require_f32(
            &arr.get::<Value<'_>>(0).map_err(|e| BindingError::Js(e.to_string()))?,
            "color[0]",
        )?;
        let g = require_f32(
            &arr.get::<Value<'_>>(1).map_err(|e| BindingError::Js(e.to_string()))?,
            "color[1]",
        )?;
        let b = require_f32(
            &arr.get::<Value<'_>>(2).map_err(|e| BindingError::Js(e.to_string()))?,
            "color[2]",
        )?;
        let a = require_f32(
            &arr.get::<Value<'_>>(3).map_err(|e| BindingError::Js(e.to_string()))?,
            "color[3]",
        )?;
        return Ok(sk::Color4f::new(r, g, b, a));
    }
    if let Some(obj) = val.as_object() {
        let r = get_req_f32(obj, "r")?;
        let g = get_req_f32(obj, "g")?;
        let b = get_req_f32(obj, "b")?;
        let a = get_opt_f32(obj, "a", 1.0)?;
        return Ok(sk::Color4f::new(r, g, b, a));
    }
    Err(BindingError::type_mismatch(
        "Color4f ({ r, g, b, a } or [r, g, b, a])",
        format!("{:?}", val.type_of()),
    ))
}

pub(crate) fn parse_matrix(val: &Value<'_>) -> Result<sk::Matrix, BindingError> {
    let Some(arr) = val.as_array() else {
        return Err(BindingError::type_mismatch(
            "Matrix (number[9])",
            format!("{:?}", val.type_of()),
        ));
    };
    if arr.len() != 9 {
        return Err(BindingError::invalid_spec(format!(
            "Matrix array must have length 9, got {}",
            arr.len()
        )));
    }
    let mut vals = [0.0f32; 9];
    for (i, slot) in vals.iter_mut().enumerate() {
        let v: Value<'_> = arr.get(i).map_err(|e| BindingError::Js(e.to_string()))?;
        *slot = require_f32(&v, "matrix")?;
    }
    let mut m = sk::Matrix::new_identity();
    m.set_9(&vals);
    Ok(m)
}

pub(crate) fn matrix_to_js<'js>(ctx: &Ctx<'js>, m: &sk::Matrix) -> rquickjs::Result<Array<'js>> {
    let mut vals = [0.0f32; 9];
    m.get_9(&mut vals);
    let arr = Array::new(ctx.clone())?;
    for (i, v) in vals.iter().enumerate() {
        arr.set(i, *v as f64)?;
    }
    Ok(arr)
}

pub(crate) fn parse_rect(val: &Value<'_>, field: &str) -> Result<sk::Rect, BindingError> {
    if let Some(arr) = val.as_array() {
        if arr.len() != 4 {
            return Err(BindingError::invalid_spec(format!(
                "{field} rect tuple must be [l, t, r, b] (length 4)"
            )));
        }
        let l = require_f32(
            &arr.get::<Value<'_>>(0).map_err(|e| BindingError::Js(e.to_string()))?,
            field,
        )?;
        let t = require_f32(
            &arr.get::<Value<'_>>(1).map_err(|e| BindingError::Js(e.to_string()))?,
            field,
        )?;
        let r = require_f32(
            &arr.get::<Value<'_>>(2).map_err(|e| BindingError::Js(e.to_string()))?,
            field,
        )?;
        let b = require_f32(
            &arr.get::<Value<'_>>(3).map_err(|e| BindingError::Js(e.to_string()))?,
            field,
        )?;
        return Ok(sk::Rect::from_ltrb(l, t, r, b));
    }
    if let Some(obj) = val.as_object() {
        let left_val: Value<'_> = obj
            .get("left")
            .map_err(|e| BindingError::Js(e.to_string()))?;
        if !left_val.is_undefined() {
            let l = require_f32(&left_val, field)?;
            let t = get_req_f32(obj, "top")?;
            let r = get_req_f32(obj, "right")?;
            let b = get_req_f32(obj, "bottom")?;
            return Ok(sk::Rect::from_ltrb(l, t, r, b));
        }
        let x = get_req_f32(obj, "x")?;
        let y = get_req_f32(obj, "y")?;
        let w = get_req_f32(obj, "width")?;
        let h = get_req_f32(obj, "height")?;
        return Ok(sk::Rect::from_xywh(x, y, w, h));
    }
    Err(BindingError::type_mismatch(
        "Rect ([l, t, r, b] or { left, top, right, bottom } or { x, y, width, height })",
        format!("{:?} for '{field}'", val.type_of()),
    ))
}

pub(crate) fn parse_rrect_from_obj(obj: &Object<'_>) -> Result<sk::RRect, BindingError> {
    let rect_val: Value<'_> = obj.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
    let rect = parse_rect(&rect_val, "rrect.rect")?;
    let radii_val: Value<'_> = obj.get("radii").map_err(|e| BindingError::Js(e.to_string()))?;
    if !radii_val.is_undefined() && !radii_val.is_null() {
        let Some(arr) = radii_val.as_array() else {
            return Err(BindingError::type_mismatch(
                "radii number[8]",
                format!("{:?}", radii_val.type_of()),
            ));
        };
        if arr.len() != 8 {
            return Err(BindingError::invalid_spec(
                "rrect.radii must have 8 numbers [tlx, tly, trx, try, brx, bry, blx, bly]",
            ));
        }
        let mut r = [0.0f32; 8];
        for (i, slot) in r.iter_mut().enumerate() {
            let v: Value<'_> = arr.get(i).map_err(|e| BindingError::Js(e.to_string()))?;
            *slot = require_f32(&v, "rrect.radii")?;
        }
        let corners = [
            sk::Point::new(r[0], r[1]),
            sk::Point::new(r[2], r[3]),
            sk::Point::new(r[4], r[5]),
            sk::Point::new(r[6], r[7]),
        ];
        return Ok(sk::RRect::new_rect_radii(rect, &corners));
    }
    let radius_val: Value<'_> = obj.get("radius").map_err(|e| BindingError::Js(e.to_string()))?;
    if !radius_val.is_undefined() && !radius_val.is_null() {
        let r = require_f32(&radius_val, "rrect.radius")?;
        return Ok(sk::RRect::new_rect_xy(rect, r, r));
    }
    let rx = get_opt_f32(obj, "rx", 0.0)?;
    let ry = get_opt_f32(obj, "ry", rx)?;
    Ok(sk::RRect::new_rect_xy(rect, rx, ry))
}

const MAX_SVG_PATH_BYTES: usize = 65_536;
const MAX_SVG_PATH_VERBS: usize = 16_384;
const MAX_SVG_PATH_POINTS: usize = 65_536;
const MIN_GRADIENT_STOPS: usize = 2;
const MAX_GRADIENT_STOPS: usize = 64;

fn parse_vec2(val: &Value<'_>, field: &str) -> Result<sk::Point, BindingError> {
    let Some(arr) = val.as_array() else {
        return Err(BindingError::type_mismatch(
            "Vec2 ([x, y])",
            format!("{:?} for '{field}'", val.type_of()),
        ));
    };
    if arr.len() != 2 {
        return Err(BindingError::invalid_spec(format!(
            "'{field}' must be [x, y] (length 2), got length {}",
            arr.len()
        )));
    }
    let x = require_f32(
        &arr.get::<Value<'_>>(0)
            .map_err(|e| BindingError::Js(e.to_string()))?,
        field,
    )?;
    let y = require_f32(
        &arr.get::<Value<'_>>(1)
            .map_err(|e| BindingError::Js(e.to_string()))?,
        field,
    )?;
    Ok(sk::Point::new(x, y))
}

fn parse_gradient_shader(val: &Value<'_>) -> Result<sk::Shader, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "GradientSpec object",
            format!("{:?}", val.type_of()),
        ));
    };
    let kind: String = obj.get("kind").map_err(|_| {
        BindingError::invalid_spec("Paint gradient requires string 'kind' ('linear')")
    })?;
    if kind != "linear" {
        return Err(BindingError::invalid_spec(format!(
            "unsupported gradient kind '{kind}' (expected 'linear')"
        )));
    }

    let start_val: Value<'_> = obj
        .get("start")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let end_val: Value<'_> = obj
        .get("end")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let start = parse_vec2(&start_val, "gradient.start")?;
    let end = parse_vec2(&end_val, "gradient.end")?;

    let colors_val: Value<'_> = obj
        .get("colors")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let Some(colors_arr) = colors_val.as_array() else {
        return Err(BindingError::type_mismatch(
            "gradient.colors array",
            format!("{:?}", colors_val.type_of()),
        ));
    };
    if !(MIN_GRADIENT_STOPS..=MAX_GRADIENT_STOPS).contains(&colors_arr.len()) {
        return Err(BindingError::invalid_spec(format!(
            "gradient.colors must have between {MIN_GRADIENT_STOPS} and {MAX_GRADIENT_STOPS} stops, got {}",
            colors_arr.len()
        )));
    }
    let mut colors = Vec::with_capacity(colors_arr.len());
    for item in colors_arr.iter::<Value<'_>>() {
        let cv = item.map_err(|e| BindingError::Js(e.to_string()))?;
        colors.push(parse_color4f(&cv)?);
    }

    let pos_val: Value<'_> = obj
        .get("positions")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let positions = if pos_val.is_undefined() || pos_val.is_null() {
        None
    } else {
        let Some(pos_arr) = pos_val.as_array() else {
            return Err(BindingError::type_mismatch(
                "gradient.positions number[]",
                format!("{:?}", pos_val.type_of()),
            ));
        };
        if pos_arr.len() != colors.len() {
            return Err(BindingError::invalid_spec(format!(
                "gradient.positions length ({}) must match gradient.colors length ({})",
                pos_arr.len(),
                colors.len()
            )));
        }
        let mut parsed = Vec::with_capacity(pos_arr.len());
        let mut prev: Option<f32> = None;
        for item in pos_arr.iter::<Value<'_>>() {
            let pv = item.map_err(|e| BindingError::Js(e.to_string()))?;
            let p = require_f32(&pv, "gradient.positions")?;
            if !(0.0..=1.0).contains(&p) {
                return Err(BindingError::invalid_spec(format!(
                    "gradient.positions value {p} must be within [0, 1]"
                )));
            }
            if let Some(last) = prev
                && p < last
            {
                return Err(BindingError::invalid_spec(
                    "gradient.positions must be monotonically non-decreasing",
                ));
            }
            prev = Some(p);
            parsed.push(p);
        }
        Some(parsed)
    };

    let tile_mode = get_opt_tile_mode(obj, "tileMode", sk::TileMode::Clamp)?;
    let grad_colors = sk::gradient::Colors::new(&colors, positions.as_deref(), tile_mode, None);
    let gradient = sk::gradient::Gradient::new(grad_colors, sk::gradient::Interpolation::default());
    sk::gradient::shaders::linear_gradient((start, end), &gradient, None)
        .ok_or_else(|| BindingError::invalid_spec("failed to construct linear gradient shader"))
}

pub(crate) fn parse_path(val: &Value<'_>) -> Result<sk::Path, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "Path spec object ({ commands: [...] } or { svg: string })",
            format!("{:?}", val.type_of()),
        ));
    };

    let ft_val: Value<'_> = obj
        .get("fillType")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let fill_type = if ft_val.is_undefined() || ft_val.is_null() {
        None
    } else {
        let txt = ft_val
            .as_string()
            .ok_or_else(|| {
                BindingError::type_mismatch(
                    "PathFillType string",
                    format!("{:?}", ft_val.type_of()),
                )
            })?
            .to_string()
            .map_err(|e| BindingError::Js(e.to_string()))?;
        let ft = match txt.as_str() {
            "winding" => sk::PathFillType::Winding,
            "evenOdd" => sk::PathFillType::EvenOdd,
            "inverseWinding" => sk::PathFillType::InverseWinding,
            "inverseEvenOdd" => sk::PathFillType::InverseEvenOdd,
            other => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown PathFillType '{other}'"
                )));
            }
        };
        Some(ft)
    };

    let svg_val: Value<'_> = obj.get("svg").map_err(|e| BindingError::Js(e.to_string()))?;
    let cmds_val: Value<'_> = obj
        .get("commands")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    let has_svg = !svg_val.is_undefined() && !svg_val.is_null();
    let has_cmds = !cmds_val.is_undefined() && !cmds_val.is_null();
    if has_svg && has_cmds {
        return Err(BindingError::invalid_spec(
            "Path spec cannot provide both 'svg' and 'commands'",
        ));
    }

    let mut path = if has_svg {
        let svg = svg_val
            .as_string()
            .ok_or_else(|| {
                BindingError::type_mismatch("SVG path string", format!("{:?}", svg_val.type_of()))
            })?
            .to_string()
            .map_err(|e| BindingError::Js(e.to_string()))?;
        if svg.len() > MAX_SVG_PATH_BYTES {
            return Err(BindingError::invalid_spec(format!(
                "Path 'svg' length {} exceeds maximum {MAX_SVG_PATH_BYTES} bytes",
                svg.len()
            )));
        }
        if svg.trim().is_empty() {
            return Err(BindingError::invalid_spec("Path 'svg' must not be empty"));
        }
        if svg.contains('\0') {
            return Err(BindingError::invalid_spec(
                "Path 'svg' must not contain NUL bytes",
            ));
        }
        let lower = svg.to_ascii_lowercase();
        if lower.contains("nan") || lower.contains("inf") {
            return Err(BindingError::invalid_spec(
                "Path 'svg' contains non-finite numeric literal",
            ));
        }
        let parsed = sk::Path::from_svg(&svg)
            .ok_or_else(|| BindingError::invalid_spec("invalid SVG path string"))?;
        if parsed.count_verbs() > MAX_SVG_PATH_VERBS || parsed.count_points() > MAX_SVG_PATH_POINTS
        {
            return Err(BindingError::invalid_spec(format!(
                "Path 'svg' exceeds limits (verbs: {}/{MAX_SVG_PATH_VERBS}, points: {}/{MAX_SVG_PATH_POINTS})",
                parsed.count_verbs(),
                parsed.count_points()
            )));
        }
        if !parsed.is_finite() || !parsed.bounds().is_finite() {
            return Err(BindingError::invalid_spec(
                "Path 'svg' produced non-finite geometry",
            ));
        }
        parsed
    } else {
        let Some(arr) = cmds_val.as_array() else {
            return Err(BindingError::invalid_spec(
                "Path requires 'commands' array or 'svg' string",
            ));
        };
        let mut pb = sk::PathBuilder::new();
        for item in arr.iter::<Value<'_>>() {
            let cv = item.map_err(|e| BindingError::Js(e.to_string()))?;
            let Some(cmd) = cv.as_object() else {
                return Err(BindingError::invalid_spec("Path command must be an object"));
            };
            let op: String = cmd.get("op").map_err(|_| {
                BindingError::invalid_spec("Path command requires string 'op'")
            })?;
            match op.as_str() {
                "moveTo" => {
                    pb.move_to((get_req_f32(cmd, "x")?, get_req_f32(cmd, "y")?));
                }
                "lineTo" => {
                    pb.line_to((get_req_f32(cmd, "x")?, get_req_f32(cmd, "y")?));
                }
                "quadTo" => {
                    pb.quad_to(
                        (get_req_f32(cmd, "cx")?, get_req_f32(cmd, "cy")?),
                        (get_req_f32(cmd, "x")?, get_req_f32(cmd, "y")?),
                    );
                }
                "cubicTo" => {
                    pb.cubic_to(
                        (get_req_f32(cmd, "c1x")?, get_req_f32(cmd, "c1y")?),
                        (get_req_f32(cmd, "c2x")?, get_req_f32(cmd, "c2y")?),
                        (get_req_f32(cmd, "x")?, get_req_f32(cmd, "y")?),
                    );
                }
                "close" => {
                    pb.close();
                }
                "addRect" => {
                    let rv: Value<'_> =
                        cmd.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
                    pb.add_rect(parse_rect(&rv, "path.addRect")?, None, None);
                }
                "addCircle" => {
                    pb.add_circle(
                        (get_req_f32(cmd, "cx")?, get_req_f32(cmd, "cy")?),
                        get_req_f32(cmd, "radius")?,
                        None,
                    );
                }
                "addOval" => {
                    let rv: Value<'_> =
                        cmd.get("rect").map_err(|e| BindingError::Js(e.to_string()))?;
                    pb.add_oval(parse_rect(&rv, "path.addOval")?, None, None);
                }
                "addRRect" => {
                    pb.add_rrect(parse_rrect_from_obj(cmd)?, None, None);
                }
                other => {
                    return Err(BindingError::invalid_spec(format!(
                        "unknown Path command '{other}'"
                    )));
                }
            }
        }
        pb.detach()
    };

    let mat_val: Value<'_> = obj
        .get("matrix")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !mat_val.is_undefined() && !mat_val.is_null() {
        let mat = parse_matrix(&mat_val)?;
        path = path.try_make_transform(&mat).ok_or_else(|| {
            BindingError::invalid_spec("Path matrix transform produced non-finite geometry")
        })?;
        if has_svg
            && (path.count_verbs() > MAX_SVG_PATH_VERBS
                || path.count_points() > MAX_SVG_PATH_POINTS)
        {
            return Err(BindingError::invalid_spec(format!(
                "transformed Path 'svg' exceeds limits (verbs: {}/{MAX_SVG_PATH_VERBS}, points: {}/{MAX_SVG_PATH_POINTS})",
                path.count_verbs(),
                path.count_points()
            )));
        }
        if !path.is_finite() || !path.bounds().is_finite() {
            return Err(BindingError::invalid_spec(
                "Path matrix transform produced non-finite geometry",
            ));
        }
    }

    if let Some(ft) = fill_type {
        path = path.with_fill_type(ft);
    }

    Ok(path)
}

pub(crate) fn parse_tile_mode(val: &Value<'_>, default: sk::TileMode) -> Result<sk::TileMode, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    let s = val
        .as_string()
        .ok_or_else(|| BindingError::type_mismatch("TileMode string", format!("{:?}", val.type_of())))?
        .to_string()
        .map_err(|e| BindingError::Js(e.to_string()))?;
    match s.as_str() {
        "clamp" | "Clamp" => Ok(sk::TileMode::Clamp),
        "repeat" | "Repeat" => Ok(sk::TileMode::Repeat),
        "mirror" | "Mirror" => Ok(sk::TileMode::Mirror),
        "decal" | "Decal" => Ok(sk::TileMode::Decal),
        other => Err(BindingError::invalid_spec(format!(
            "unknown TileMode '{other}'"
        ))),
    }
}

pub(crate) fn get_opt_tile_mode(
    obj: &Object<'_>,
    key: &str,
    default: sk::TileMode,
) -> Result<sk::TileMode, BindingError> {
    let val: Value<'_> = obj.get(key).map_err(|e| BindingError::Js(e.to_string()))?;
    parse_tile_mode(&val, default)
}

pub(crate) fn parse_sampling_options(
    val: &Value<'_>,
    default: sk::SamplingOptions,
) -> Result<sk::SamplingOptions, BindingError> {
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    if let Some(s) = val.as_string() {
        let name = s.to_string().map_err(|e| BindingError::Js(e.to_string()))?;
        return match name.as_str() {
            "nearest" | "Nearest" => Ok(sk::SamplingOptions::new(
                sk::FilterMode::Nearest,
                sk::MipmapMode::None,
            )),
            "linear" | "Linear" => Ok(sk::SamplingOptions::new(
                sk::FilterMode::Linear,
                sk::MipmapMode::None,
            )),
            "linearMipmap" => Ok(sk::SamplingOptions::new(
                sk::FilterMode::Linear,
                sk::MipmapMode::Linear,
            )),
            "cubic" | "Cubic" => Ok(sk::SamplingOptions::from(sk::CubicResampler::mitchell())),
            other => Err(BindingError::invalid_spec(format!(
                "unknown SamplingOptions '{other}'"
            ))),
        };
    }
    if let Some(obj) = val.as_object() {
        let filter_s: Option<String> = obj.get("filter").ok();
        let mipmap_s: Option<String> = obj.get("mipmap").ok();
        let filter = match filter_s.as_deref() {
            None | Some("linear") | Some("Linear") => sk::FilterMode::Linear,
            Some("nearest") | Some("Nearest") => sk::FilterMode::Nearest,
            Some(other) => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown FilterMode '{other}'"
                )));
            }
        };
        let mipmap = match mipmap_s.as_deref() {
            None | Some("none") | Some("None") => sk::MipmapMode::None,
            Some("nearest") | Some("Nearest") => sk::MipmapMode::Nearest,
            Some("linear") | Some("Linear") => sk::MipmapMode::Linear,
            Some(other) => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown MipmapMode '{other}'"
                )));
            }
        };
        return Ok(sk::SamplingOptions::new(filter, mipmap));
    }
    Err(BindingError::type_mismatch(
        "SamplingOptions string or object",
        format!("{:?}", val.type_of()),
    ))
}

pub(crate) fn parse_blend_mode(name: &str) -> Result<sk::BlendMode, BindingError> {
    match name {
        "clear" | "Clear" => Ok(sk::BlendMode::Clear),
        "src" | "Src" => Ok(sk::BlendMode::Src),
        "dst" | "Dst" => Ok(sk::BlendMode::Dst),
        "srcOver" | "SrcOver" => Ok(sk::BlendMode::SrcOver),
        "dstOver" | "DstOver" => Ok(sk::BlendMode::DstOver),
        "srcIn" | "SrcIn" => Ok(sk::BlendMode::SrcIn),
        "dstIn" | "DstIn" => Ok(sk::BlendMode::DstIn),
        "srcOut" | "SrcOut" => Ok(sk::BlendMode::SrcOut),
        "dstOut" | "DstOut" => Ok(sk::BlendMode::DstOut),
        "srcATop" | "SrcATop" => Ok(sk::BlendMode::SrcATop),
        "dstATop" | "DstATop" => Ok(sk::BlendMode::DstATop),
        "xor" | "Xor" => Ok(sk::BlendMode::Xor),
        "plus" | "Plus" => Ok(sk::BlendMode::Plus),
        "modulate" | "Modulate" => Ok(sk::BlendMode::Modulate),
        "screen" | "Screen" => Ok(sk::BlendMode::Screen),
        "overlay" | "Overlay" => Ok(sk::BlendMode::Overlay),
        "darken" | "Darken" => Ok(sk::BlendMode::Darken),
        "lighten" | "Lighten" => Ok(sk::BlendMode::Lighten),
        "colorDodge" | "ColorDodge" => Ok(sk::BlendMode::ColorDodge),
        "colorBurn" | "ColorBurn" => Ok(sk::BlendMode::ColorBurn),
        "hardLight" | "HardLight" => Ok(sk::BlendMode::HardLight),
        "softLight" | "SoftLight" => Ok(sk::BlendMode::SoftLight),
        "difference" | "Difference" => Ok(sk::BlendMode::Difference),
        "exclusion" | "Exclusion" => Ok(sk::BlendMode::Exclusion),
        "multiply" | "Multiply" => Ok(sk::BlendMode::Multiply),
        "hue" | "Hue" => Ok(sk::BlendMode::Hue),
        "saturation" | "Saturation" => Ok(sk::BlendMode::Saturation),
        "color" | "Color" => Ok(sk::BlendMode::Color),
        "luminosity" | "Luminosity" => Ok(sk::BlendMode::Luminosity),
        other => Err(BindingError::invalid_spec(format!(
            "unknown BlendMode '{other}'"
        ))),
    }
}

pub(crate) fn parse_static_paint(val: &Value<'_>) -> Result<sk::Paint, BindingError> {
    let Some(obj) = val.as_object() else {
        return Err(BindingError::type_mismatch(
            "StaticPaint object",
            format!("{:?}", val.type_of()),
        ));
    };
    let mut paint = sk::Paint::default();
    paint.set_anti_alias(true);

    let color_val: Value<'_> = obj.get("color").map_err(|e| BindingError::Js(e.to_string()))?;
    if !color_val.is_undefined() && !color_val.is_null() {
        paint.set_color4f(parse_color4f(&color_val)?, None);
    }

    let style_val: Value<'_> = obj.get("style").map_err(|e| BindingError::Js(e.to_string()))?;
    if !style_val.is_undefined() && !style_val.is_null() {
        let s = style_val
            .as_string()
            .ok_or_else(|| BindingError::type_mismatch("PaintStyle string", format!("{:?}", style_val.type_of())))?
            .to_string()
            .map_err(|e| BindingError::Js(e.to_string()))?;
        let ps = match s.as_str() {
            "fill" | "Fill" => sk::PaintStyle::Fill,
            "stroke" | "Stroke" => sk::PaintStyle::Stroke,
            "strokeAndFill" | "StrokeAndFill" => sk::PaintStyle::StrokeAndFill,
            other => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown PaintStyle '{other}'"
                )));
            }
        };
        paint.set_style(ps);
    }

    let sw_val: Value<'_> = obj
        .get("strokeWidth")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !sw_val.is_undefined() && !sw_val.is_null() {
        paint.set_stroke_width(require_f32(&sw_val, "paint.strokeWidth")?);
    }

    let cap_val: Value<'_> = obj
        .get("strokeCap")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if let Some(s) = cap_val.as_string() {
        let txt = s.to_string().map_err(|e| BindingError::Js(e.to_string()))?;
        let cap = match txt.as_str() {
            "butt" | "Butt" => sk::PaintCap::Butt,
            "round" | "Round" => sk::PaintCap::Round,
            "square" | "Square" => sk::PaintCap::Square,
            other => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown PaintCap '{other}'"
                )));
            }
        };
        paint.set_stroke_cap(cap);
    }

    let join_val: Value<'_> = obj
        .get("strokeJoin")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if let Some(s) = join_val.as_string() {
        let txt = s.to_string().map_err(|e| BindingError::Js(e.to_string()))?;
        let join = match txt.as_str() {
            "miter" | "Miter" => sk::PaintJoin::Miter,
            "round" | "Round" => sk::PaintJoin::Round,
            "bevel" | "Bevel" => sk::PaintJoin::Bevel,
            other => {
                return Err(BindingError::invalid_spec(format!(
                    "unknown PaintJoin '{other}'"
                )));
            }
        };
        paint.set_stroke_join(join);
    }

    let miter_val: Value<'_> = obj
        .get("strokeMiter")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !miter_val.is_undefined() && !miter_val.is_null() {
        paint.set_stroke_miter(require_f32(&miter_val, "paint.strokeMiter")?);
    }

    let aa_val: Value<'_> = obj
        .get("antiAlias")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !aa_val.is_undefined() && !aa_val.is_null() {
        let aa = aa_val.as_bool().ok_or_else(|| {
            BindingError::type_mismatch("boolean antiAlias", format!("{:?}", aa_val.type_of()))
        })?;
        paint.set_anti_alias(aa);
    }

    let bm_val: Value<'_> = obj
        .get("blendMode")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !bm_val.is_undefined() && !bm_val.is_null() {
        let s = bm_val
            .as_string()
            .ok_or_else(|| BindingError::type_mismatch("BlendMode string", format!("{:?}", bm_val.type_of())))?
            .to_string()
            .map_err(|e| BindingError::Js(e.to_string()))?;
        paint.set_blend_mode(parse_blend_mode(&s)?);
    }

    let grad_val: Value<'_> = obj
        .get("gradient")
        .map_err(|e| BindingError::Js(e.to_string()))?;
    if !grad_val.is_undefined() && !grad_val.is_null() {
        paint.set_shader(parse_gradient_shader(&grad_val)?);
    }

    Ok(paint)
}
