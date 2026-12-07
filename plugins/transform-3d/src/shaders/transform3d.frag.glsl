#version 150
in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_input;

// --- 3D block ---
uniform float u_rot_x;      // radians, tilt about the horizontal axis
uniform float u_rot_y;      // radians, tilt about the vertical axis
uniform float u_rot_z;      // radians, RIGID spin (aspect-corrected)
uniform float u_persp;      // camera distance d, world units; large => orthographic
uniform float u_aspect;     // content width / height

// --- 2D block ---
uniform float u_scale;
uniform float u_swirl;
uniform float u_anamorph;   // radians, rotation in RAW uv space
uniform float u_translate_x;
uniform float u_translate_y;

// --- edges ---
uniform float u_edges;      // 0 soft clip | 1 mirror plane | 2 mirror tile | 3 mirror box
uniform float u_fold;       // mirror cell size, in frames

uniform vec2 u_uv_scale;    // content_size / hardware_size, per axis
uniform vec2 u_texel;       // 1/hardware_size, per axis

vec4 crWeights(float f) {
    float f2 = f * f;
    float f3 = f2 * f;
    return vec4(-0.5 * f3 +       f2 - 0.5 * f,
                 1.5 * f3 - 2.5 * f2           + 1.0,
                -1.5 * f3 + 2.0 * f2 + 0.5 * f,
                 0.5 * f3 - 0.5 * f2);
}

// 16-tap Catmull-Rom clamped to [0, 1] so negative ringing lobes cannot diverge
// downstream nonlinear stages inside RGBA16F feedback loops.
vec4 sampleCubic(vec2 uv, vec2 lo, vec2 hi) {
    vec2 texSize = max(vec2(textureSize(u_input, 0)), vec2(1.0));
    vec2 p = uv * texSize - 0.5;
    vec2 i0 = floor(p);
    vec2 f = p - i0;
    vec4 wx = crWeights(f.x);
    vec4 wy = crWeights(f.y);

    vec4 acc = vec4(0.0);
    for (int j = 0; j < 4; ++j) {
        for (int i = 0; i < 4; ++i) {
            vec2 tap = (i0 + vec2(float(i) - 1.0, float(j) - 1.0) + 0.5) / texSize;
            acc += texture(u_input, clamp(tap, lo, hi)) * wx[i] * wy[j];
        }
    }
    return clamp(acc, 0.0, 1.0);
}

vec2 foldCell(vec2 x, vec2 p) {
    vec2 sp = max(p, vec2(1e-5));
    return (sp - abs(mod(x + 0.5 * sp, 2.0 * sp) - sp)) - 0.5 * sp;
}

vec2 cellSign(vec2 x, vec2 p) {
    vec2 sp = max(p, vec2(1e-5));
    return 1.0 - 2.0 * mod(floor((x + 0.5 * sp) / sp), 2.0);
}

mat3 rotMatrix(float ax, float ay, float az) {
    float cx = cos(ax), sx = sin(ax);
    float cy = cos(ay), sy = sin(ay);
    float cz = cos(az), sz = sin(az);
    mat3 rx = mat3(1.0, 0.0, 0.0,   0.0,  cx,  sx,   0.0, -sx,  cx);
    mat3 ry = mat3( cy, 0.0, -sy,   0.0, 1.0, 0.0,    sy, 0.0,  cy);
    mat3 rz = mat3( cz,  sz, 0.0,   -sz,  cz, 0.0,   0.0, 0.0, 1.0);
    return ry * rx * rz;
}

vec2 unproject(vec2 q, mat3 r, float d, out bool ok, out float t) {
    vec3 n = r[2];
    float denom = dot(n.xy, q) + d * n.z;
    ok = abs(denom) > 1e-6;
    t = ok ? (d * n.z) / denom : 0.0;
    ok = ok && t > 0.0;
    vec3 p = vec3(t * q, d * (t - 1.0));
    return vec2(dot(r[0], p), dot(r[1], p));
}

void main() {
    int mode = int(u_edges + 0.5);
    float safe_aspect = max(u_aspect, 1e-4);
    float safe_fold = max(u_fold, 1e-4);
    vec2 safe_texel = max(u_texel, vec2(1e-6));
    mat3 r = rotMatrix(u_rot_x, u_rot_y, u_rot_z);

    vec2 q = (v_uv - 0.5) * vec2(safe_aspect, 1.0);
    vec2 sgn = vec2(1.0);

    if (mode == 3) {
        vec2 period = vec2(safe_aspect, 1.0) * safe_fold;
        sgn = cellSign(q, period);
        q = foldCell(q, period);
    }

    bool ok;
    float t;
    vec2 s = unproject(q, r, max(u_persp, 1e-3), ok, t);
    if (mode == 3) {
        s *= sgn;
    }

    if (mode == 2) {
        vec2 period = vec2(safe_aspect, 1.0) * safe_fold;
        s = foldCell(s, period) / safe_fold;
    }

    vec2 centered = s / vec2(safe_aspect, 1.0);
    centered *= u_scale;

    if (u_swirl != 0.0) {
        float rad = length(centered);
        float angle = u_swirl * rad;
        float cs = cos(angle);
        float ss = sin(angle);
        centered = vec2(centered.x * cs - centered.y * ss,
                        centered.x * ss + centered.y * cs);
    }

    float c = cos(u_anamorph);
    float sn = sin(u_anamorph);
    vec2 rotated = vec2(centered.x * c - centered.y * sn,
                        centered.x * sn + centered.y * c);

    vec2 transformed_uv = rotated + 0.5 + vec2(u_translate_x, u_translate_y);

    float tex_h = max(float(textureSize(u_input, 0).y), 1.0);
    float content_h = max(tex_h * u_uv_scale.y, 1.0);
    float lim = max(sqrt(content_h / 32.0), 1e-4);
    float horizon = 1.0 - smoothstep(lim, 3.0 * lim, t);
    float inBounds = ok ? horizon : 0.0;

    vec2 lo = 0.5 * safe_texel;
    vec2 hi = max(u_uv_scale - 0.5 * safe_texel, lo);

    if (mode >= 1) {
        float period_frames = (mode == 1) ? safe_fold : 1.0;
        vec2 span = max((u_uv_scale - safe_texel) * period_frames, vec2(1e-5));
        vec2 y = mod(transformed_uv * u_uv_scale - lo, 2.0 * span);
        vec2 folded = lo + (span - abs(y - span));

        vec2 gutter = min(folded - lo, hi - folded);
        inBounds *= smoothstep(-safe_texel.x, 0.0, gutter.x)
                  * smoothstep(-safe_texel.y, 0.0, gutter.y);

        out_color = clamp(sampleCubic(clamp(folded, lo, hi), lo, hi) * inBounds, 0.0, 1.0);
        return;
    }

    float edge = 0.005;
    vec2 d = min(transformed_uv, 1.0 - transformed_uv);
    inBounds *= smoothstep(-edge, 0.0, d.x) * smoothstep(-edge, 0.0, d.y);

    vec2 sample_uv = clamp(transformed_uv * u_uv_scale, lo, hi);
    out_color = clamp(sampleCubic(sample_uv, lo, hi) * inBounds, 0.0, 1.0);
}
