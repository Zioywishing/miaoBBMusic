//! Portable Apple iOS 26 / macOS Tahoe Liquid Glass optical material plugin for `lim-ui-core`.
//!
//! Strictly adheres to LIM's portable plugin contract (`AGENTS.md` §3):
//! - `#![forbid(unsafe_code)]`, depends ONLY on `lim-ui-core` (zero platform/VM/UI framework deps).
//! - Owns ONLY compiled `skia_safe::RuntimeEffect`s ([`GlassEffects`]) and pure optical math.
//! - NEVER creates, owns, or destroys caller `Slot<T>` handles or `VisualSpec`s; callers pass their
//!   own `Slot<T>` handles into [`GlassEffects::build_backdrop`] / [`GlassEffects::build_shadow`]
//!   and receive native [`Reactive<sk::ImageFilter>`] / [`Reactive<sk::Paint>`] values.
//! - Structurally locks `u_dpr` and `u_tier_id` as baked static uniforms at filter construction
//!   time so Skia `sampleRadius` bounds (`24.0 * dpr`, `22.0 * dpr`, `0.0` / `6.0 * dpr`) can never
//!   diverge from shader taps at runtime.

#![forbid(unsafe_code)]

mod sksl;

use std::fmt;

use lim_ui_core::skia_safe as sk;
use lim_ui_core::{Dependency, Reactive, ResolveCtx, ResolveError, Slot};

/// Exact finite-support padding in logical dp required for the elevation shadow shader:
/// ambient offset (`5.5` dp) + ambient support radius (`16.5` dp) = `22.0` dp < `24.0` dp
/// (guaranteed exact `0.000` alpha at the node border with zero clipping).
pub const GLASS_SHADOW_PAD: f32 = 24.0;

/// Explicit error returned by `lim-liquid-glass`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlassError {
    /// Skia failed to compile one of the embedded SkSL shaders or blenders.
    SkslCompile {
        /// Logical stage name (`glass_raw`, `glass_blur`, `glass_finish`, `glass_shadow`, `add_blender`).
        stage: &'static str,
        /// Compiler diagnostic returned by Skia.
        message: String,
    },
    /// Invalid caller-provided optical specification or enum value.
    InvalidSpec(String),
}

impl fmt::Display for GlassError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SkslCompile { stage, message } => {
                write!(f, "lim-liquid-glass SkSL compile failed ({stage}): {message}")
            }
            Self::InvalidSpec(msg) => write!(f, "lim-liquid-glass invalid spec: {msg}"),
        }
    }
}

impl std::error::Error for GlassError {}

/// Liquid Glass material preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlassMaterial {
    /// Crystal-clear high-refraction lens with minimal frost scatter.
    Clear,
    /// Apple Regular frosted crystal glass with balanced optical scatter.
    Regular,
}

impl GlassMaterial {
    /// Parses a wire string (`"clear"` or `"regular"`).
    pub fn parse(s: &str) -> Result<Self, GlassError> {
        match s {
            "clear" => Ok(Self::Clear),
            "regular" => Ok(Self::Regular),
            other => Err(GlassError::InvalidSpec(format!(
                "unknown glass material '{other}'; expected 'clear' or 'regular'"
            ))),
        }
    }

    /// Canonical wire string matching TS/Luau enums.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Regular => "regular",
        }
    }

    /// Returns the calibrated optical parameters for this material preset.
    #[inline]
    pub const fn params(self) -> GlassMaterialParams {
        match self {
            Self::Clear => GlassMaterialParams {
                bevel_w: 22.0,
                thickness: 25.0,
                dispersion_px: 3.2,
                scatter_edge: 0.05,
                scatter_center: 0.10,
                blur_sigma: 1.3,
                vibrancy: 1.26,
                extra_veil: 0.0,
            },
            Self::Regular => GlassMaterialParams {
                bevel_w: 20.0,
                thickness: 22.0,
                dispersion_px: 2.1,
                scatter_edge: 0.28,
                scatter_center: 0.58,
                blur_sigma: 5.8,
                vibrancy: 1.28,
                extra_veil: 0.0,
            },
        }
    }
}

/// Calibrated physical parameters for a [`GlassMaterial`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassMaterialParams {
    /// Curved optical bezel width in logical dp.
    pub bevel_w: f32,
    /// Virtual optical glass thickness in logical dp for Snell ray projection (`IOR = 1.50`).
    pub thickness: f32,
    /// Maximum curved-rim Cauchy RGB dispersion in logical dp (`0.0` in flat reading interior).
    pub dispersion_px: f32,
    /// Optical scatter weight at the crisp curved outer rim (`x = 0`).
    pub scatter_edge: f32,
    /// Optical scatter weight across the central plateau (`x >= bevel_w`).
    pub scatter_center: f32,
    /// Gaussian optical frost sigma in logical dp.
    pub blur_sigma: f32,
    /// Vibrancy chroma saturation multiplier (`1.0` = neutral, `> 1.0` = luminous crystal).
    pub vibrancy: f32,
    /// Default extra adaptive legibility veil (`0.0` for pure glass).
    pub extra_veil: f32,
}

/// Optical quality tier controlling blur downscale, chromatic dispersion, and finish neighborhood taps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlassTier {
    /// Full-resolution blur (`1.0×`), full 5-band Cauchy dispersion, 5-tap finish luminance cross.
    Ultra,
    /// Half-resolution blur (`0.5×`), 70% 5-band Cauchy dispersion, 5-tap finish luminance cross.
    Balanced,
    /// Half-resolution blur (`0.5×`), zero Cauchy dispersion, 1-tap finish (`sampleRadius = 0.0`).
    Feather,
}

impl GlassTier {
    /// Parses a wire string (`"ultra"`, `"balanced"`, or `"feather"`).
    pub fn parse(s: &str) -> Result<Self, GlassError> {
        match s {
            "ultra" => Ok(Self::Ultra),
            "balanced" => Ok(Self::Balanced),
            "feather" => Ok(Self::Feather),
            other => Err(GlassError::InvalidSpec(format!(
                "unknown glass tier '{other}'; expected 'ultra', 'balanced', or 'feather'"
            ))),
        }
    }

