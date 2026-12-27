//! Embedded SkSL optical shaders for Apple iOS 26 / macOS Tahoe Liquid Glass.
//!
//! Structural safety invariant:
//! - `u_dpr` (clamped `[1.0, 4.0]`) and `u_tier_id` (`0.0 = ultra`, `1.0 = balanced`,
//!   `2.0 = feather`) are baked as **static float uniforms** by [`crate::GlassEffects::build_backdrop`]
//!   at DAG construction time, matching `MatrixTransform(s)` and exact conservative `sampleRadius`
//!   bounds (`24.0 * s`, `22.0 * s`, `0.0` / `6.0 * s`). They can NEVER diverge at runtime when
//!   a caller writes to uniform `Slot`s!

/// Shared analytical SDF + convex squircle height field + exact 3D Snell's Law refraction.
///
/// Bound uniformly across [`LIQUID_GLASS_RAW_SKSL`], [`LIQUID_GLASS_BLUR_SKSL`], and
/// [`LIQUID_GLASS_FINISH_SKSL`].
pub(crate) const SHARED_LIQUID_GLASS_SKSL: &str = r#"
uniform float  u_dpr;           // baked static DPR in [1.0, 4.0] matching MatrixTransform(s) & sampleRadius
uniform float4 u_viewport_meta; // (node_origin_x, node_origin_y, unused, theme_polarity: 0=dark 1=light)
uniform float4 u_track_geom;    // (cx, cy, half_w, half_h)
uniform float4 u_lens_geom;     // (lens_cx, lens_cy, lens_half_w, lens_half_h)
uniform float4 u_orb_geom;      // (orb_cx, orb_cy, orb_radius, material_id: 0=regular 1=clear)
uniform float4 u_optics_a;      // (bevel_w, thickness, dispersion_px, corner_r)
uniform float4 u_optics_b;      // (scatter_edge, scatter_center, vibrancy, extra_veil)
uniform float4 u_pointer_light; // (vp_ptr_x, vp_ptr_y, ptr_gain, unused)
uniform float4 u_lens_state;    // (base_lift: 0..1, press_glow: 0..1, morph_k_dp, reserved)
uniform float  u_lens_lift;     // 120Hz active droplet lift (0..1)

float quintic(float u) {
    float c = clamp(u, 0.0, 1.0);
    return c * c * c * (c * (c * 6.0 - 15.0) + 10.0);
}

// Polynomial smooth min for authentic liquid gel merging when elements approach within k dp.
float2 sminPoly(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / max(k, 1e-4);
    float m = h * h * 0.5;
    float s = m * k * 0.5;
    return (a < b) ? float2(a - s, m) : float2(b - s, 1.0 - m);
}

// Analytical rounded-rectangle SDF + exact unit outward gradient + effective min half-extent.
// Returns (d, grad_x, grad_y, min_half_extent).
float4 sdRoundRectGrad(float2 p, float2 half_size, float r) {
    float min_half = max(min(half_size.x, half_size.y), 1.0);
    float rr = clamp(r, 0.0, min_half);
    float2 b = half_size - float2(rr);
    float2 s = float2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    float2 q = abs(p) - b;
    float2 q_pos = max(q, float2(0.0));
    float q_len = length(q_pos);
    float d = q_len + min(max(q.x, q.y), 0.0) - rr;
    float2 g;
    if (q_len > 1e-4) {
        g = s * (q_pos / q_len);
    } else {
        g = q.x > q.y ? float2(s.x, 0.0) : float2(0.0, s.y);
    }
    return float4(d, g.x, g.y, min_half);
}

// Analytical union of track capsule + optional satellite orb (smooth liquid meniscus when close).
float4 evalGlassSdf(float2 p) {
    float4 tr = sdRoundRectGrad(p - u_track_geom.xy, u_track_geom.zw, u_optics_a.w);
    if (u_orb_geom.z <= 0.5) {
        return tr;
    }
    float2 op = p - u_orb_geom.xy;
    float olen = length(op);
    float d_orb = olen - u_orb_geom.z;
    float2 og = olen > 1e-4 ? (op / olen) : float2(0.0, -1.0);

    // Smooth liquid meniscus blend when elements approach within morph_k dp
    float morph_k = clamp(u_lens_state.z, 0.0, 18.0);
    if (morph_k <= 0.25) {
        if (d_orb < tr.x) {
            return float4(d_orb, og.x, og.y, u_orb_geom.z);
        }
        return tr;
    }
    float2 sm = sminPoly(tr.x, d_orb, morph_k);
    float2 g_mix = normalize(mix(tr.yz, og, sm.y) + float2(1e-5, 0.0));
    float ext_mix = mix(tr.w, u_orb_geom.z, sm.y);
    return float4(sm.x, g_mix.x, g_mix.y, ext_mix);
}

