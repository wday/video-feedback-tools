/*{
  "DESCRIPTION": "Euler Soup — stable-fluid + dye soup, or raw Eulerian field. SOUP mode (default): a persistent velocity field (self-advecting, vorticity confinement, viscosity, image-driven turbulence) carries the input's RGB colour as dye — watery diffusion you can steer and grade. FIELD mode: original velocity/density solver (RG=velocity, B=curl, A=density) for Channel Displace / flow-lagrange. Note: allocates 4 full-res persistent RGBA32F buffers (~133 MB at 1080p, ~531 MB at 4K).",
  "CREDIT": "wday; stable fluids after Jos Stam, vorticity confinement after Fedkiw, Stam & Jensen",
  "ISFVSN": "2",
  "CATEGORIES": ["FX", "Flow"],
  "INPUTS": [
    { "NAME": "inputImage", "TYPE": "image", "LABEL": "Input" },
    { "NAME": "mode", "TYPE": "long", "LABEL": "Mode", "DEFAULT": 0, "VALUES": [0, 1], "LABELS": ["Soup", "Field"] },

    { "NAME": "flowAngle",   "TYPE": "float", "LABEL": "Flow Angle",   "DEFAULT": 0.0,  "MIN": 0.0, "MAX": 1.0 },
    { "NAME": "flowSpeed",   "TYPE": "float", "LABEL": "Flow Speed",   "DEFAULT": 0.0,  "MIN": 0.0, "MAX": 1.0 },
    { "NAME": "flowScale",   "TYPE": "float", "LABEL": "Flow Scale",   "DEFAULT": 0.05, "MIN": 0.0, "MAX": 0.2 },
    { "NAME": "curlStrength","TYPE": "float", "LABEL": "Curl / Vorticity", "DEFAULT": 0.6, "MIN": 0.0, "MAX": 3.0 },
    { "NAME": "stir",        "TYPE": "float", "LABEL": "Turbulence",   "DEFAULT": 0.6,  "MIN": 0.0, "MAX": 3.0 },
    { "NAME": "churn",       "TYPE": "float", "LABEL": "Churn",        "DEFAULT": 0.0,  "MIN": 0.0, "MAX": 2.0 },
    { "NAME": "seed",        "TYPE": "float", "LABEL": "Seed",         "DEFAULT": 0.0,  "MIN": 0.0, "MAX": 1.0 },
    { "NAME": "reset",       "TYPE": "event", "LABEL": "Reset" },
    { "NAME": "grain",       "TYPE": "float", "LABEL": "Fine Grain",   "DEFAULT": 0.0,  "MIN": -1.0, "MAX": 1.0 },
    { "NAME": "viscosity",   "TYPE": "float", "LABEL": "Viscosity",    "DEFAULT": 0.12, "MIN": 0.0, "MAX": 1.0 },
    { "NAME": "dt",          "TYPE": "float", "LABEL": "Sim Rate",     "DEFAULT": 0.5,  "MIN": 0.01,"MAX": 2.0 },

    { "NAME": "diffusion",   "TYPE": "float", "LABEL": "Diffusion",    "DEFAULT": 0.1,  "MIN": 0.0, "MAX": 1.0 },
    { "NAME": "decayRate",   "TYPE": "float", "LABEL": "Persistence",  "DEFAULT": 0.98, "MIN": 0.8, "MAX": 1.0 },
    { "NAME": "inputMix",    "TYPE": "float", "LABEL": "Input Mix",    "DEFAULT": 0.15, "MIN": 0.0, "MAX": 1.0 },

    { "NAME": "hueShift",    "TYPE": "float", "LABEL": "Hue Shift",    "DEFAULT": 0.0,  "MIN": 0.0, "MAX": 1.0 },
    { "NAME": "saturation",  "TYPE": "float", "LABEL": "Saturation",   "DEFAULT": 1.0,  "MIN": 0.0, "MAX": 2.0 },
    { "NAME": "gain",        "TYPE": "float", "LABEL": "Gain",         "DEFAULT": 1.0,  "MIN": 0.0, "MAX": 2.0 },
    { "NAME": "tint",        "TYPE": "color", "LABEL": "Tint",         "DEFAULT": [1.0, 1.0, 1.0, 1.0] },

    { "NAME": "boundaryMode","TYPE": "long",  "LABEL": "Boundary", "DEFAULT": 0, "VALUES": [0, 1, 2], "LABELS": ["Wrap", "Reflect", "Absorb"] }
  ],
  "PASSES": [
    { "TARGET": "velB", "PERSISTENT": true, "FLOAT": true, "DESCRIPTION": "Velocity update: reads velA → velB" },
    { "TARGET": "velA", "PERSISTENT": true, "FLOAT": true, "DESCRIPTION": "Velocity viscosity/advect: reads velB → velA" },
    { "TARGET": "dyeB", "PERSISTENT": true, "FLOAT": true, "DESCRIPTION": "Advect dye through velocity: reads dyeA + velA → dyeB" },
    { "TARGET": "dyeA", "PERSISTENT": true, "FLOAT": true, "DESCRIPTION": "Dye diffusion: reads dyeB → dyeA" },
    { "DESCRIPTION": "Output — colour-grade dye (Soup) or raw field (Field)" }
  ]
}*/