    /// Canonical wire string matching TS/Luau enums.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ultra => "ultra",
            Self::Balanced => "balanced",
            Self::Feather => "feather",
        }
    }

    /// Baked static `u_tier_id` uniform value consumed by `LIQUID_GLASS_FINISH_SKSL`.
    #[inline]
    pub const fn tier_id(self) -> f32 {
        match self {
            Self::Ultra => 0.0,
            Self::Balanced => 1.0,
            Self::Feather => 2.0,
        }
    }

    /// Blur pre-pass downscale factor (`1.0` for `Ultra`, `0.5` for `Balanced`/`Feather`).
    #[inline]
    pub const fn blur_downscale(self) -> f32 {
        match self {
            Self::Ultra => 1.0,
            Self::Balanced | Self::Feather => 0.5,
        }
    }
}

/// Clamps device pixel ratio identically across the `MatrixTransform(s)` DAG and SkSL shaders.
#[inline]
pub fn clamp_glass_dpr(dpr: f32) -> f32 {
    if !dpr.is_finite() {
        return 1.0;
    }
    dpr.clamp(1.0, 4.0)
}

/// Computes the calibrated `(u_optics_a, u_optics_b)` uniform vectors for a glass surface.
pub fn glass_optics_vectors(
    material: GlassMaterial,
    corner_radius: f32,
    tier: GlassTier,
    extra_veil_override: Option<f32>,
) -> ([f32; 4], [f32; 4]) {
    let m = material.params();
    let disp = match tier {
        GlassTier::Ultra => m.dispersion_px,
        GlassTier::Balanced => m.dispersion_px * 0.70,
        GlassTier::Feather => 0.0,
    };
    let optics_a = [m.bevel_w, m.thickness, disp, corner_radius];
    let optics_b = [
        m.scatter_edge,
        m.scatter_center,
        m.vibrancy,
        extra_veil_override.unwrap_or(m.extra_veil),
    ];
    (optics_a, optics_b)
}

/// Structural specification for building a Liquid Glass backdrop `Reactive<sk::ImageFilter>`.
///
/// Any change to these structural parameters requires rebuilding the filter DAG so that
/// `MatrixTransform(s)`, blur sigma/downscale, crop envelope, baked `u_dpr`, baked `u_tier_id`,
/// and exact conservative `sampleRadius` values remain mathematically synchronized.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassBackdropSpec {
    /// Optical quality tier (`Ultra`, `Balanced`, `Feather`).
    pub tier: GlassTier,
    /// Material preset (`Clear`, `Regular`).
    pub material: GlassMaterial,
    /// Logical local envelope rectangle used to crop the combined branch output (`[-4, -4, w+4, h+4]`).
    pub envelope: sk::Rect,
    /// Optional Gaussian frost blur sigma override in logical dp (defaults to material preset).
    pub sigma_override: Option<f32>,
    /// Device pixel ratio (clamped to `[1.0, 4.0]`).
    pub dpr: f32,
}

impl GlassBackdropSpec {
    /// Validates structural bounds and optional overrides.
    pub fn validate(&self) -> Result<(), GlassError> {
        let e = self.envelope;
        if !e.left.is_finite()
            || !e.top.is_finite()
            || !e.right.is_finite()
            || !e.bottom.is_finite()
            || e.right < e.left
            || e.bottom < e.top
        {
            return Err(GlassError::InvalidSpec(format!(
                "envelope must be finite and non-inverted, got ({}, {}, {}, {})",
                e.left, e.top, e.right, e.bottom
            )));
        }
        if let Some(sigma) = self.sigma_override
            && (!sigma.is_finite() || sigma < 0.0)
        {
            return Err(GlassError::InvalidSpec(format!(
                "sigma_override must be finite and >= 0, got {sigma}"
            )));
        }
        Ok(())
    }

    /// Exact conservative `sampleRadius` in physical pixels for the refraction (`raw`) stage.
    #[inline]
    pub fn raw_sample_radius(&self) -> f32 {
        24.0 * clamp_glass_dpr(self.dpr)
    }

    /// Exact conservative `sampleRadius` in physical pixels for the frosted (`blur`) stage.
    #[inline]
    pub fn blur_sample_radius(&self) -> f32 {
        22.0 * clamp_glass_dpr(self.dpr)
    }

    /// Exact conservative `sampleRadius` in physical pixels for the post-stage (`finish`) shader.
    /// Returns `0.0` in [`GlassTier::Feather`] (strictly 1-tap) and `6.0 * dpr` in `Ultra`/`Balanced`.
    #[inline]
    pub fn finish_sample_radius(&self) -> f32 {
        match self.tier {
            GlassTier::Feather => 0.0,
            GlassTier::Ultra | GlassTier::Balanced => 6.0 * clamp_glass_dpr(self.dpr),
        }
    }
}

/// Caller-owned `lim-ui-core` uniform slots consumed by [`GlassEffects::build_backdrop`].
///
/// `lim-liquid-glass` NEVER creates or destroys these slots; ownership stays strictly with the caller.
#[derive(Debug, Clone, Copy)]
pub struct GlassBackdropSlots {
    /// `(node_origin_x, node_origin_y, unused, theme_polarity: 0=dark 1=light)`.
    pub viewport_meta: Slot<[f32; 4]>,
    /// `(cx, cy, half_w, half_h)` in logical dp.
    pub track_geom: Slot<[f32; 4]>,
    /// Active droplet `(lens_cx, lens_cy, lens_half_w, lens_half_h)` in logical dp.
    pub lens_geom: Slot<[f32; 4]>,
    /// `(base_lift: 0..1, press_glow: 0..1, morph_k_dp, reserved)`.
    pub lens_state: Slot<[f32; 4]>,
    /// 120Hz active droplet lift (`0..1`).
    pub lens_lift: Slot<f32>,
    /// Satellite orb `(orb_cx, orb_cy, orb_radius, material_id: 0=regular 1=clear)`.
    pub orb_geom: Slot<[f32; 4]>,
    /// `(bevel_w, thickness, dispersion_px, corner_r)`.
    pub optics_a: Slot<[f32; 4]>,
    /// `(scatter_edge, scatter_center, vibrancy, extra_veil)`.
    pub optics_b: Slot<[f32; 4]>,
    /// `(vp_ptr_x, vp_ptr_y, ptr_gain, unused)`.
    pub pointer_light: Slot<[f32; 4]>,
    /// `(r, g, b, specular_gain)`.
    pub rim_color: Slot<[f32; 4]>,
}

