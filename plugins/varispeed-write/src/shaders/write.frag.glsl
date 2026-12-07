#version 150

// Varispeed Write: record `Send * input` into the ring-buffer layer bound as the
// render target. Pure overwrite (blend disabled).
in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;
uniform vec2 u_uv_scale;
uniform float u_send;

vec4 sampleContent(vec2 uv) {
    vec2 ts = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 texel = 1.0 / ts;
    vec2 lo = 0.5 * texel;
    vec2 hi = max(u_uv_scale - 0.5 * texel, lo);
    return texture(u_input, clamp(uv * u_uv_scale, lo, hi));
}

void main() {
    out_color = max(u_send, 0.0) * max(sampleContent(v_uv), vec4(0.0));
}