// Active sliding/lifted Liquid Droplet inside Tab Bar / Segmented Control.
// Evaluates SDF in logical dp p and computes exact 1:1 physical-pixel AA coverage.
// Returns (mask, inner_sdf_d_dp, dome_off_x_dp, dome_off_y_dp).
float4 evalActiveDroplet(float2 p) {
    if (u_lens_geom.z <= 0.5 || u_lens_geom.w <= 0.5) {
        return float4(0.0, 100.0, 0.0, 0.0);
    }
    float lift = clamp(max(u_lens_state.x, u_lens_lift), 0.0, 1.0);
    float2 half_sz = u_lens_geom.zw * (1.0 + 0.14 * lift);
    float lr = min(half_sz.x, half_sz.y);
    float4 lg = sdRoundRectGrad(p - u_lens_geom.xy, half_sz, lr);
    float dpr = clamp(u_dpr, 1.0, 4.0);
    float mask = 1.0 - smoothstep(-1.0, 1.0, lg.x * dpr);

    float2 rel = (p - u_lens_geom.xy) / max(half_sz, float2(1.0));
    float r2 = clamp(dot(rel, rel), 0.0, 1.0);
    float mag_gain = 6.8 * lift;
    float2 mag_off = -rel * mag_gain * (1.0 - 0.30 * r2);

    float lx = max(-lg.x, 0.0);
    float lw = min(13.0, lr);
    float lu = clamp(lx / max(lw, 2.0), 0.0, 1.0);
    float lt = 1.0 - lu;
    float lh = pow(max(1.0 - lt * lt * lt * lt, 0.025), 0.25);
    float lslope = (lt * lt * lt) / (lh * lh * lh);
    lslope = (lslope * (0.76 * lift)) / (1.0 + 0.22 * lslope);
    float2 lbevel_off = -lg.yz * lslope * (9.0 * lift);

    float2 total_off = clamp((mag_off + lbevel_off) * mask, float2(-12.5), float2(12.5));
    return float4(mask, lg.x, total_off.x, total_off.y);
}

// Convex Squircle surface slope & 3D unit normal at inward distance x = max(-d, 0).
// Uses h(u) = (1 - (1 - u)^4)^(1/4) -> exact derivative h'(u) = (1-u)^3 / h(u)^3.
float3 evalSquircleNormal(float d, float2 grad, float min_half, float bevel_aspect) {
    float x = max(-d, 0.0);
    float w = clamp(u_optics_a.x, 6.0, max(min_half, 6.0));
    float u = clamp(x / w, 0.0, 1.0);
    float t = 1.0 - u;
    float t4 = t * t * t * t;
    float h_safe = pow(max(1.0 - t4, 0.018), 0.25);
    float dh = (t * t * t) / (h_safe * h_safe * h_safe);
    float s_raw = dh * bevel_aspect;
    float slope = s_raw / (1.0 + 0.22 * s_raw);
    return normalize(float3(grad * slope, 1.0));
}

// True 3D Snell's Law refraction (Air n=1.0 -> Crown Glass n=1.50, eta = 0.6667).
// Strictly bounded within [-18.8, +18.8] dp so:
// - RAW max tap `(18.8 + 4.5) * dpr = 23.3 * dpr < 24.0 * dpr`
// - BLUR max tap `(18.8 + 2.475) * dpr = 21.275 * dpr < 22.0 * dpr`
float2 evalSnellOffset(float d, float2 grad, float min_half, float2 droplet_off) {
    float is_clear = step(0.5, u_orb_geom.w);
    float aspect = mix(0.74, 0.84, is_clear);
    float3 N = evalSquircleNormal(d, grad, min_half, aspect);
    float3 I = float3(0.0, 0.0, -1.0);
    float3 T = refract(I, N, 1.0 / 1.50);
    float thickness = clamp(u_optics_a.y, 4.0, 30.0);
    float2 rim_off = T.xy * (thickness / max(-T.z, 0.30));

    float2 total = rim_off + droplet_off;
    return clamp(total, float2(-18.8), float2(18.8));
}