/// Caller-owned `lim-ui-core` uniform slots consumed by [`GlassEffects::build_shadow`].
///
/// `lim-liquid-glass` NEVER creates or destroys these slots; ownership stays strictly with the caller.
#[derive(Debug, Clone, Copy)]
pub struct GlassShadowSlots {
    /// `(cx, cy, half_w, half_h)` in shadow node local coordinates (offset by [`GLASS_SHADOW_PAD`]).
    pub track_geom: Slot<[f32; 4]>,
    /// `(orb_cx, orb_cy, orb_radius, 0)` in shadow node local coordinates.
    pub orb_geom: Slot<[f32; 4]>,
    /// `(corner_r, theme_polarity: 0=dark 1=light, elevation_gain, 0)`.
    pub meta: Slot<[f32; 4]>,
}

/// Compiled SkSL RuntimeEffect bundle for Liquid Glass (compile once per application/engine).
#[derive(Clone)]
pub struct GlassEffects {
    glass_raw: sk::RuntimeEffect,
    glass_blur: sk::RuntimeEffect,
    glass_finish: sk::RuntimeEffect,
    glass_shadow: sk::RuntimeEffect,
    add_blender: sk::Blender,
}

impl GlassEffects {
    /// Compiles all 5 embedded Liquid Glass SkSL effects once.
    pub fn compile() -> Result<Self, GlassError> {
        let glass_raw = sk::RuntimeEffect::make_for_shader(sksl::build_raw_sksl(), None).map_err(
            |message| GlassError::SkslCompile {
                stage: "glass_raw",
                message,
            },
        )?;
        let glass_blur = sk::RuntimeEffect::make_for_shader(sksl::build_blur_sksl(), None)
            .map_err(|message| GlassError::SkslCompile {
                stage: "glass_blur",
                message,
            })?;
        let glass_finish = sk::RuntimeEffect::make_for_shader(sksl::build_finish_sksl(), None)
            .map_err(|message| GlassError::SkslCompile {
                stage: "glass_finish",
                message,
            })?;
        let glass_shadow = sk::RuntimeEffect::make_for_shader(sksl::GLASS_SHADOW_SKSL, None)
            .map_err(|message| GlassError::SkslCompile {
                stage: "glass_shadow",
                message,
            })?;
        let add_blender_effect =
            sk::RuntimeEffect::make_for_blender(sksl::ADD_GLASS_BLENDER_SKSL, None).map_err(
                |message| GlassError::SkslCompile {
                    stage: "add_blender",
                    message,
                },
            )?;
        let add_blender = add_blender_effect
            .make_blender(sk::Data::new_empty(), None)
            .ok_or_else(|| GlassError::SkslCompile {
                stage: "add_blender",
                message: "failed to instantiate zero-uniform RuntimeBlender".into(),
            })?;

        Ok(Self {
            glass_raw,
            glass_blur,
            glass_finish,
            glass_shadow,
            add_blender,
        })
    }

    /// Builds a pure-Rust `Reactive<skia_safe::ImageFilter>` implementing the 2-branch + finish
    /// Retina Liquid Glass backdrop pipeline bound strictly to `slots`.
    ///
    /// Zero VM/script re-entry at resolve time; all uniform updates happen at 120Hz via `Slot<T>`.
    pub fn build_backdrop(
        &self,
        spec: &GlassBackdropSpec,
        slots: &GlassBackdropSlots,
    ) -> Result<Reactive<sk::ImageFilter>, GlassError> {
        self.backdrop_in_space(spec, slots, false)
    }

    /// Use when the canvas at saveLayer already maps one local unit to one device pixel.
    /// Geometry uniforms and the envelope are still in dp. The caller scales the clip
    /// into pixels and supplies an inverse-DPR node transform. This avoids a logical
    /// resolution intermediate when a GPU runtime image filter only accepts translation.
    pub fn build_device_backdrop(
        &self,
        spec: &GlassBackdropSpec,
        slots: &GlassBackdropSlots,
    ) -> Result<Reactive<sk::ImageFilter>, GlassError> {
        self.backdrop_in_space(spec, slots, true)
    }

    fn backdrop_in_space(
        &self,
        spec: &GlassBackdropSpec,
        slots: &GlassBackdropSlots,
        device_pixels: bool,
    ) -> Result<Reactive<sk::ImageFilter>, GlassError> {
        spec.validate()?;

        let mut deps = Vec::with_capacity(10);
        push_dep_unique(&mut deps, Dependency::Slot(slots.viewport_meta.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.track_geom.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.lens_geom.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.lens_state.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.lens_lift.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.orb_geom.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.optics_a.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.optics_b.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.pointer_light.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.rim_color.erase()));

        let effects = self.clone();
        let spec = *spec;
        let slots = *slots;

        Ok(Reactive::dynamic(deps, move |ctx| {
            evaluate_backdrop(&effects, &spec, &slots, device_pixels, ctx)
        }))
    }

