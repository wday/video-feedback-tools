/*{
    "DESCRIPTION": "SDF Rhythmus — Richter's squares as one signed distance field (after Hans Richter, Rhythmus 21). Up to 8 rectangles hold, then jump to new places on a coarse grid every beat, odd ones on the off-beat. They combine by Union, XOR or Subtract, and the combined field is drawn filled, outlined or as contour rings. A new Seed morphs in over Glide beats. Warp, Move, Fuzz and Grow inputs are grouped for Control Surface macros; each rests at 0.",
    "CREDIT": "wday, after Hans Richter; box SDF and smooth min after Inigo Quilez",
    "ISFVSN": "2",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        { "NAME": "op", "LABEL": "Op", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1, 2], "LABELS": ["Union", "XOR", "Subtract"] },
        { "NAME": "shade", "LABEL": "Shade", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1, 2], "LABELS": ["Fill", "Outline", "Contours"] },
        { "NAME": "count", "LABEL": "Count", "TYPE": "float", "DEFAULT": 5.0, "MIN": 2.0, "MAX": 8.0 },
        { "NAME": "tempo", "LABEL": "Tempo", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 4.0 },
        { "NAME": "phase", "LABEL": "Phase", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clock", "LABEL": "Clock", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1], "LABELS": ["Internal", "External"] },
        { "NAME": "clkRhythm", "LABEL": "Clock · Rhythm", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkSteps", "LABEL": "Clock · Steps", "TYPE": "float", "DEFAULT": 8.0, "MIN": 1.0, "MAX": 16.0 },
        { "NAME": "clkFlow", "LABEL": "Clock · Flow", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkTurn", "LABEL": "Clock · Turn", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkZoom", "LABEL": "Clock · Zoom", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkRoll", "LABEL": "Clock · Roll", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "snap", "LABEL": "Snap", "TYPE": "float", "DEFAULT": 0.8, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "roundR", "LABEL": "Round", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 0.2 },
        { "NAME": "lineWidth", "LABEL": "Line Width", "TYPE": "float", "DEFAULT": 0.012, "MIN": 0.002, "MAX": 0.08 },
        { "NAME": "invertGround", "LABEL": "White Ground", "TYPE": "bool", "DEFAULT": false },
        { "NAME": "seed", "LABEL": "Seed", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.0, "MAX": 100.0 },
        { "NAME": "glide", "LABEL": "Glide", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 8.0 },
        { "NAME": "warpMelt", "LABEL": "Warp · Melt", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "warpNoise", "LABEL": "Warp · Noise", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "warpScale", "LABEL": "Warp · Scale", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "moveSpin", "LABEL": "Move · Spin", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "moveMirror", "LABEL": "Move · Mirror", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "moveZoom", "LABEL": "Move · Zoom", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "fuzzBlock", "LABEL": "Fuzz · Block", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "fuzzJitter", "LABEL": "Fuzz · Jitter", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "growRings", "LABEL": "Grow · Rings", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "growCount", "LABEL": "Grow · Count", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 }
    ],
    "PASSES": [
        { "TARGET": "glideState", "PERSISTENT": true, "FLOAT": true, "WIDTH": "1", "HEIGHT": "1" },
        { }
    ]
}*/

#ifdef GL_ES
#extension GL_OES_standard_derivatives : enable
precision highp float;
#endif

const int MAX_SHAPES = 8;

float hashS(float n, float s) { return fract(sin(n * 12.9898 + s * 78.233) * 43758.5453); }
float hash(float n) { return hashS(n, seed); }
float hash2(vec2 v) { return hash(dot(v, vec2(1.0, 57.0))); }

// Guard atan(0.0, 0.0) GLSL undefined behavior at the origin.
float safeAtan(float y, float x)
{
    return (dot(vec2(x, y), vec2(x, y)) > 1e-12) ? atan(y, x) : 0.0;
}

float sanitizeUnit(float x)
{
    if (x >= 0.0 && x <= 1.0) return x;
    if (x > 1.0) return 1.0;
    return 0.0;
}

float stepOf(float s)
{
    if (clock != 1)
        return s;
    float n = max(floor(clamp(clkSteps, 1.0, 16.0) + 0.5), 1.0);
    return mod(s, n);
}

float noise(vec2 x)
{
    vec2 i = floor(x), f = fract(x);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2(1.0, 0.0)), u.x),
               mix(hash2(i + vec2(0.0, 1.0)), hash2(i + vec2(1.0, 1.0)), u.x), u.y);
}

float sdBox(vec2 p, vec2 b)
{
    vec2 d = abs(p) - b;
    return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
}

vec2 rotate(vec2 p, float a)
{
    float c = cos(a), s = sin(a);
    return vec2(c * p.x - s * p.y, s * p.x + c * p.y);
}

float smin(float a, float b, float k)
{
    if (k < 1e-4)
        return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}
float smax(float a, float b, float k) { return -smin(-a, -b, k); }