// Bevel-gated Cauchy chromatic dispersion offset in logical dp.
// Reaches full `u_optics_a.z` across steep curved glass edges and smoothly drops to 0.0
// across the flat central reading plateau (and strictly 0.0 in Feather tier).
float evalDispersionDp(float off_len) {
    float slope_gate = pow(clamp(off_len / 11.0, 0.0, 1.0), 0.85) * smoothstep(0.35, 1.8, off_len);
    return slope_gate * clamp(u_optics_a.z, 0.0, 4.5);
}

// Optically unified, smooth bezel-to-core frost scatter across full bevelW;
// lifted active droplet clears smoothly to pure crystal.
float evalScatterWeight(float d, float min_half, float droplet_mask) {
    float x = max(-d, 0.0);
    float w = clamp(u_optics_a.x, 6.0, max(min_half, 6.0));
    float t = smoothstep(0.0, 1.0, clamp(x / w, 0.0, 1.0));
    float f = mix(u_optics_b.x, u_optics_b.y, t);
    float lift = clamp(max(u_lens_state.x, u_lens_lift), 0.0, 1.0);
    float droplet_clear = 0.90 * lift;
    f *= (1.0 - droplet_clear * droplet_mask);
    return clamp(f, 0.02, 0.82);
}
"#;

/// Branch 0 body (appended to [`SHARED_LIQUID_GLASS_SKSL`]):
/// Exact Snell refraction + continuous 5-band bevel-gated Cauchy chromatic dispersion.
/// `sampleRadius = 24.0 * dpr` strictly bounds `(18.8 + 4.5) * dpr = 23.3 * dpr`.
pub(crate) const LIQUID_GLASS_RAW_BODY_SKSL: &str = r#"
half4 main(float2 coord) {
    float dpr = clamp(u_dpr, 1.0, 4.0);
    float2 coord_dp = coord / dpr;
    float4 sdf = evalGlassSdf(coord_dp);
    float d = sdf.x;
    float alpha_sdf = 1.0 - smoothstep(-1.0, 1.0, d * dpr);

    half4 bg_raw = u_raw.eval(coord);
    if (alpha_sdf <= 0.001) {
        return half4(bg_raw.rgb, 1.0);
    }

    float4 droplet = evalActiveDroplet(coord_dp);
    float2 off_g = evalSnellOffset(d, sdf.yz, sdf.w, droplet.zw);
    float2 pg_px = coord + off_g * dpr;

    float off_len = length(off_g);
    float disp_dp = evalDispersionDp(off_len);

    half3 c_raw;
    if (disp_dp > 0.04 && off_len > 0.25) {
        float2 ray_dir = off_g / off_len;
        float2 step_px = ray_dir * (disp_dp * dpr);
        // 5-band continuous Cauchy spectrum (Red -> Amber -> Green -> Cyan -> Blue).
        // Red (lower IOR) refracts less (-step_px); Blue (higher IOR) refracts more (+step_px).
        // Weights normalize strictly to (1.0, 1.0, 1.0) so uniform backgrounds stay color-neutral.
        half3 s0 = u_raw.eval(pg_px - step_px).rgb;
        half3 s1 = u_raw.eval(pg_px - step_px * 0.5).rgb;
        half3 s2 = u_raw.eval(pg_px).rgb;
        half3 s3 = u_raw.eval(pg_px + step_px * 0.5).rgb;
        half3 s4 = u_raw.eval(pg_px + step_px).rgb;
        half r = half(0.54) * s0.r + half(0.46) * s1.r;
        half g = half(0.24) * s1.g + half(0.52) * s2.g + half(0.24) * s3.g;
        half b = half(0.46) * s3.b + half(0.54) * s4.b;
        c_raw = half3(r, g, b);
    } else if (off_len > 3.5) {
        float2 ray_dir = off_g / off_len;
        float2 ss = ray_dir * (0.45 * dpr);
        c_raw = half(0.5) * (u_raw.eval(pg_px - ss).rgb + u_raw.eval(pg_px + ss).rgb);
    } else {
        c_raw = u_raw.eval(pg_px).rgb;
    }

    float f_scatter = evalScatterWeight(d, sdf.w, droplet.x);
    half3 contrib = c_raw * half(1.0 - f_scatter);
    half3 out_rgb = mix(bg_raw.rgb, contrib, half(alpha_sdf));
    return half4(out_rgb, 1.0);
}
"#;