    /// Builds a pure-Rust `Reactive<skia_safe::Paint>` rendering the C2 finite-support elevation
    /// shadow bound strictly to `slots`.
    pub fn build_shadow(
        &self,
        slots: &GlassShadowSlots,
    ) -> Result<Reactive<sk::Paint>, GlassError> {
        let mut deps = Vec::with_capacity(3);
        push_dep_unique(&mut deps, Dependency::Slot(slots.track_geom.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.orb_geom.erase()));
        push_dep_unique(&mut deps, Dependency::Slot(slots.meta.erase()));

        let shadow_effect = self.glass_shadow.clone();
        let slots = *slots;

        Ok(Reactive::dynamic(deps, move |ctx| {
            let track_geom = *ctx.read(slots.track_geom)?;
            let orb_geom = *ctx.read(slots.orb_geom)?;
            let meta = *ctx.read(slots.meta)?;

            let mut builder = sk::runtime_effect::RuntimeShaderBuilder::new(shadow_effect.clone());
            set_uniform(&mut builder, "u_track_geom", &track_geom)?;
            set_uniform(&mut builder, "u_orb_geom", &orb_geom)?;
            set_uniform(&mut builder, "u_meta", &meta)?;

            let shader = builder
                .make_shader(&sk::Matrix::new_identity())
                .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassShadowShader"))?;
            let mut paint = sk::Paint::default();
            paint.set_anti_alias(true);
            paint.set_shader(shader);
            Ok(paint)
        }))
    }
}

fn push_dep_unique(deps: &mut Vec<Dependency>, dep: Dependency) {
    if !deps.contains(&dep) {
        deps.push(dep);
    }
}

#[inline]
fn set_uniform(
    builder: &mut sk::runtime_effect::RuntimeShaderBuilder,
    name: &str,
    values: &[f32],
) -> Result<(), ResolveError> {
    builder
        .set_uniform_float(name, values)
        .map_err(|e| ResolveError::message(format!("lim-liquid-glass uniform '{name}': {e:?}")))
}

struct SharedUniformValues {
    dpr: f32,
    viewport_meta: [f32; 4],
    track_geom: [f32; 4],
    lens_geom: [f32; 4],
    lens_state: [f32; 4],
    lens_lift: f32,
    orb_geom: [f32; 4],
    optics_a: [f32; 4],
    optics_b: [f32; 4],
    pointer_light: [f32; 4],
}

fn apply_shared_uniforms(
    builder: &mut sk::runtime_effect::RuntimeShaderBuilder,
    v: &SharedUniformValues,
) -> Result<(), ResolveError> {
    set_uniform(builder, "u_dpr", &[v.dpr])?;
    set_uniform(builder, "u_viewport_meta", &v.viewport_meta)?;
    set_uniform(builder, "u_track_geom", &v.track_geom)?;
    set_uniform(builder, "u_lens_geom", &v.lens_geom)?;
    set_uniform(builder, "u_lens_state", &v.lens_state)?;
    set_uniform(builder, "u_lens_lift", &[v.lens_lift])?;
    set_uniform(builder, "u_orb_geom", &v.orb_geom)?;
    set_uniform(builder, "u_optics_a", &v.optics_a)?;
    set_uniform(builder, "u_optics_b", &v.optics_b)?;
    set_uniform(builder, "u_pointer_light", &v.pointer_light)?;
    Ok(())
}

fn evaluate_backdrop(
    effects: &GlassEffects,
    spec: &GlassBackdropSpec,
    slots: &GlassBackdropSlots,
    device_pixels: bool,
    ctx: &ResolveCtx<'_>,
) -> Result<sk::ImageFilter, ResolveError> {
    let s = clamp_glass_dpr(spec.dpr);
    // DPR still controls optical distances and sampling radii in both spaces.
    let input_scale = if device_pixels { 1.0 } else { s };
    let use_scale = input_scale > 1.001;
    let base_sigma = spec.sigma_override.unwrap_or(spec.material.params().blur_sigma);
    let downscale = spec.tier.blur_downscale();
    let effective_sigma = base_sigma * downscale * if device_pixels { s } else { 1.0 };
    let linear = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None);

    let shared = SharedUniformValues {
        dpr: s,
        viewport_meta: *ctx.read(slots.viewport_meta)?,
        track_geom: *ctx.read(slots.track_geom)?,
        lens_geom: *ctx.read(slots.lens_geom)?,
        lens_state: *ctx.read(slots.lens_state)?,
        lens_lift: *ctx.read(slots.lens_lift)?,
        orb_geom: *ctx.read(slots.orb_geom)?,
        optics_a: *ctx.read(slots.optics_a)?,
        optics_b: *ctx.read(slots.optics_b)?,
        pointer_light: *ctx.read(slots.pointer_light)?,
    };
    let rim_color = *ctx.read(slots.rim_color)?;

    let raw_input = if use_scale {
        let mat = sk::Matrix::scale((input_scale, input_scale));
        Some(
            sk::image_filters::matrix_transform(&mat, linear, None)
                .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassRawScale"))?,
        )
    } else {
        None
    };

    let blur_input = if downscale < 1.0 {
        let pre_mat = sk::Matrix::scale((downscale, downscale));
        let pre = sk::image_filters::matrix_transform(&pre_mat, linear, None)
            .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlurPreScale"))?;
        let blurred = sk::image_filters::blur(
            (effective_sigma, effective_sigma),
            sk::TileMode::Clamp,
            Some(pre),
            sk::image_filters::CropRect::NO_CROP_RECT,
        )
        .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlur"))?;
        let post_s = input_scale / downscale;
        let post_mat = sk::Matrix::scale((post_s, post_s));
        sk::image_filters::matrix_transform(&post_mat, linear, Some(blurred))
            .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlurPostScale"))?
    } else if use_scale {
        let blurred = sk::image_filters::blur(
            (effective_sigma, effective_sigma),
            sk::TileMode::Clamp,
            None,
            sk::image_filters::CropRect::NO_CROP_RECT,
        )
        .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlur"))?;
        let post_mat = sk::Matrix::scale((input_scale, input_scale));
        sk::image_filters::matrix_transform(&post_mat, linear, Some(blurred))
            .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlurPostScale"))?
    } else {
        sk::image_filters::blur(
            (effective_sigma, effective_sigma),
            sk::TileMode::Clamp,
            None,
            sk::image_filters::CropRect::NO_CROP_RECT,
        )
        .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlur"))?
    };

    let mut raw_builder = sk::runtime_effect::RuntimeShaderBuilder::new(effects.glass_raw.clone());
    apply_shared_uniforms(&mut raw_builder, &shared)?;
    let raw_node = sk::image_filters::runtime_shader_with_options(
        &raw_builder,
        spec.raw_sample_radius(),
        "u_raw",
        raw_input,
        false,
    )
    .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassRawFilter"))?;

    let mut blur_builder = sk::runtime_effect::RuntimeShaderBuilder::new(effects.glass_blur.clone());
    apply_shared_uniforms(&mut blur_builder, &shared)?;
    let blur_node = sk::image_filters::runtime_shader_with_options(
        &blur_builder,
        spec.blur_sample_radius(),
        "u_blur",
        Some(blur_input),
        false,
    )
    .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassBlurFilter"))?;

    let env = spec.envelope;
    let combined_crop = sk::Rect::new(
        (env.left - 2.0) * s,
        (env.top - 2.0) * s,
        (env.right + 2.0) * s,
        (env.bottom + 2.0) * s,
    );
    let combined_node = sk::image_filters::blend(
        effects.add_blender.clone(),
        Some(raw_node),
        Some(blur_node),
        sk::image_filters::CropRect::from(combined_crop),
    )
    .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassAddBlend"))?;

    let mut finish_builder =
        sk::runtime_effect::RuntimeShaderBuilder::new(effects.glass_finish.clone());
    apply_shared_uniforms(&mut finish_builder, &shared)?;
    set_uniform(&mut finish_builder, "u_tier_id", &[spec.tier.tier_id()])?;
    set_uniform(&mut finish_builder, "u_rim_color", &rim_color)?;
    let finish_node = sk::image_filters::runtime_shader_with_options(
        &finish_builder,
        spec.finish_sample_radius(),
        "u_combined",
        Some(combined_node),
        false,
    )
    .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassFinishFilter"))?;

    if use_scale {
        let inv_mat = sk::Matrix::scale((1.0 / input_scale, 1.0 / input_scale));
        sk::image_filters::matrix_transform(&inv_mat, linear, Some(finish_node))
            .ok_or(ResolveError::InvalidSkiaObject("LiquidGlassDownscale"))
    } else {
        Ok(finish_node)
    }
}