void stepPose(float fi, float s, float sd, float aspectRatio, out vec2 c, out vec2 hs)
{
    float h1 = hashS(fi * 7.1 + s * 3.7 + 1.0, sd);
    float h2 = hashS(fi * 5.3 + s * 9.1 + 2.0, sd);
    float h3 = hashS(fi * 3.9 + s * 1.3 + 3.0, sd);
    vec2 cell = floor(vec2(h1, h2) * vec2(4.0, 3.0));
    c = ((cell + 0.5) / vec2(4.0, 3.0) - 0.5) * vec2(aspectRatio, 1.0) * 0.85;
    float sz = 0.07 + 0.17 * h3;
    hs = vec2(sz * mix(0.5, 2.0, hashS(fi + 11.0, sd)), sz);
}

float field(vec2 p, float t, float n, float k, float sd, float aspectRatio)
{
    float d  = 1e9;
    float dA = 1e9;
    float dC = 1e9;
    float safeSnap = clamp(snap, 0.0, 1.0);
    float safeRound = clamp(roundR, 0.0, 0.2);

    for (int i = 0; i < MAX_SHAPES; ++i)
    {
        float fi = float(i);
        if (fi >= n)
            break;

        float lt = t + mod(fi, 2.0) * 0.5;
        float e = smoothstep(0.0, max(1.0 - safeSnap, 1e-3), fract(lt));
        vec2 c0, h0, c1, h1;
        stepPose(fi, stepOf(floor(lt) - 1.0), sd, aspectRatio, c0, h0);
        stepPose(fi, stepOf(floor(lt)), sd, aspectRatio, c1, h1);
        float b = sdBox(p - mix(c0, c1, e), mix(h0, h1, e)) - safeRound;

        if (op == 0)
            d = smin(d, b, k);
        else if (op == 1)
            d = (i == 0) ? b : max(min(d, b), -max(d, b));
        else if (mod(fi, 2.0) < 1.0)
            dA = smin(dA, b, k);
        else
            dC = smin(dC, b, k);
    }
    if (op == 2)
        d = smax(dA, -dC, k);
    return d;
}

vec2 aimAt(float t, float sd, float aspectRatio)
{
    vec2 aim0, aimH0, aim1, aimH1;
    float safeSnap = clamp(snap, 0.0, 1.0);
    float e0 = smoothstep(0.0, max(1.0 - safeSnap, 1e-3), fract(t));
    stepPose(0.0, stepOf(floor(t) - 1.0), sd, aspectRatio, aim0, aimH0);
    stepPose(0.0, stepOf(floor(t)), sd, aspectRatio, aim1, aimH1);
    return mix(aim0, aim1, e0);
}

vec4 updateGlide()
{
    if (FRAMEINDEX == 0)
        return vec4(seed, seed, 1.0, clkRhythm);
    vec4 st = IMG_NORM_PIXEL(glideState, vec2(0.5));
    float from = (st.x >= -1e5 && st.x <= 1e5) ? st.x : seed;
    float to   = (st.y >= -1e5 && st.y <= 1e5) ? st.y : seed;
    float g    = sanitizeUnit(st.z);
    float lastRhythm = (st.w >= -1e5 && st.w <= 1e5) ? st.w : clkRhythm;

    float dBeats = max(TIMEDELTA, 0.0) * max(tempo, 0.0);
    if (clock == 1)
    {
        float dr = clkRhythm - lastRhythm;
        dBeats = abs(dr - floor(dr + 0.5)) * max(floor(clamp(clkSteps, 1.0, 16.0) + 0.5), 1.0);
    }

    if (abs(seed - to) > 1e-4)
    {
        if (g >= 0.5)
        {
            from = to;
            g = 1.0 - g;
        }
        to = seed;
    }
    float safeGlide = clamp(glide, 0.0, 8.0);
    g = (safeGlide > 1e-3) ? min(g + dBeats / safeGlide, 1.0) : 1.0;
    return vec4(from, to, sanitizeUnit(g), clkRhythm);
}