/// Branch 1 body (appended to [`SHARED_LIQUID_GLASS_SKSL`]):
/// Optical frosted core using the exact same Snell coordinate `P_g` with soft bevel dispersion.
/// `sampleRadius = 22.0 * dpr` strictly bounds `(18.8 + 2.475) * dpr = 21.275 * dpr`.
pub(crate) const LIQUID_GLASS_BLUR_BODY_SKSL: &str = r#"
half4 main(float2 coord) {
    float dpr = clamp(u_dpr, 1.0, 4.0);
    float2 coord_dp = coord / dpr;
    float4 sdf = evalGlassSdf(coord_dp);
    float d = sdf.x;
    float alpha_sdf = 1.0 - smoothstep(-1.0, 1.0, d * dpr);

    if (alpha_sdf <= 0.001) {
        return half4(0.0, 0.0, 0.0, 1.0);
    }

    float4 droplet = evalActiveDroplet(coord_dp);
    float2 off_g = evalSnellOffset(d, sdf.yz, sdf.w, droplet.zw);
    float2 pg_px = coord + off_g * dpr;
    float off_len = length(off_g);
    float disp_dp = evalDispersionDp(off_len) * 0.55;

    half3 c_blur;
    if (disp_dp > 0.05 && off_len > 0.25) {
        float2 ray_dir = off_g / off_len;
        float2 step_px = ray_dir * (disp_dp * dpr);
        half r = u_blur.eval(pg_px - step_px).r;
        half g = u_blur.eval(pg_px).g;
        half b = u_blur.eval(pg_px + step_px).b;
        c_blur = half3(r, g, b);
    } else {
        c_blur = u_blur.eval(pg_px).rgb;
    }

    float f_scatter = evalScatterWeight(d, sdf.w, droplet.x);
    half3 contrib = c_blur * half(f_scatter * alpha_sdf);
    return half4(contrib, 1.0);
}
"#;

/// Additive branch combiner (premul-safe opaque `A = 1.0`, zero uniforms).
pub(crate) const ADD_GLASS_BLENDER_SKSL: &str = r#"
half4 main(half4 src, half4 dst) {
    return half4(clamp(dst.rgb + src.rgb, half3(0.0), half3(1.0)), 1.0);
}
"#;