// -----------------------------------------------------------------------
// Flow Euler
//
// Passes: P0 velA→velB, P1 velB→velA, P2 dyeA→velA-advected→dyeB,
//   P3 dyeB→dyeA, P4 output. After a frame velA & dyeA hold current state.
// -----------------------------------------------------------------------

// Portable IEEE-754 finite sanitizer & clamp (works in GLSL 1.20+, 1.50+, and WebGL ESSL 1.00).
// Any NaN fails all three ordered comparisons and resets to 0.0; ±Inf clamps to [lo, hi].
float sanitizeScalar(float x, float lo, float hi) {
    if (x >= lo && x <= hi) return x;
    if (x > hi) return hi;
    if (x < lo) return lo;
    return 0.0;
}

vec4 sanitizeVel(vec4 v) {
    return vec4(
        sanitizeScalar(v.r, -3.0, 3.0),
        sanitizeScalar(v.g, -3.0, 3.0),
        sanitizeScalar(v.b, -6.0, 6.0),
        sanitizeScalar(v.a, 0.0, 2.0)
    );
}

vec4 sanitizeDye(vec4 c) {
    return vec4(
        sanitizeScalar(c.r, 0.0, 4.0),
        sanitizeScalar(c.g, 0.0, 4.0),
        sanitizeScalar(c.b, 0.0, 4.0),
        sanitizeScalar(c.a, 0.0, 1.0)
    );
}

bool applyBoundary(inout vec2 uv, bool zeroOutside) {
    vec2 safeRes = max(RENDERSIZE, vec2(1.0));
    vec2 h = min(0.5 / safeRes, vec2(0.5));
    if (boundaryMode == 0) {
        uv = fract(uv);
    } else if (boundaryMode == 1) {
        uv = clamp(1.0 - abs(mod(uv, 2.0) - 1.0), h, max(1.0 - h, h));
    } else {
        if (zeroOutside && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0))
            return false;
        uv = clamp(uv, h, max(1.0 - h, h));
    }
    return true;
}

// IMG_NORM_PIXEL is a macro — needs a literal sampler name, so one helper each.
vec4 sampleVelA(vec2 uv) { if (!applyBoundary(uv, true)) return vec4(0.0); return sanitizeVel(IMG_NORM_PIXEL(velA, uv)); }
vec4 sampleVelB(vec2 uv) { if (!applyBoundary(uv, true)) return vec4(0.0); return sanitizeVel(IMG_NORM_PIXEL(velB, uv)); }
vec4 sampleDyeA(vec2 uv) { applyBoundary(uv, false); return sanitizeDye(IMG_NORM_PIXEL(dyeA, uv)); }
vec4 sampleDyeB(vec2 uv) { applyBoundary(uv, false); return sanitizeDye(IMG_NORM_PIXEL(dyeB, uv)); }

vec2 backtrace(vec2 uv, vec2 drift, vec2 scale) {
    float safeChurn = clamp(churn, 0.0, 2.0);
    int n = 1 + int(min(safeChurn, 1.0) * 5.0 + 0.5);
    float h = 1.0 / float(n);
    for (int i = 0; i < 6; i++) {
        if (i >= n) break;
        uv -= (sampleVelA(uv).rg + drift) * scale * h;
    }
    return uv;
}

