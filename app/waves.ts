export const waves = `
uniform float2 size;
uniform float time;
uniform float4 anchor;  // (btn_cx, btn_cy, 0, 0) in logical dp
uniform float4 pointer; // (ptr_x, ptr_y, vel_gain, contact) — updated purely in Rust
uniform float touchGlow;
uniform float elasticEnergy;
uniform float4 wave0;   // (origin_x, origin_y, birth_time, amplitude)
uniform float4 wave1;
uniform float4 wave2;
uniform float4 wave3;
uniform float4 wave4;
uniform float4 wave5;
uniform float4 wave6;
uniform float4 wave7;
uniform float4 wave8;
uniform float4 wave9;
uniform float4 wave10;
uniform float4 wave11;
uniform float4 wave12;
uniform float4 wave13;
uniform float4 wave14;
uniform float4 wave15;
uniform float4 wave16;
uniform float4 wave17;
uniform float4 wave18;
uniform float4 wave19;

const float WAVE_LIFE = 3.2;

// Dispersive cylindrical wave packet with smooth natural extinction (zero abrupt cut-off).
float3 wavePacket(float2 xy, float scale, float t, float4 w) {
    float age = t - w.z;
    if (w.w <= 0.001 || age < 0.0 || age >= WAVE_LIFE) {
        return float3(0.0);
    }
    float2 d = (xy - w.xy) / scale;
    float r = length(d);
    float front = r - age * 0.44;
    float spread = 0.075 + age * 0.055;
    float fade = 1.0 - smoothstep(WAVE_LIFE * 0.72, WAVE_LIFE, age);
    float env = exp(-(front * front) / (spread * spread))
              * exp(-age * 1.25) * fade * w.w / sqrt(1.0 + 4.5 * r);
    float osc = sin(r * 26.0 - age * 15.0);
    float2 dir = d / (r + 0.015);
    return float3(dir * (env * osc * 0.045), env * (0.55 + 0.45 * osc));
}

// Aperiodic quasi-crystal optical potential (irrational frequency ratios: 1, 1/phi, 1/sqrt(2), 1/sqrt(3)).
float potential(float2 q, float t) {
    float t1 = t * 0.36;
    float t2 = t * 0.222492;
    float t3 = t * 0.254558;
    float t4 = t * 0.207846;

    float2 swirl = float2(
        sin(q.y * 2.6 + t2) * 0.135 + cos(q.x * 1.85 - q.y * 1.25 - t3) * 0.085,
        cos(q.x * 2.4 - t1) * 0.135 + sin(q.x * 1.35 + q.y * 2.05 + t4) * 0.085
    );
    float2 u = q + swirl;

    float s1 = sin(u.x * 3.1 - u.y * 4.2 + t1 + 0.55);
    float s2 = sin(u.x * 2.25 + u.y * 3.55 - t2 * 1.35 + 1.15);
    float s3 = cos(u.x * 4.75 + u.y * 1.75 + t3 * 1.25 - 0.35);
    float s4 = sin(length(u - float2(0.26 * sin(t4), 0.17 * cos(t2))) * 4.1 - t1 * 1.08 + 0.42);
    return 0.44 * s1 + 0.34 * s2 + 0.22 * s3 + 0.25 * s4;
}

half4 main(float2 xy) {
    float scale = max(360.0, min(size.x, size.y));
    float px = 1.0 / scale;
    float2 uv = xy / max(size, float2(1.0));
    float2 p = (xy - anchor.xy) / scale;

    // Superpose up to 20 concurrent real-time wave packets; token-bucket pacing guarantees
    // every packet travels to natural extinction without ever being forcibly cleared.
    float3 wsum = wavePacket(xy, scale, time, wave0)
                + wavePacket(xy, scale, time, wave1)
                + wavePacket(xy, scale, time, wave2)
                + wavePacket(xy, scale, time, wave3)
                + wavePacket(xy, scale, time, wave4)
                + wavePacket(xy, scale, time, wave5)
                + wavePacket(xy, scale, time, wave6)
                + wavePacket(xy, scale, time, wave7)
                + wavePacket(xy, scale, time, wave8)
                + wavePacket(xy, scale, time, wave9)
                + wavePacket(xy, scale, time, wave10)
                + wavePacket(xy, scale, time, wave11)
                + wavePacket(xy, scale, time, wave12)
                + wavePacket(xy, scale, time, wave13)
                + wavePacket(xy, scale, time, wave14)
                + wavePacket(xy, scale, time, wave15)
                + wavePacket(xy, scale, time, wave16)
                + wavePacket(xy, scale, time, wave17)
                + wavePacket(xy, scale, time, wave18)
                + wavePacket(xy, scale, time, wave19);

    float wlen = length(wsum.xy);
    float2 q = p + wsum.xy / (1.0 + wlen * 4.5);

    // Live pointer potential well: touching or dragging subtly warps the contours in real time.
    float2 ft = (xy - pointer.xy) / scale;
    float fr2 = dot(ft, ft);
    float touchField = touchGlow * exp(-fr2 * 7.2);
    q -= ft * (0.092 * touchField);

    // Sympathetic curvature breathing coupled to the glass button's live elastic spring energy.
    q *= 1.0 - 0.048 * elasticEnergy * exp(-dot(p, p) * 5.2);

    float eps = px * 1.6;
    float f0 = potential(q, time);
    float fx = potential(q + float2(eps, 0.0), time);
    float fy = potential(q + float2(0.0, eps), time);
    float2 grad = float2(fx - f0, fy - f0) / eps;
    float glen = max(length(grad), 0.35);

    // 1. Sculptural obsidian-titanium relief lighting.
    float3 N = normalize(float3(-grad * 0.20, 1.0));
    float3 L1 = normalize(float3(-0.56, -0.68, 0.48));
    float3 L2 = normalize(float3(0.64, 0.38, 0.66));
    float3 V = float3(0.0, 0.0, 1.0);
    float spec1 = pow(max(dot(N, normalize(L1 + V)), 0.0), 18.0);
    float spec2 = pow(max(dot(N, normalize(L2 + V)), 0.0), 12.0);
    float diff = max(dot(N, L1), 0.0);

    // Deep archival obsidian canvas with subtle brushed titanium tonal depth.
    float3 col = float3(0.025, 0.029, 0.040);
    col += float3(0.042, 0.049, 0.066) * diff;
    col += float3(0.115, 0.125, 0.148) * spec1;
    col += float3(0.072, 0.064, 0.056) * spec2;

    // 2. High-contrast broad-spectrum alabaster & platinum caustic filaments.
    // Gradient-normalized screen-space distance keeps every crest razor-sharp at any DPR,
    // giving lim-liquid-glass full RGB energy to split via 5-band Cauchy dispersion.
    float d0 = abs(f0) / (glen * px);
    float d1 = abs(abs(f0) - 0.56) / (glen * px);
    float primaryCore = 1.0 - smoothstep(0.6, 2.5, d0);
    float primaryHalo = exp(-d0 * 0.095);
    float secondaryLine = 1.0 - smoothstep(0.5, 2.0, d1);
    float secondaryHalo = exp(-d1 * 0.16);

    // 3. Precision architectural iso-contours of the live potential field.
    float isoFreq = 5.0;
    float isoDist = abs(fract(f0 * isoFreq + 0.5) - 0.5) / (glen * isoFreq * px);
    float isoHairline = 1.0 - smoothstep(0.35, 1.25, isoDist);

    // Broad-spectrum warm alabaster to cool silver-platinum tone sweep (zero cheap neon).
    float warmMix = smoothstep(-0.45, 0.48, p.x * 0.85 - p.y * 0.35);
    float3 filamentTint = mix(float3(0.85, 0.90, 0.98), float3(0.99, 0.95, 0.89), warmMix);
    float3 silkTint = mix(float3(0.55, 0.62, 0.74), float3(0.82, 0.75, 0.66), warmMix);

    // Keep the logo and headline calm and effortlessly legible while letting the brightest
    // optical filaments sweep directly through the glass button focal zone.
    float2 headerDelta = (xy - (anchor.xy + float2(0.0, -148.0))) / float2(168.0, 118.0);
    float headerCalm = smoothstep(0.52, 1.28, length(headerDelta));
    float focalBoost = 0.72 + 0.42 * exp(-dot(p * float2(0.85, 1.35), p * float2(0.85, 1.35)) * 2.2);

    float3 light = float3(0.0);
    light += filamentTint * (primaryCore * 0.92 + primaryHalo * 0.34);
    light += silkTint * (secondaryLine * 0.46 + secondaryHalo * 0.18);
    light += mix(silkTint, float3(1.0), 0.35) * (isoHairline * 0.24);

    // Wave superposition & live finger touch subtly illuminate local contours in warm pearl.
    float waveBoost = 1.0 - exp(-max(wsum.z, 0.0) * 1.1);
    light += float3(0.96, 0.94, 0.90) * waveBoost * (0.14 + 0.46 * isoHairline + 0.35 * primaryHalo);
    light += float3(0.92, 0.94, 0.98) * touchField * (0.09 + 0.22 * isoHairline);

    col += light * focalBoost * (0.14 + 0.86 * headerCalm);

    // Subtle studio vignette and 1-bit IGN dithering to eliminate OLED dark-tone banding.
    col *= 1.0 - 0.34 * dot(uv - 0.5, uv - 0.5);
    float ign = fract(52.9829189 * fract(dot(xy, float2(0.06711056, 0.00583715))));
    col += (ign - 0.5) / 255.0;

    return half4(half3(clamp(col, float3(0.0), float3(1.0))), 1.0);
}
`;