/// Post-stage Apple Liquid Glass Finish shader body (appended to [`SHARED_LIQUID_GLASS_SKSL`]).
///
/// Uses baked static `u_tier_id` (`0.0 = ultra`, `1.0 = balanced`, `2.0 = feather`) and `u_dpr` so
/// `sampleRadius` (`0.0` in Feather vs `6.0 * dpr` in Ultra/Balanced) matches shader taps by construction.
pub(crate) const LIQUID_GLASS_FINISH_BODY_SKSL: &str = r#"
half4 main(float2 coord) {
    float dpr = clamp(u_dpr, 1.0, 4.0);
    float2 coord_dp = coord / dpr;
    half4 base = u_combined.eval(coord);
    float4 sdf = evalGlassSdf(coord_dp);
    float d = sdf.x;
    float alpha_sdf = 1.0 - smoothstep(-1.0, 1.0, d * dpr);

    if (alpha_sdf <= 0.001) {
        return half4(base.rgb, 1.0);
    }

    float2 grad = sdf.yz;
    float min_half = sdf.w;
    float4 droplet = evalActiveDroplet(coord_dp);
    float droplet_mask = droplet.x;
    float droplet_d = droplet.y;
    float lift = clamp(max(u_lens_state.x, u_lens_lift), 0.0, 1.0);
    float press_glow = clamp(u_lens_state.y, 0.0, 1.0);

    float is_light = step(0.5, u_viewport_meta.w);
    float is_clear = step(0.5, u_orb_geom.w);
    float tier_id = u_tier_id;

    float3 refracted = float3(base.rgb);

    // Local background luminance estimate (5-tap ±5dp cross in Ultra/Balanced, 1-tap in Feather)
    float3 local_rgb = refracted;
    if (tier_id < 1.5) {
        float step_px = 5.0 * dpr;
        float3 c1 = float3(u_combined.eval(coord + float2(step_px, 0.0)).rgb);
        float3 c2 = float3(u_combined.eval(coord - float2(step_px, 0.0)).rgb);
        float3 c3 = float3(u_combined.eval(coord + float2(0.0, step_px)).rgb);
        float3 c4 = float3(u_combined.eval(coord - float2(0.0, step_px)).rgb);
        local_rgb = refracted * 0.36 + (c1 + c2 + c3 + c4) * 0.16;
    }
    float luma = dot(local_rgb, float3(0.2126, 0.7152, 0.0722));

    // 1. Apple Crystal Vibrancy
    float vib = clamp(u_optics_b.z, 1.0, 1.5);
    float px_luma = dot(refracted, float3(0.2126, 0.7152, 0.0722));
    float3 vibrant = clamp(mix(float3(px_luma), refracted, vib), float3(0.0), float3(1.0));

    // 2. Luminous Optical Glaze
    float extra_veil = clamp(u_optics_b.w, 0.0, 0.22);
    float3 light_glaze = float3(0.995, 0.994, 0.990);
    float3 dark_glaze  = float3(0.055, 0.062, 0.078);
    float3 glaze_col   = mix(dark_glaze, light_glaze, is_light);

    float dark_veil = mix(
        mix(0.12, 0.30, smoothstep(0.32, 0.85, luma)),
        mix(0.03, 0.13, smoothstep(0.45, 0.90, luma)),
        is_clear
    ) + extra_veil * 0.65;

    float light_veil = mix(
        mix(0.09, 0.26, 1.0 - smoothstep(0.10, 0.62, luma)),
        mix(0.02, 0.09, 1.0 - smoothstep(0.12, 0.64, luma)),
        is_clear
    ) + extra_veil * 0.45;

    float x = max(-d, 0.0);
    float veil = clamp(mix(dark_veil, light_veil, is_light), 0.02, 0.48);
    veil *= (1.0 - 0.78 * lift * droplet_mask);

    float3 body = mix(vibrant, glaze_col, veil);

    // 3. Physical 3D Squircle Surface Normal + Apple Bi-Polar Diagonal Specular Rim
    float3 N = evalSquircleNormal(d, grad, min_half, 0.82);
    float3 V = float3(0.0, 0.0, 1.0);

    float bevel_fresnel = pow(max(1.0 - N.z, 1e-5), 1.55);
    float base_sheen = mix(0.0, mix(0.016, 0.008, is_clear), is_light);
    float rim_fresnel = bevel_fresnel * mix(
        mix(0.055, 0.045, is_clear),
        mix(0.10, 0.07, is_clear),
        is_light
    );
    float lum_lift = (base_sheen + rim_fresnel) * (1.0 - 0.5 * droplet_mask);
    body = body + (float3(1.0) - body) * lum_lift;

    float3 L_top = normalize(float3(-0.58, -0.78, 0.42));
    float3 H_top = normalize(L_top + V);
    float spec_top = pow(max(dot(N, H_top), 0.0), 42.0);

    float3 L_bot = normalize(float3(0.58, 0.78, 0.44));
    float3 H_bot = normalize(L_bot + V);
    float spec_bot = pow(max(dot(N, H_bot), 0.0), 48.0);

    float2 light_axis = normalize(float2(-0.62, -0.78));
    float diag = dot(grad, light_axis);
    float arc_top = pow(max(diag, 0.0), 1.85);
    float arc_bot = pow(max(-diag, 0.0), 2.15);

    float rim_in = smoothstep(0.0, 1.05, x);
    float w_edge_hair = exp(-pow((x - 1.00) / 0.78, 2.0)) * rim_in;
    float w_bevel_glow = exp(-pow((x - 2.60) / 2.40, 2.0)) * smoothstep(0.0, 0.85, x);
    float fresnel = pow(max(1.0 - N.z, 0.0), 2.6);

    float2 local_ptr = u_pointer_light.xy - u_viewport_meta.xy;
    float ptr_dist = length(local_ptr - coord_dp);
    float ptr_falloff = exp(-ptr_dist * 0.0085) * clamp(u_pointer_light.z, 0.0, 1.0);
    float3 L_ptr = normalize(float3(local_ptr - coord_dp, 72.0));
    float3 H_ptr = normalize(L_ptr + V);
    float spec_ptr = pow(max(dot(N, H_ptr), 0.0), 36.0) * ptr_falloff * (w_edge_hair * 0.75 + w_bevel_glow * 0.45) * 0.55;

    float rim_bipolar =
        (0.07 + 0.64 * arc_top + 0.42 * arc_bot) * w_edge_hair +
        (0.28 * spec_top + 0.18 * spec_bot) * w_bevel_glow +
        0.14 * fresnel * w_edge_hair;

    // Prismatic caustic dispersion along curved bevel specular & Fresnel rim (disabled in Feather).
    float prism_gain = clamp(u_optics_a.z / 3.0, 0.0, 1.2);
    float3 prism_spec = float3(0.0);
    if (prism_gain > 0.01) {
        float w_r = exp(-pow((x - 2.00) / 2.15, 2.0)) * smoothstep(0.0, 0.70, x);
        float w_b = exp(-pow((x - 3.30) / 2.35, 2.0)) * smoothstep(0.0, 0.85, x);
        float3 band_delta = float3(w_r - w_bevel_glow, 0.0, w_b - w_bevel_glow);
        float prism_energy = (0.34 * spec_top + 0.24 * spec_bot + 0.60 * spec_ptr + 0.30 * fresnel * smoothstep(0.08, 0.60, luma)) * prism_gain * u_rim_color.a;
        prism_spec = band_delta * prism_energy;
    }

    // 4. Active Liquid Droplet Rim & Specular Elevation
    float droplet_spec = 0.0;
    if (droplet_mask > 0.01) {
        float dx_in = max(-droplet_d, 0.0);
        float d_hair = exp(-pow((dx_in - 1.00) / 0.82, 2.0)) * smoothstep(0.0, 0.90, dx_in);
        float2 d_rel = normalize((coord_dp - u_lens_geom.xy) + float2(1e-4, 0.0));
        float d_diag = dot(d_rel, light_axis);
        float d_top = pow(max(d_diag, 0.0), 1.6);
        float d_bot = pow(max(-d_diag, 0.0), 2.0);
        float d_rim = (0.14 + 0.64 * d_top + 0.38 * d_bot) * d_hair;

        float3 rest_tint = mix(float3(1.0, 1.0, 1.0), float3(0.06, 0.07, 0.09), is_light);
        float rest_mix = mix(0.11, 0.075, is_light) * (1.0 - lift) * droplet_mask;
        body = mix(body, rest_tint, rest_mix);

        droplet_spec = d_rim * mix(0.28, 1.00, lift) + 0.05 * lift * droplet_mask;
        if (prism_gain > 0.01 && lift > 0.05) {
            float dw_r = exp(-pow((dx_in - 1.65) / 1.55, 2.0)) * smoothstep(0.0, 0.70, dx_in);
            float dw_g = exp(-pow((dx_in - 2.30) / 1.65, 2.0)) * smoothstep(0.0, 0.80, dx_in);
            float dw_b = exp(-pow((dx_in - 3.00) / 1.75, 2.0)) * smoothstep(0.0, 0.85, dx_in);
            prism_spec += float3(dw_r - dw_g, 0.0, dw_b - dw_g) * (0.28 * lift * prism_gain * droplet_mask);
        }
    }

    float spec_total = clamp((rim_bipolar + spec_ptr) * u_rim_color.a + droplet_spec + press_glow * 0.22, 0.0, 0.88);
    float3 spec_rgb = clamp(u_rim_color.rgb * spec_total + prism_spec, float3(0.0), float3(0.95));

    float3 out_col = body + (float3(1.0) - body) * spec_rgb;

    float outer_edge = exp(-pow((x - 0.55) / 0.55, 2.0)) * smoothstep(0.0, 0.45, x);
    float contour_alpha = mix(0.08, 0.065, is_light);
    float3 contour_col = mix(float3(0.04, 0.05, 0.07), float3(0.16, 0.18, 0.22), is_light);
    out_col = mix(out_col, contour_col, outer_edge * contour_alpha * (1.0 - arc_top * 0.70));

    float ign = fract(52.9829189 * fract(dot(coord, float2(0.06711056, 0.00583715))));
    out_col += (ign - 0.5) / 255.0;

    float3 composed = mix(refracted, clamp(out_col, float3(0.0), float3(1.0)), alpha_sdf);
    return half4(half3(composed), 1.0);
}
"#;