#[cfg(test)]
mod tests {
    use lim_ui_core::{
        Background, BoundsPolicy, DrawOp, NodeShape, RepaintRegion, ReplayRequest, UiEngine,
        ViewportId, VisualSpec, taffy,
    };

    use super::*;

    fn make_backdrop_slots(engine: &mut UiEngine, w: f32, h: f32, r: f32) -> GlassBackdropSlots {
        let (optics_a, optics_b) =
            glass_optics_vectors(GlassMaterial::Regular, r, GlassTier::Ultra, None);
        GlassBackdropSlots {
            viewport_meta: engine.create_slot([20.0, 20.0, 0.0, 0.0]),
            track_geom: engine.create_slot([w * 0.5, h * 0.5, w * 0.5 - 1.0, h * 0.5 - 1.0]),
            lens_geom: engine.create_slot([0.0; 4]),
            lens_state: engine.create_slot([0.0, 0.0, 6.0, 0.0]),
            lens_lift: engine.create_slot(0.0),
            orb_geom: engine.create_slot([0.0; 4]),
            optics_a: engine.create_slot(optics_a),
            optics_b: engine.create_slot(optics_b),
            pointer_light: engine.create_slot([0.0; 4]),
            rim_color: engine.create_slot([1.0, 0.992, 0.976, 1.0]),
        }
    }

