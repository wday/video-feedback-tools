#version 150
in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;
uniform float u_r_base;
uniform float u_sensitivity;
uniform int u_spatial_mode; // 0=off, 1=radial, 2=edge
uniform float u_dry_wet;
uniform vec2 u_texel_size;   // 1/hardware size
uniform vec2 u_uv_scale;     // Width/HardwareWidth

vec4 sampleContent(vec2 uv) {
    vec2 lo = 0.5 * u_texel_size;
    vec2 hi = max(u_uv_scale - 0.5 * u_texel_size, lo);
    return texture(u_input, clamp(uv * u_uv_scale, lo, hi));
}

// Sobel edge magnitude
float sobel_magnitude(vec2 uv) {
    vec2 ct = u_texel_size / max(u_uv_scale, vec2(1e-5));
    float tl = dot(sampleContent(uv + vec2(-1.0, -1.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float tc = dot(sampleContent(uv + vec2( 0.0, -1.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float tr = dot(sampleContent(uv + vec2( 1.0, -1.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float ml = dot(sampleContent(uv + vec2(-1.0,  0.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float mr = dot(sampleContent(uv + vec2( 1.0,  0.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float bl = dot(sampleContent(uv + vec2(-1.0,  1.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float bc = dot(sampleContent(uv + vec2( 0.0,  1.0) * ct).rgb, vec3(0.299, 0.587, 0.114));
    float br = dot(sampleContent(uv + vec2( 1.0,  1.0) * ct).rgb, vec3(0.299, 0.587, 0.114));

    float gx = -tl - 2.0 * ml - bl + tr + 2.0 * mr + br;
    float gy = -tl - 2.0 * tc - tr + bl + 2.0 * bc + br;

    return length(vec2(gx, gy));
}

void main() {
    // Clamp input into [0, 1] domain of the logistic map so out-of-range HDR/cubic values
    // cannot escape to -Inf / NaN across feedback iterations.
    vec4 original = clamp(sampleContent(v_uv), 0.0, 1.0);

    float r = u_r_base;
    if (u_spatial_mode == 1) {
        float dist = length(v_uv - 0.5) * 2.0;
        r += dist * u_sensitivity * (4.0 - u_r_base);
    } else if (u_spatial_mode == 2) {
        float edge = sobel_magnitude(v_uv);
        r += edge * u_sensitivity * (4.0 - u_r_base);
    }
    r = clamp(r, 0.0, 4.0);

    vec4 mapped;
    mapped.r = r * original.r * (1.0 - original.r);
    mapped.g = r * original.g * (1.0 - original.g);
    mapped.b = r * original.b * (1.0 - original.b);
    mapped.a = original.a;

    out_color = clamp(mix(original, mapped, clamp(u_dry_wet, 0.0, 1.0)), 0.0, 1.0);
}
