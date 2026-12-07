#version 150

// Shared node output: two independent gains, NOT a crossfade.
//   perceptual (u_gamma == 1): out = clamp(dry*live + wet*buffer, 0, 1)
//   linear     (u_gamma  > 1): out = encode(clamp(dry*decode(live)
//                                                + wet*decode(buffer), 0, 1))

in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;        // node input (live source)
uniform vec2 u_uv_scale;          // Width/HardwareWidth, Height/HardwareHeight
uniform sampler2DArray u_buffer;  // shared ring buffer
uniform float u_layer;            // layer to read (full-delay tap)
uniform float u_dry;              // gain on live input
uniform float u_wet;              // gain on buffer
uniform float u_gamma;            // blend-space exponent (1.0 = perceptual)

vec4 sampleContent(vec2 uv) {
    vec2 ts = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 texel = 1.0 / ts;
    vec2 lo = 0.5 * texel;
    vec2 hi = max(u_uv_scale - 0.5 * texel, lo);
    return texture(u_input, clamp(uv * u_uv_scale, lo, hi));
}

// Guard black channels against `exp2(exponent * log2(0.0))` -> NaN on strict drivers.
vec3 safePow(vec3 base, float exponent) {
    vec3 b = max(base, vec3(0.0));
    vec3 safe_b = max(b, vec3(1e-6));
    return mix(pow(safe_b, vec3(exponent)), vec3(0.0), lessThanEqual(b, vec3(0.0)));
}

void main() {
    vec4 live = (u_dry > 0.0) ? sampleContent(v_uv) : vec4(0.0);
    vec4 buf  = (u_wet > 0.0) ? texture(u_buffer, vec3(v_uv, u_layer)) : vec4(0.0);

    if (abs(u_gamma - 1.0) < 1e-4) {
        out_color = clamp(u_dry * live + u_wet * buf, 0.0, 1.0);
    } else {
        float g = max(u_gamma, 1e-4);
        vec3 l = safePow(live.rgb, g);
        vec3 b = safePow(buf.rgb, g);
        vec3 mixed = clamp(u_dry * l + u_wet * b, 0.0, 1.0);
        float a = clamp(u_dry * live.a + u_wet * buf.a, 0.0, 1.0);
        out_color = vec4(safePow(mixed, 1.0 / g), a);
    }
}