/// C2 finite-support elevation shadow shader.
/// Reaches exact `0.000` alpha strictly inside [`crate::GLASS_SHADOW_PAD`] (`24.0` dp).
pub(crate) const GLASS_SHADOW_SKSL: &str = r#"
uniform float4 u_track_geom; // (cx, cy, half_w, half_h) in shadow node local coordinates
uniform float4 u_orb_geom;   // (orb_cx, orb_cy, orb_radius, 0)
uniform float4 u_meta;       // (corner_r, theme_polarity: 0=dark 1=light, elevation_gain, 0)

float quinticS(float t) {
    float c = clamp(t, 0.0, 1.0);
    return c * c * c * (c * (c * 6.0 - 15.0) + 10.0);
}

float sdRoundRectS(float2 p, float2 half_size, float r) {
    float rr = clamp(r, 0.0, min(half_size.x, half_size.y));
    float2 q = abs(p) - (half_size - float2(rr));
    return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - rr;
}

float evalShadowSdf(float2 p) {
    float d_track = sdRoundRectS(p - u_track_geom.xy, u_track_geom.zw, u_meta.x);
    if (u_orb_geom.z <= 0.5) {
        return d_track;
    }
    float d_orb = length(p - u_orb_geom.xy) - u_orb_geom.z;
    return min(d_track, d_orb);
}