vec2 hash22(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

float luma(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

vec3 hsv2rgb(vec3 c) {
    vec4 K = vec4(1.0, 2.0 / 3.0, 1.0 / 3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}

vec3 rgb2hsv(vec3 c) {
    vec4 K = vec4(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
    vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
    vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    float d = q.x - min(q.w, q.y);
    // 1.0e-4 avoids underflowing to 0.0 in mediump float16 (preventing 0/0 = NaN on black).
    float e = 1.0e-4;
    return vec3(abs(q.z + (q.w - q.y) / (6.0 * d + e)), d / (q.x + e), q.x);
}

void main() {
    vec2 uv = isf_FragNormCoord;
    vec2 safeRes = max(RENDERSIZE, vec2(1.0));
    vec2 px = 1.0 / safeRes;
    vec2 dx = vec2(px.x, 0.0);
    vec2 dy = vec2(0.0, px.y);
    vec2 aspect = vec2(safeRes.y / safeRes.x, 1.0);

    float safeVisc = clamp(viscosity, 0.0, 1.0);
    float safeDt = clamp(dt, 0.0, 2.0);
    float safeCurl = clamp(curlStrength, 0.0, 3.0);
    float safeStir = clamp(stir, 0.0, 3.0);
    float safeDecay = clamp(decayRate, 0.0, 1.0);
    float safeMix = clamp(inputMix, 0.0, 1.0);
    float safeDiff = clamp(diffusion, 0.0, 1.0);
    float safeScale = clamp(flowScale, 0.0, 0.5);
    float safeSpeed = clamp(flowSpeed, 0.0, 2.0);
    float safeGrain = clamp(grain, -1.0, 1.0);
    float safeSeed = clamp(seed, 0.0, 1.0);

    // Deterministically initialize persistent buffers on frame 0 as well as explicit Reset.
    if (reset || FRAMEINDEX == 0) {
        if (PASSINDEX <= 1) {
            gl_FragColor = vec4(0.0);
            return;
        }
        if (PASSINDEX == 2 || PASSINDEX == 3) {
            vec3 initRgb = sanitizeDye(IMG_NORM_PIXEL(inputImage, uv)).rgb;
            gl_FragColor = vec4(clamp(initRgb, 0.0, 1.0), 1.0);
            return;
        }
    }

    // ==================================================================
    // SOUP MODE — stable-fluid + dye
    // ==================================================================
    if (mode == 0) {

        if (PASSINDEX == 0) {
            vec4 vR = sampleVelA(uv + dx);
            vec4 vL = sampleVelA(uv - dx);
            vec4 vU = sampleVelA(uv + dy);
            vec4 vD = sampleVelA(uv - dy);

            vec2 v = sampleVelA(backtrace(uv, vec2(0.0), safeScale * aspect)).rg;
            float curl = clamp(((vR.g - vL.g) - (vU.r - vD.r)) * 0.5, -6.0, 6.0);

            vec2 curlForce = vec2(0.0);
            if (safeCurl > 0.0) {
                vec2 cg = vec2(abs(vR.b) - abs(vL.b), abs(vU.b) - abs(vD.b));
                float l = length(cg);
                if (l > 1e-5) {
                    cg /= l;
                    curlForce = vec2(cg.y, -cg.x) * curl * safeCurl;
                }
            }

            vec3 dR = sampleDyeA(uv + dx).rgb;
            vec3 dL = sampleDyeA(uv - dx).rgb;
            vec3 dU = sampleDyeA(uv + dy).rgb;
            vec3 dD = sampleDyeA(uv - dy).rgb;
            vec2 g = vec2(luma(dR) - luma(dL), luma(dU) - luma(dD)) * 0.5;
            vec2 stirForce = vec2(-g.y, g.x) * safeStir;

            float over = clamp(churn - 1.0, 0.0, 1.0);
            v += (curlForce * (1.0 + over) + stirForce) * safeDt;

            if (safeSeed > 0.0)
                v += (hash22(gl_FragCoord.xy + float(FRAMEINDEX) * vec2(37.0, 17.0)) * 2.0 - 1.0) * safeSeed;

            v *= mix(0.985, 0.995, over);
            v = clamp(v, -3.0, 3.0);

            gl_FragColor = sanitizeVel(vec4(v, curl, 1.0));

        } else if (PASSINDEX == 1) {
            vec4 c = sampleVelB(uv);
            vec4 R = sampleVelB(uv + dx), L = sampleVelB(uv - dx);
            vec4 U = sampleVelB(uv + dy), D = sampleVelB(uv - dy);
            vec2 lap = (R.rg + L.rg + U.rg + D.rg) * 0.25 - c.rg;
            vec2 v = c.rg + lap * safeVisc;

            if (safeGrain != 0.0) {
                vec2 diag = sampleVelB(uv + dx + dy).rg + sampleVelB(uv - dx + dy).rg
                          + sampleVelB(uv + dx - dy).rg + sampleVelB(uv - dx - dy).rg;
                vec2 N = (4.0 * c.rg - 2.0 * (R.rg + L.rg + U.rg + D.rg) + diag) / 16.0;
                float m = 1.0 - 2.0 * safeVisc;
                float g = safeGrain > 0.0 ? safeGrain * 0.3 : max(safeGrain, -abs(m));
                v += N * g * (m < 0.0 ? -1.0 : 1.0);
            }
            gl_FragColor = sanitizeVel(vec4(clamp(v, -3.0, 3.0), c.b, 1.0));

        } else if (PASSINDEX == 2) {
            float theta = flowAngle * 6.28318530718;
            vec2 global = vec2(cos(theta), sin(theta)) * safeSpeed;

            vec2 srcUV = backtrace(uv, global, safeScale * aspect);
            vec3 col = sampleDyeA(srcUV).rgb * safeDecay;

            vec3 inp = sanitizeDye(IMG_NORM_PIXEL(inputImage, uv)).rgb;
            col = mix(col, inp, safeMix);

            gl_FragColor = sanitizeDye(vec4(col, 1.0));

        } else if (PASSINDEX == 3) {
            vec4 c = sampleDyeB(uv);
            vec4 blur = (sampleDyeB(uv + dx) + sampleDyeB(uv - dx)
                       + sampleDyeB(uv + dy) + sampleDyeB(uv - dy)) * 0.25;
            gl_FragColor = sanitizeDye(mix(c, blur, safeDiff));

        } else {
            vec3 c = sampleDyeA(uv).rgb;
            vec3 hsv = rgb2hsv(c);
            hsv.x = fract(hsv.x + hueShift);
            hsv.y = clamp(hsv.y * clamp(saturation, 0.0, 4.0), 0.0, 1.0);
            c = hsv2rgb(hsv);
            c *= clamp(gain, 0.0, 4.0) * clamp(tint.rgb, 0.0, 2.0);
            gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
        }

    // ==================================================================
    // FIELD MODE — original Eulerian solver (velA/velB), dye pass-through
    // ==================================================================
    } else {

        if (PASSINDEX == 0) {
            vec4 s = sampleVelA(uv);
            vec4 input_field = sanitizeVel(IMG_NORM_PIXEL(inputImage, uv));
            s.rg = mix(s.rg, input_field.rg, safeMix);
            s.a  = mix(s.a,  input_field.a,  safeMix);

            vec4 sR = sampleVelA(uv + dx);
            vec4 sL = sampleVelA(uv - dx);
            vec4 sU = sampleVelA(uv + dy);
            vec4 sD = sampleVelA(uv - dy);

            vec2 pressureGrad = vec2(sR.a - sL.a, sU.a - sD.a) * 0.5;
            float curl = clamp(((sR.g - sL.g) - (sU.r - sD.r)) * 0.5, -6.0, 6.0);

            vec2 curlForce = vec2(0.0);
            if (safeCurl > 0.0) {
                vec2 curlGrad = vec2(abs(sR.b) - abs(sL.b), abs(sU.b) - abs(sD.b));
                float curlGradLen = length(curlGrad);
                if (curlGradLen > 1e-5) {
                    curlGrad /= curlGradLen;
                    curlForce = vec2(curlGrad.y, -curlGrad.x) * curl * safeCurl;
                }
            }

            // Cap explicit 5-point Laplacian diffusion factor at 0.5 so viscosity * dt > 0.5
            // cannot invert/amplify the Nyquist checkerboard mode into Inf/NaN blowup.
            vec2 laplacian = (sR.rg + sL.rg + sU.rg + sD.rg) * 0.25 - s.rg;
            float diffRate = min(safeVisc * safeDt, 0.5);
            s.rg += (-pressureGrad + curlForce) * safeDt + laplacian * diffRate;
            s.rg = clamp(s.rg, -3.0, 3.0);
            s.b = curl;
            s.a = clamp(s.a, 0.0, 2.0);
            gl_FragColor = sanitizeVel(s);

        } else if (PASSINDEX == 1) {
            vec4 s = sampleVelB(uv);
            vec4 advected = sampleVelB(uv - s.rg * safeDt * 0.01 * aspect);
            advected.rg *= safeDecay;
            advected.a  *= safeDecay;
            gl_FragColor = sanitizeVel(advected);

        } else if (PASSINDEX == 2) {
            gl_FragColor = sampleDyeA(uv);
        } else if (PASSINDEX == 3) {
            gl_FragColor = sampleDyeB(uv);

        } else {
            gl_FragColor = sampleVelA(uv);
        }
    }
}