void main()
{
    if (PASSINDEX == 0)
    {
        gl_FragColor = updateGlide();
        return;
    }

    vec4 gs = IMG_NORM_PIXEL(glideState, vec2(0.5));
    float gz = sanitizeUnit(gs.z);
    bool gliding = gz < 1.0;
    float seedFrom = (gs.x >= -1e5 && gs.x <= 1e5) ? gs.x : seed;
    float seedTo = gliding ? ((gs.y >= -1e5 && gs.y <= 1e5) ? gs.y : seed) : seed;
    float blend  = smoothstep(0.0, 1.0, gz);

    vec2 safeRes = max(RENDERSIZE, vec2(1.0));
    float aspectRatio = safeRes.x / safeRes.y;
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(aspectRatio, 1.0);
    bool  ext   = clock == 1;
    float safeSteps = max(floor(clamp(clkSteps, 1.0, 16.0) + 0.5), 1.0);
    float t     = ext ? clkRhythm * safeSteps : TIME * max(tempo, 0.0) + phase;
    float flow  = ext ? clkFlow : t / 8.0;
    float turn  = ext ? clkTurn : t * 0.25;
    float zoom  = ext ? clkZoom : t / 4.0;
    float roll  = ext ? clkRoll * 16.0 : TIME * 12.0;

    float safeFuzzBlock = clamp(fuzzBlock, 0.0, 1.0);
    float safeFuzzJitter = clamp(fuzzJitter, 0.0, 1.0);
    float safeWarpNoise = clamp(warpNoise, 0.0, 1.0);
    float safeWarpScale = clamp(warpScale, 0.0, 1.0);
    float safeWarpMelt = clamp(warpMelt, 0.0, 1.0);
    float safeMoveSpin = clamp(moveSpin, 0.0, 1.0);
    float safeMoveMirror = clamp(moveMirror, 0.0, 1.0);
    float safeMoveZoom = clamp(moveZoom, 0.0, 1.0);
    float safeGrowRings = clamp(growRings, 0.0, 1.0);
    float safeGrowCount = clamp(growCount, 0.0, 1.0);
    float safeLineWidth = clamp(lineWidth, 0.002, 0.25);

    float glitchStep = floor(roll);
    if (safeFuzzBlock > 0.0)
    {
        float q = max(mix(0.005, 0.08, safeFuzzBlock) * (0.6 + 0.8 * hash(floor(roll / 3.0))), 1e-4);
        p = (floor(p / q) + 0.5) * q;
    }
    if (safeFuzzJitter > 0.0)
    {
        float band = floor(isf_FragNormCoord.y * 48.0);
        if (hash2(vec2(band, glitchStep)) > 1.0 - safeFuzzJitter)
            p.x += (hash2(vec2(band + 7.0, glitchStep)) - 0.5) * 0.3 * safeFuzzJitter;
    }

    if (safeWarpNoise > 0.0)
    {
        float freq = mix(1.0, 8.0, safeWarpScale);
        vec2 q = p * freq + 2.0 * vec2(cos(6.2831853 * flow), sin(6.2831853 * flow));
        p += safeWarpNoise * 0.15 * (vec2(noise(q), noise(q + 19.7)) - 0.5) * 2.0;
    }

    p = rotate(p, safeMoveSpin * turn * 6.2831853);
    p /= max(1.0 + safeMoveZoom * 0.8 * (0.5 - 0.5 * cos(6.2831853 * zoom)), 0.1);
    float folds = floor(safeMoveMirror * 8.0 + 0.5);
    if (folds >= 3.0)
    {
        vec2 aim = aimAt(t, seedTo, aspectRatio);
        if (gliding)
            aim = mix(aimAt(t, seedFrom, aspectRatio), aim, blend);
        float sector = 6.2831853 / folds;
        float a = mod(safeAtan(p.y, p.x), sector);
        a = abs(a - sector * 0.5) - sector * 0.25 + safeAtan(aim.y, aim.x);
        p = length(p) * vec2(cos(a), sin(a));
    }
    else if (folds >= 2.0)
        p = abs(p);
    else if (folds >= 1.0)
        p.x = abs(p.x);

    float n = clamp(floor(mix(clamp(count, 2.0, 8.0), float(MAX_SHAPES), safeGrowCount) + 0.5), 1.0, float(MAX_SHAPES));
    float k = (op == 1) ? 0.0 : safeWarpMelt * 0.25;

    float d = field(p, t, n, k, seedTo, aspectRatio);
    if (gliding)
    {
        d = mix(field(p, t, n, k, seedFrom, aspectRatio), d, blend);
        float slope = length(vec2(dFdx(d), dFdy(d))) * safeRes.y;
        d /= clamp(slope, 0.2, 1.0);
    }

    float px = 1.0 / safeRes.y;
    float aa = (safeFuzzBlock > 0.0) ? 1e-5 : clamp(fwidth(d), px, 4.0 * px);

    float spacing = max(mix(0.1, 0.02, safeGrowRings), 1e-3);
    float echoes  = floor(safeGrowRings * 6.0 + 0.5);

    float v;
    if (shade == 0)
        v = 1.0 - smoothstep(-aa, aa, d);
    else
        v = 1.0 - smoothstep(-aa, aa, abs(d) - safeLineWidth);

    if (shade == 2 || echoes > 0.0)
    {
        float l = abs(fract(d / spacing + 0.5) - 0.5) * spacing;
        float la = (safeFuzzBlock > 0.0) ? 1e-5 : clamp(fwidth(l), px, 4.0 * px);
        float w = min(safeLineWidth, spacing * 0.25);
        float ring = 1.0 - smoothstep(w - la, w + la, l);
        float inside = (shade == 2) ? 1.0 - step(0.0, d) : 0.0;
        float outside = step(0.0, d) * (1.0 - step((echoes + 0.5) * spacing, d));
        v = max(v, ring * max(inside, outside));
    }

    if (invertGround)
        v = 1.0 - v;
    gl_FragColor = vec4(vec3(clamp(v, 0.0, 1.0)), 1.0);
}
