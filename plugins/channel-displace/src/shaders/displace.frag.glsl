#version 150
in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;
uniform float u_amount;
uniform int u_pattern;  // 0=cyclic, 1=mutual
uniform float u_angle;
uniform float u_dry_wet;
uniform vec2 u_uv_scale;

vec4 sampleContent(vec2 uv) {
    vec2 ts = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 texel = 1.0 / ts;
    vec2 lo = 0.5 * texel;
    vec2 hi = max(u_uv_scale - 0.5 * texel, lo);
    return texture(u_input, clamp(uv * u_uv_scale, lo, hi));
}

// Catmull-Rom basis for taps at -1, 0, +1, +2. Sums to 1 for any f.
vec4 crWeights(float f) {
    float f2 = f * f;
    float f3 = f2 * f;
    return vec4(-0.5 * f3 +       f2 - 0.5 * f,
                 1.5 * f3 - 2.5 * f2           + 1.0,
                -1.5 * f3 + 2.0 * f2 + 0.5 * f,
                 0.5 * f3 - 0.5 * f2);
}

// 16-tap Catmull-Rom clamped to [0, 1] so negative lobes cannot diverge downstream
// nonlinear stages (e.g. LogisticFeedback) inside float RGBA16F feedback loops.
vec4 sampleCubic(vec2 uv) {
    vec2 texSize = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 texel = 1.0 / texSize;
    vec2 lo = 0.5 * texel;
    vec2 hi = max(u_uv_scale - 0.5 * texel, lo);

    vec2 p = uv * u_uv_scale * texSize - 0.5;
    vec2 i0 = floor(p);
    vec2 f = p - i0;
    vec4 wx = crWeights(f.x);
    vec4 wy = crWeights(f.y);

    vec4 acc = vec4(0.0);
    for (int j = 0; j < 4; ++j) {
        for (int i = 0; i < 4; ++i) {
            vec2 tap = (i0 + vec2(float(i) - 1.0, float(j) - 1.0) + 0.5) * texel;
            acc += texture(u_input, clamp(tap, lo, hi)) * wx[i] * wy[j];
        }
    }
    return clamp(acc, 0.0, 1.0);
}

void main() {
    vec4 original = clamp(sampleContent(v_uv), 0.0, 1.0);

    vec2 content = max(vec2(textureSize(u_input, 0)), vec2(1.0)) * max(u_uv_scale, vec2(1e-5));
    float aspect = content.x / max(content.y, 1.0);
    vec2 dir = vec2(cos(u_angle), sin(u_angle) * aspect) * u_amount;

    float r_out, g_out, b_out;

    if (u_pattern == 0) {
        vec2 uv_r = v_uv + dir * original.g;
        vec2 uv_g = v_uv + dir * original.b;
        vec2 uv_b = v_uv + dir * original.r;

        r_out = sampleCubic(uv_r).r;
        g_out = sampleCubic(uv_g).g;
        b_out = sampleCubic(uv_b).b;
    } else {
        float avg_gb = (original.g + original.b) * 0.5;
        float avg_rb = (original.r + original.b) * 0.5;
        float avg_rg = (original.r + original.g) * 0.5;

        vec2 uv_r = v_uv + dir * avg_gb;
        vec2 uv_g = v_uv + dir * avg_rb;
        vec2 uv_b = v_uv + dir * avg_rg;

        r_out = sampleCubic(uv_r).r;
        g_out = sampleCubic(uv_g).g;
        b_out = sampleCubic(uv_b).b;
    }

    vec4 displaced = vec4(r_out, g_out, b_out, original.a);
    out_color = clamp(mix(original, displaced, clamp(u_dry_wet, 0.0, 1.0)), 0.0, 1.0);
}