    #[test]
    fn device_backdrop_preserves_single_pixel_stripes_at_fractional_and_integer_dpr() {
        let effects = GlassEffects::compile().unwrap();
        for dpr in [1.0, 2.25, 3.0] {
            // The host has already cancelled the viewport scale for this layer.
            // Clip and canvas are in pixels. Optical geometry remains in dp.
            let (w, h) = (160.0, 80.0);
            let (pw, ph) = ((w * dpr) as i32, (h * dpr) as i32);
            let mut engine = UiEngine::new();
            let vp = ViewportId(1);
            let root = engine
                .create_viewport(
                    vp,
                    sk::Size::new(pw as f32, ph as f32),
                    1.0,
                    taffy::Style::default(),
                )
                .unwrap();
            let spec = GlassBackdropSpec {
                tier: GlassTier::Ultra,
                material: GlassMaterial::Clear,
                envelope: sk::Rect::from_wh(w, h),
                sigma_override: None,
                dpr,
            };
            let slots = make_backdrop_slots(&mut engine, w, h, 36.0);
            let (a, b) = glass_optics_vectors(spec.material, 36.0, spec.tier, None);
            engine.set_slot(slots.optics_a, a).unwrap();
            engine.set_slot(slots.optics_b, b).unwrap();
            let filter = effects.build_device_backdrop(&spec, &slots).unwrap();
            let glass = engine
                .create_node(
                    vp,
                    taffy::Style {
                        size: taffy::Size {
                            width: taffy::Dimension::length(pw as f32),
                            height: taffy::Dimension::length(ph as f32),
                        },
                        ..Default::default()
                    },
                    VisualSpec {
                        underlay: vec![DrawOp::Backdrop {
                            filter,
                            tile_mode: sk::TileMode::Clamp,
                            bounds: BoundsPolicy::Envelope(sk::Rect::from_wh(pw as f32, ph as f32)),
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();

            engine.append_child(root, glass).unwrap();
            let mut surface = sk::surfaces::raster_n32_premul((pw, ph)).unwrap();
            let canvas = surface.canvas();
            canvas.clear(sk::Color::BLACK);
            let white = sk::Paint::new(sk::Color4f::new(1., 1., 1., 1.), None);
            for x in (0..pw).step_by(2) {
                canvas.draw_rect(sk::Rect::from_xywh(x as f32, 0., 1., ph as f32), &white);
            }
            let frame = engine.prepare_frame(vp).unwrap();
            frame
                .replay_frame(
                    canvas,
                    ReplayRequest {
                        repaint: RepaintRegion::Full,
                        background: Background::Restored,
                    },
                )
                .unwrap();
            frame.commit_frame();
            let info = sk::ImageInfo::new(
                (32, 1),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Premul,
                None,
            );
            let mut row = [0_u8; 128];
            assert!(surface.read_pixels(&info, &mut row, 128, (pw / 2 - 16, ph / 2)));
            // A missing filter would preserve the original contrast of 255.
            for pair in row.chunks_exact(8) {
                let contrast = i32::from(pair[0]) - i32::from(pair[4]);
                assert!(
                    contrast > 120 && contrast < 255,
                    "dpr={dpr}, contrast={contrast}"
                );
            }
        }
    }

    #[test]
    fn effects_compile_and_lock_sample_radius_invariants_across_tiers_and_dpr() {
        let effects = GlassEffects::compile().expect("all 5 Liquid Glass SkSL shaders must compile");
        let mut engine = UiEngine::new();
        let vp = ViewportId(1);
        let root = engine
            .create_viewport(
                vp,
                sk::Size::new(240.0, 140.0),
                2.0,
                taffy::Style::default(),
            )
            .expect("viewport");

        // Paint high-contrast red/blue halves behind the glass so refraction produces non-uniform pixels.
        let bg = engine
            .create_node(
                vp,
                taffy::Style {
                    position: taffy::Position::Absolute,
                    size: taffy::Size {
                        width: taffy::Dimension::length(240.0),
                        height: taffy::Dimension::length(140.0),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    content: vec![
                        DrawOp::Shape {
                            geometry: Some(Reactive::Static(NodeShape::Rect(
                                sk::Rect::from_xywh(0.0, 0.0, 120.0, 140.0),
                            ))),
                            paint: Reactive::Static(sk::Paint::new(
                                sk::Color4f::new(0.85, 0.20, 0.15, 1.0),
                                None,
                            )),
                            bounds: BoundsPolicy::Auto,
                        },
                        DrawOp::Shape {
                            geometry: Some(Reactive::Static(NodeShape::Rect(
                                sk::Rect::from_xywh(120.0, 0.0, 120.0, 140.0),
                            ))),
                            paint: Reactive::Static(sk::Paint::new(
                                sk::Color4f::new(0.10, 0.35, 0.90, 1.0),
                                None,
                            )),
                            bounds: BoundsPolicy::Auto,
                        },
                    ],
                    ..Default::default()
                },
            )
            .expect("bg");
        engine.append_child(root, bg).expect("append bg");

        let slots = make_backdrop_slots(&mut engine, 160.0, 64.0, 32.0);
        let glass_node = engine
            .create_node(
                vp,
                taffy::Style {
                    position: taffy::Position::Absolute,
                    inset: taffy::Rect {
                        left: taffy::LengthPercentageAuto::length(40.0),
                        top: taffy::LengthPercentageAuto::length(38.0),
                        right: taffy::LengthPercentageAuto::auto(),
                        bottom: taffy::LengthPercentageAuto::auto(),
                    },
                    size: taffy::Size {
                        width: taffy::Dimension::length(160.0),
                        height: taffy::Dimension::length(64.0),
                    },
                    ..Default::default()
                },
                VisualSpec::default(),
            )
            .expect("glass node");
        engine.append_child(root, glass_node).expect("append glass");

        for (tier, dpr) in [
            (GlassTier::Ultra, 2.0),
            (GlassTier::Balanced, 2.0),
            (GlassTier::Feather, 2.0),
            (GlassTier::Ultra, 1.0),
        ] {
            let spec = GlassBackdropSpec {
                tier,
                material: GlassMaterial::Regular,
                envelope: sk::Rect::new(-4.0, -4.0, 164.0, 68.0),
                sigma_override: None,
                dpr,
            };
            assert_eq!(spec.raw_sample_radius(), 24.0 * clamp_glass_dpr(dpr));
            assert_eq!(spec.blur_sample_radius(), 22.0 * clamp_glass_dpr(dpr));
            assert_eq!(
                spec.finish_sample_radius(),
                if tier == GlassTier::Feather {
                    0.0
                } else {
                    6.0 * clamp_glass_dpr(dpr)
                }
            );

            let filter = effects.build_backdrop(&spec, &slots).expect("build backdrop");
            engine
                .set_visual(
                    glass_node,
                    VisualSpec {
                        shape: Reactive::Static(NodeShape::RRect(sk::RRect::new_rect_xy(
                            sk::Rect::from_wh(160.0, 64.0),
                            32.0,
                            32.0,
                        ))),
                        underlay: vec![DrawOp::Backdrop {
                            filter,
                            tile_mode: sk::TileMode::Clamp,
                            bounds: BoundsPolicy::Envelope(spec.envelope),
                        }],
                        ..Default::default()
                    },
                )
                .expect("set glass visual");

            let mut surface = sk::surfaces::raster_n32_premul((480, 280)).expect("surface");
            let mk_req = || ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
            };
            let frame = engine.prepare_frame(vp).expect("prepare");
            frame.replay_frame(surface.canvas(), mk_req()).expect("replay");
            frame.commit_frame();

            // Slot updates at 120Hz MUST NOT recompile the render plan!
            let compiles_before = engine.viewport_stats(vp).unwrap().total_plan_compiles;
            engine.set_slot(slots.lens_lift, 0.75).expect("set lift");
            engine
                .set_slot(slots.pointer_light, [100.0, 70.0, 1.0, 0.0])
                .expect("set pointer");
            let frame2 = engine.prepare_frame(vp).expect("prepare 2");
            frame2
                .replay_frame(surface.canvas(), mk_req())
                .expect("replay 2");
            frame2.commit_frame();
            let compiles_after = engine.viewport_stats(vp).unwrap().total_plan_compiles;
            assert_eq!(
                compiles_before, compiles_after,
                "slot updates must remain zero-recompile"
            );
        }
    }

    #[test]
    fn elevation_shadow_reaches_exact_zero_alpha_at_glass_shadow_pad_boundary() {
        let effects = GlassEffects::compile().expect("compile");
        let mut engine = UiEngine::new();
        let vp = ViewportId(1);
        let w = 120.0f32;
        let h = 48.0f32;
        let pad = GLASS_SHADOW_PAD;
        let sw = w + pad * 2.0;
        let sh = h + pad * 2.0;
        let root = engine
            .create_viewport(vp, sk::Size::new(sw, sh), 1.0, taffy::Style::default())
            .expect("viewport");

        let slots = GlassShadowSlots {
            track_geom: engine.create_slot([
                w * 0.5 + pad,
                h * 0.5 + pad,
                w * 0.5 - 1.0,
                h * 0.5 - 1.0,
            ]),
            orb_geom: engine.create_slot([0.0; 4]),
            meta: engine.create_slot([23.0, 0.0, 1.0, 0.0]),
        };
        let shadow_paint = effects.build_shadow(&slots).expect("shadow paint");
        let shadow_node = engine
            .create_node(
                vp,
                taffy::Style {
                    size: taffy::Size {
                        width: taffy::Dimension::length(sw),
                        height: taffy::Dimension::length(sh),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    content: vec![DrawOp::Shape {
                        geometry: None,
                        paint: shadow_paint,
                        bounds: BoundsPolicy::Envelope(sk::Rect::from_wh(sw, sh)),
                    }],
                    ..Default::default()
                },
            )
            .expect("shadow node");
        engine.append_child(root, shadow_node).expect("append");

        let mut surface =
            sk::surfaces::raster_n32_premul((sw as i32, sh as i32)).expect("surface");
        let frame = engine.prepare_frame(vp).expect("prepare");
        frame
            .replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .expect("replay");
        frame.commit_frame();

        let info = sk::ImageInfo::new(
            (sw as i32, sh as i32),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let mut pixels = vec![0u8; (sw as usize) * (sh as usize) * 4];
        assert!(surface.read_pixels(&info, &mut pixels, (sw as usize) * 4, (0, 0)));

        let alpha_at = |x: usize, y: usize| -> u8 { pixels[(y * (sw as usize) + x) * 4 + 3] };

        // Exact 0 alpha along ALL four outer edges -> ZERO clipping cutoff at GLASS_SHADOW_PAD!
        for x in 0..(sw as usize) {
            assert_eq!(alpha_at(x, 0), 0, "top border x={x} must be 0");
            assert_eq!(alpha_at(x, (sh as usize) - 1), 0, "bottom border x={x} must be 0");
        }
        for y in 0..(sh as usize) {
            assert_eq!(alpha_at(0, y), 0, "left border y={y} must be 0");
            assert_eq!(alpha_at((sw as usize) - 1, y), 0, "right border y={y} must be 0");
        }
        // Center of capsule silhouette is strictly masked out (alpha == 0).
        assert_eq!(alpha_at((sw * 0.5) as usize, (sh * 0.5) as usize), 0);
        // Directly below bottom edge of glass capsule has real visible elevation shadow (alpha > 0).
        assert!(
            alpha_at((sw * 0.5) as usize, (h + pad + 4.0) as usize) > 0,
            "expected visible contact/ambient shadow below capsule"
        );
    }

    #[test]
    fn invalid_spec_and_strings_return_explicit_errors() {
        assert!(GlassMaterial::parse("frosted").is_err());
        assert!(GlassTier::parse("low").is_err());
        assert_eq!(clamp_glass_dpr(f32::NAN), 1.0);
        assert_eq!(clamp_glass_dpr(0.5), 1.0);
        assert_eq!(clamp_glass_dpr(8.0), 4.0);

        let bad_env = GlassBackdropSpec {
            tier: GlassTier::Ultra,
            material: GlassMaterial::Clear,
            envelope: sk::Rect::new(10.0, 0.0, 5.0, 10.0),
            sigma_override: None,
            dpr: 1.0,
        };
        assert!(bad_env.validate().is_err());

        let bad_sigma = GlassBackdropSpec {
            tier: GlassTier::Ultra,
            material: GlassMaterial::Clear,
            envelope: sk::Rect::new(0.0, 0.0, 10.0, 10.0),
            sigma_override: Some(-1.0),
            dpr: 1.0,
        };
        assert!(bad_sigma.validate().is_err());
    }

    #[test]
    fn chromatic_dispersion_splits_bevel_edges_and_preserves_flat_interior_and_feather_neutrality() {
        let effects = GlassEffects::compile().expect("compile");
        let w = 200.0f32;
        let h = 100.0f32;
        let vp_w = 280.0f32;
        let vp_h = 180.0f32;
        let left = 40.0f32;
        let top = 40.0f32;

        let render_dispersion = |material: GlassMaterial, tier: GlassTier| -> (i32, i32) {
            let mut engine = UiEngine::new();
            let vp = ViewportId(1);
            let root = engine
                .create_viewport(vp, sk::Size::new(vp_w, vp_h), 1.0, taffy::Style::default())
                .expect("viewport");

            // Crisp high-contrast horizontal white bar passing across the top/bottom bevels
            // and center so refracted rays crossing the bevel experience strong luminance gradients.
            let mut white = sk::Paint::new(sk::Color4f::new(1.0, 1.0, 1.0, 1.0), None);
            white.set_anti_alias(false);
            let bg = engine
                .create_node(
                    vp,
                    taffy::Style {
                        position: taffy::Position::Absolute,
                        size: taffy::Size {
                            width: taffy::Dimension::length(vp_w),
                            height: taffy::Dimension::length(vp_h),
                        },
                        ..Default::default()
                    },
                    VisualSpec {
                        content: vec![
                            // Crisp 3dp white line cutting through both Clear and Regular bevel focal zones
                            DrawOp::Shape {
                                geometry: Some(Reactive::Static(NodeShape::Rect(
                                    sk::Rect::from_xywh(0.0, 49.0, vp_w, 3.0),
                                ))),
                                paint: Reactive::Static(white.clone()),
                                bounds: BoundsPolicy::Auto,
                            },
                            // White band in the flat interior plateau (y = 85..95)
                            DrawOp::Shape {
                                geometry: Some(Reactive::Static(NodeShape::Rect(
                                    sk::Rect::from_xywh(0.0, 86.0, vp_w, 8.0),
                                ))),
                                paint: Reactive::Static(white),
                                bounds: BoundsPolicy::Auto,
                            },
                        ],
                        ..Default::default()
                    },
                )
                .expect("bg");
            engine.append_child(root, bg).expect("append bg");

            let (optics_a, optics_b) = glass_optics_vectors(material, 40.0, tier, None);
            let slots = GlassBackdropSlots {
                viewport_meta: engine.create_slot([left, top, 1.0, 0.0]),
                track_geom: engine.create_slot([w * 0.5, h * 0.5, w * 0.5 - 1.0, h * 0.5 - 1.0]),
                lens_geom: engine.create_slot([0.0; 4]),
                lens_state: engine.create_slot([0.0, 0.0, 6.0, 0.0]),
                lens_lift: engine.create_slot(0.0),
                orb_geom: engine.create_slot([
                    0.0,
                    0.0,
                    0.0,
                    if material == GlassMaterial::Clear {
                        1.0
                    } else {
                        0.0
                    },
                ]),
                optics_a: engine.create_slot(optics_a),
                optics_b: engine.create_slot(optics_b),
                pointer_light: engine.create_slot([0.0; 4]),
                rim_color: engine.create_slot([1.0, 1.0, 1.0, 1.0]),
            };
            let spec = GlassBackdropSpec {
                tier,
                material,
                envelope: sk::Rect::new(-4.0, -4.0, w + 4.0, h + 4.0),
                sigma_override: None,
                dpr: 1.0,
            };
            let filter = effects.build_backdrop(&spec, &slots).expect("filter");
            let glass = engine
                .create_node(
                    vp,
                    taffy::Style {
                        position: taffy::Position::Absolute,
                        inset: taffy::Rect {
                            left: taffy::LengthPercentageAuto::length(left),
                            top: taffy::LengthPercentageAuto::length(top),
                            right: taffy::LengthPercentageAuto::auto(),
                            bottom: taffy::LengthPercentageAuto::auto(),
                        },
                        size: taffy::Size {
                            width: taffy::Dimension::length(w),
                            height: taffy::Dimension::length(h),
                        },
                        ..Default::default()
                    },
                    VisualSpec {
                        shape: Reactive::Static(NodeShape::RRect(sk::RRect::new_rect_xy(
                            sk::Rect::from_wh(w, h),
                            40.0,
                            40.0,
                        ))),
                        underlay: vec![DrawOp::Backdrop {
                            filter,
                            tile_mode: sk::TileMode::Clamp,
                            bounds: BoundsPolicy::Envelope(spec.envelope),
                        }],
                        ..Default::default()
                    },
                )
                .expect("glass");
            engine.append_child(root, glass).expect("append glass");

            let mut surface =
                sk::surfaces::raster_n32_premul((vp_w as i32, vp_h as i32)).expect("surface");
            let frame = engine.prepare_frame(vp).expect("prepare");
            frame
                .replay_frame(
                    surface.canvas(),
                    ReplayRequest {
                        repaint: RepaintRegion::Full,
                        background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
                    },
                )
                .expect("replay");
            frame.commit_frame();

            let info = sk::ImageInfo::new(
                (vp_w as i32, vp_h as i32),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Premul,
                None,
            );
            let mut pixels = vec![0u8; (vp_w as usize) * (vp_h as usize) * 4];
            assert!(surface.read_pixels(&info, &mut pixels, (vp_w as usize) * 4, (0, 0)));

            let max_rb_diff = |y_start: usize, y_end: usize| -> i32 {
                let mut peak = 0i32;
                for y in y_start..y_end {
                    for x in 100..180 {
                        let idx = (y * (vp_w as usize) + x) * 4;
                        let r = i32::from(pixels[idx]);
                        let b = i32::from(pixels[idx + 2]);
                        peak = peak.max((r - b).abs());
                    }
                }
                peak
            };
            // Top curved bevel (y = 41..56) vs flat reading plateau (y = 84..96)
            (max_rb_diff(41, 56), max_rb_diff(84, 96))
        };

        let (clear_ultra_bevel, clear_ultra_center) =
            render_dispersion(GlassMaterial::Clear, GlassTier::Ultra);
        let (clear_bal_bevel, _) = render_dispersion(GlassMaterial::Clear, GlassTier::Balanced);
        let (reg_ultra_bevel, reg_ultra_center) =
            render_dispersion(GlassMaterial::Regular, GlassTier::Ultra);
        let (feather_bevel, _) = render_dispersion(GlassMaterial::Clear, GlassTier::Feather);

        assert!(
            clear_ultra_bevel >= 60,
            "Clear Ultra bevel must exhibit crisp visible Cauchy chromatic dispersion, got |R-B|={clear_ultra_bevel}"
        );
        assert!(
            clear_bal_bevel >= 35,
            "Clear Balanced bevel must preserve visible Cauchy chromatic dispersion, got |R-B|={clear_bal_bevel}"
        );
        assert!(
            reg_ultra_bevel >= 25,
            "Regular Ultra bevel must preserve visible Cauchy chromatic dispersion, got |R-B|={reg_ultra_bevel}"
        );
        assert!(
            clear_ultra_center <= 8 && reg_ultra_center <= 8,
            "Flat reading interior must remain free of chromatic fringing (clear={clear_ultra_center}, regular={reg_ultra_center})"
        );
        assert!(
            feather_bevel <= 8,
            "Feather tier must disable dispersion cleanly, got |R-B|={feather_bevel}"
        );
    }
}
