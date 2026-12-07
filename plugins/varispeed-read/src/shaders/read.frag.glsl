#version 150

// Varispeed Read: fetch four ring-buffer layers around the fractional read
// position, interpolate them with a Catmull-Rom cubic by u_frac (VS-INTERP), then
// blend with the live source using two independent gains in the selected colour space.

in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;        // live source
uniform vec2 u_uv_scale;          // Width/HardwareWidth, ...
uniform sampler2DArray u_buffer;  // shared ring buffer
uniform float u_layer_prev;
uniform float u_layer0;
uniform float u_layer1;
uniform float u_layer_next;
uniform float u_frac;             // interp weight u_layer0 -> u_layer1
uniform float u_dry;
uniform float u_wet;
uniform float u_gamma;            // blend space (1.0 = perceptual)

vec4 sampleContent(vec2 uv) {
    vec2 ts = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 texel = 1.0 / ts;
    vec2 lo = 0.5 * texel;
    vec2 hi = max(u_uv_scale - 0.5 * texel, lo);
    return texture(u_input, clamp(uv * u_uv_scale, lo, hi));
}

vec4 catmull(vec4 p0, vec4 p1, vec4 p2, vec4 p3, float t) {
    float tc = clamp(t, 0.0, 1.0);
    float t2 = tc * tc;
    float t3 = t2 * tc;
    vec4 v = 0.5 * ((2.0 * p1)
                  + (-p0 + p2) * tc
                  + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                  + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
    return clamp(v, 0.0, 1.0);
}

// Guard black channels against `exp2(exponent * log2(0.0))` -> NaN on strict drivers.
vec3 safePow(vec3 base, float exponent) {
    vec3 b = max(base, vec3(0.0));
    vec3 safe_b = max(b, vec3(1e-6));
    return mix(pow(safe_b, vec3(exponent)), vec3(0.0), lessThanEqual(b, vec3(0.0)));
}

void main() {
    vec4 live = (u_dry > 0.0) ? sampleContent(v_uv) : vec4(0.0);
    vec4 loopc = vec4(0.0);
    if (u_wet > 0.0) {
        vec4 p0 = texture(u_buffer, vec3(v_uv, u_layer_prev));
        vec4 p1 = texture(u_buffer, vec3(v_uv, u_layer0));
        vec4 p2 = texture(u_buffer, vec3(v_uv, u_layer1));
        vec4 p3 = texture(u_buffer, vec3(v_uv, u_layer_next));
        loopc = catmull(p0, p1, p2, p3, u_frac);
    }

    if (abs(u_gamma - 1.0) < 1e-4) {
        out_color = clamp(u_dry * live + u_wet * loopc, 0.0, 1.0);
    } else {
        float g = max(u_gamma, 1e-4);
        vec3 l = safePow(live.rgb, g);
        vec3 b = safePow(loopc.rgb, g);
        vec3 mixed = clamp(u_dry * l + u_wet * b, 0.0, 1.0);
        float a = clamp(u_dry * live.a + u_wet * loopc.a, 0.0, 1.0);
        out_color = vec4(safePow(mixed, 1.0 / g), a);
    }
}