half4 main(float2 coord) {
    float d_here = evalShadowSdf(coord);
    float outside_mask = smoothstep(-0.5, 0.8, d_here);
    if (outside_mask <= 0.001) {
        return half4(0.0);
    }

    // Contact shadow: offset (0, 1.5dp), exact finite support radius = 5.5dp (reaches 0 at 7.0dp)
    float d_contact = max(evalShadowSdf(coord - float2(0.0, 1.5)), 0.0);
    float tc = 1.0 - quinticS(d_contact / 5.5);
    float contact = tc * tc;

    // Ambient shadow: offset (0, 5.5dp), exact finite support radius = 16.5dp (reaches 0 at 22.0dp < 24dp pad!)
    float d_ambient = max(evalShadowSdf(coord - float2(0.0, 5.5)), 0.0);
    float ta = 1.0 - quinticS(d_ambient / 16.5);
    float ambient = ta * ta;

    float is_light = step(0.5, u_meta.y);
    float c_alpha = mix(0.22, 0.11, is_light) * contact;
    float a_alpha = mix(0.26, 0.13, is_light) * ambient;
    float alpha = clamp((c_alpha + a_alpha) * outside_mask * u_meta.z, 0.0, 0.42);

    float3 shadow_col = mix(float3(0.0, 0.0, 0.01), float3(0.04, 0.05, 0.08), is_light);
    return half4(half3(shadow_col * alpha), half(alpha));
}
"#;

pub(crate) fn build_raw_sksl() -> String {
    format!("uniform shader u_raw;\n{SHARED_LIQUID_GLASS_SKSL}\n{LIQUID_GLASS_RAW_BODY_SKSL}")
}

pub(crate) fn build_blur_sksl() -> String {
    format!("uniform shader u_blur;\n{SHARED_LIQUID_GLASS_SKSL}\n{LIQUID_GLASS_BLUR_BODY_SKSL}")
}

pub(crate) fn build_finish_sksl() -> String {
    format!(
        "uniform shader u_combined;\nuniform float u_tier_id;\nuniform float4 u_rim_color;\n{SHARED_LIQUID_GLASS_SKSL}\n{LIQUID_GLASS_FINISH_BODY_SKSL}"
    )
}
