/*{
  "DESCRIPTION": "Wavefolder — stateless multi-stage intensity folder. Reflects/wraps over-range pixel values back into [0,1] instead of clipping, so blown-out highlights fold into contoured color bands rather than flat white. Per-channel RGB (neutral blowout breaks into color fringes). Each stage applies x <- fold(x*Drive + Bias); Stages sets the iteration count. Shape morphs the fold curve Triangle -> Sine -> Wrap. Built to tame blowout in uncontrollable live feedback (camera-in-a-room, hot projectors) while adding fractal/harmonic structure. No buffers.",
  "CREDIT": "wday; fold curves after Buchla-style analog wavefolders",
  "ISFVSN": "2",
  "CATEGORIES": ["FX"],
  "INPUTS": [
    { "NAME": "inputImage", "TYPE": "image", "LABEL": "Input" },

    { "NAME": "drive",  "TYPE": "float", "LABEL": "Drive",  "DEFAULT": 1.8, "MIN": 1.0,  "MAX": 8.0 },
    { "NAME": "stages", "TYPE": "float", "LABEL": "Stages", "DEFAULT": 2.0, "MIN": 1.0,  "MAX": 8.0 },
    { "NAME": "shape",  "TYPE": "float", "LABEL": "Shape",  "DEFAULT": 0.0, "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "bias",   "TYPE": "float", "LABEL": "Bias",   "DEFAULT": 0.0, "MIN": -0.5, "MAX": 0.5 },
    { "NAME": "wet",    "TYPE": "float", "LABEL": "Mix",    "DEFAULT": 1.0, "MIN": 0.0,  "MAX": 1.0 }
  ]
}*/

#define PI 3.14159265358979

vec3 sanitizeColor(vec3 v) {
    return vec3(
        (v.r >= -16.0 && v.r <= 16.0) ? v.r : 0.0,
        (v.g >= -16.0 && v.g <= 16.0) ? v.g : 0.0,
        (v.b >= -16.0 && v.b <= 16.0) ? v.b : 0.0
    );
}

vec3 foldTri(vec3 x)  { return 1.0 - abs(mod(x, 2.0) - 1.0); }
vec3 foldSin(vec3 x)  { return 0.5 - 0.5 * cos(PI * x); }
vec3 foldWrap(vec3 x) { return fract(x); }

vec3 foldShape(vec3 x, float s) {
    vec3 t  = foldTri(x);
    vec3 si = foldSin(x);
    vec3 w  = foldWrap(x);
    if (s < 0.5) return mix(t, si, s * 2.0);
    return mix(si, w, (s - 0.5) * 2.0);
}

void main() {
    vec4 src = IMG_THIS_PIXEL(inputImage);
    vec3 dry = sanitizeColor(src.rgb);

    float safeDrive = clamp(drive, 0.0, 16.0);
    float safeBias  = clamp(bias, -2.0, 2.0);
    float safeShape = clamp(shape, 0.0, 1.0);
    float safeWet   = clamp(wet, 0.0, 1.0);
    float st = clamp(stages, 0.0, 8.0);

    vec3 c = dry;
    for (int i = 0; i < 8; i++) {
        if (float(i) >= st) break;
        float w = clamp(st - float(i), 0.0, 1.0);
        vec3 folded = foldShape(c * safeDrive + safeBias, safeShape);
        c = mix(c, folded, w);
    }

    vec3 outc = mix(clamp(dry, 0.0, 1.0), c, safeWet);
    float safeA = (src.a >= 0.0 && src.a <= 1.0) ? src.a : clamp(src.a, 0.0, 1.0);
    gl_FragColor = vec4(clamp(outc, 0.0, 1.0), safeA);
}
