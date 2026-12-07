#version 150

in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;
uniform sampler2D u_previous;
uniform float u_rate;
uniform vec2 u_uv_scale;

vec4 sampleContent(vec2 uv) {
    vec2 ts = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 texel = 1.0 / ts;
    vec2 lo = 0.5 * texel;
    vec2 hi = max(u_uv_scale - 0.5 * texel, lo);
    return texture(u_input, clamp(uv * u_uv_scale, lo, hi));
}

void main() {
    vec4 input_col = clamp(sampleContent(v_uv), 0.0, 1.0);
    vec4 prev_col = clamp(texture(u_previous, v_uv), 0.0, 1.0);
    float r = clamp(u_rate, 0.0, 1.0);
    vec4 delta = clamp(input_col - prev_col, -r, r);
    out_color = clamp(prev_col + delta, 0.0, 1.0);
}
