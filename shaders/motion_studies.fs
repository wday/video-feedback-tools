/*{
    "DESCRIPTION": "Motion Studies — Richter-style rhythm of simple primitives (after Hans Richter, Rhythmus 21/23). N rectangles advance and recede, slide in from the edges, scatter and pulse, or sweep as lines; overlaps paint in grey steps or invert figure and ground. One generator in place of a stack of N+2 layers. Pulse and Energy are for audio: Pulse kicks every box outward on a hit, Energy widens the motion. Warp, Move, Fuzz and Grow inputs are grouped for Control Surface macros; each rests at 0.",
    "CREDIT": "wday, after Hans Richter; box SDF after Inigo Quilez",
    "ISFVSN": "2",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        { "NAME": "mode", "LABEL": "Mode", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1, 2, 3], "LABELS": ["Advance", "Slide", "Scatter", "Lines"] },
        { "NAME": "overlap", "LABEL": "Overlap", "TYPE": "long", "DEFAULT": 1,
          "VALUES": [0, 1], "LABELS": ["Paint", "Invert"] },
        { "NAME": "count", "LABEL": "Count", "TYPE": "float", "DEFAULT": 6.0, "MIN": 1.0, "MAX": 16.0 },
        { "NAME": "tempo", "LABEL": "Tempo", "TYPE": "float", "DEFAULT": 0.25, "MIN": 0.0, "MAX": 2.0 },
        { "NAME": "phase", "LABEL": "Phase", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clock", "LABEL": "Clock", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1], "LABELS": ["Internal", "External"] },
        { "NAME": "clkRhythm", "LABEL": "Clock · Rhythm", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkFlow", "LABEL": "Clock · Flow", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkTurn", "LABEL": "Clock · Turn", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkDrift", "LABEL": "Clock · Drift", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "clkRoll", "LABEL": "Clock · Roll", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "pulse", "LABEL": "Pulse", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "energy", "LABEL": "Energy", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "spread", "LABEL": "Spread", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "boxAspect", "LABEL": "Aspect", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.2, "MAX": 5.0 },
        { "NAME": "thickness", "LABEL": "Line Width", "TYPE": "float", "DEFAULT": 0.04, "MIN": 0.002, "MAX": 0.3 },
        { "NAME": "angle", "LABEL": "Angle", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "tones", "LABEL": "Grey Steps", "TYPE": "float", "DEFAULT": 3.0, "MIN": 1.0, "MAX": 8.0 },
        { "NAME": "softness", "LABEL": "Softness", "TYPE": "float", "DEFAULT": 0.002, "MIN": 0.0, "MAX": 0.1 },
        { "NAME": "invertGround", "LABEL": "White Ground", "TYPE": "bool", "DEFAULT": false },
        { "NAME": "seed", "LABEL": "Seed", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 100.0 },
        { "NAME": "warpBend", "LABEL": "Warp · Bend", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "warpScale", "LABEL": "Warp · Scale", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "moveSpin", "LABEL": "Move · Spin", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "moveDrift", "LABEL": "Move · Drift", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "moveMirror", "LABEL": "Move · Mirror", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "fuzzJitter", "LABEL": "Fuzz · Jitter", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "fuzzTear", "LABEL": "Fuzz · Tear", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "growCount", "LABEL": "Grow · Count", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "growNest", "LABEL": "Grow · Nest", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 }
    ]
}*/

const int MAX_BOXES = 16;
const int MAX_NEST  = 4;

float hash(float n) { return fract(sin(n * 12.9898 + seed * 78.233) * 43758.5453); }
float hash2(vec2 v) { return hash(dot(v, vec2(1.0, 57.0))); }

// Guard atan(0.0, 0.0) GLSL undefined behavior at frame centre.
float safeAtan(float y, float x)
{
    return (dot(vec2(x, y), vec2(x, y)) > 1e-12) ? atan(y, x) : 0.0;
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

void main()
{
    vec2 safeRes = max(RENDERSIZE, vec2(1.0));
    float aspectRatio = safeRes.x / safeRes.y;
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(aspectRatio, 1.0);
    bool  ext   = clock == 1;
    float t     = ext ? clkRhythm : TIME * max(tempo, 0.0) + phase;
    float flow  = ext ? clkFlow   : t / 8.0;
    float turn  = ext ? clkTurn   : t * 0.25;
    float drift = ext ? clkDrift  : t / 4.0;
    float roll  = ext ? clkRoll * 16.0 : TIME * 12.0;

    float safeFuzzJitter = clamp(fuzzJitter, 0.0, 1.0);
    float safeFuzzTear   = clamp(fuzzTear, 0.0, 1.0);
    float safeWarpBend   = clamp(warpBend, 0.0, 1.0);
    float safeWarpScale  = clamp(warpScale, 0.0, 1.0);
    float safeMoveSpin   = clamp(moveSpin, 0.0, 1.0);
    float safeMoveDrift  = clamp(moveDrift, 0.0, 1.0);
    float safeMoveMirror = clamp(moveMirror, 0.0, 1.0);
    float safeGrowCount  = clamp(growCount, 0.0, 1.0);
    float safeGrowNest   = clamp(growNest, 0.0, 1.0);
    float safePulse      = clamp(pulse, 0.0, 2.0);
    float safeEnergy     = clamp(energy, 0.0, 2.0);
    float safeSpread     = clamp(spread, 0.0, 2.0);
    float safeBoxAspect  = clamp(boxAspect, 0.05, 20.0);
    float safeThickness  = clamp(thickness, 0.001, 1.0);
    float safeSoftness   = clamp(softness, 0.0, 0.5);

    float glitchStep = floor(roll);
    if (safeFuzzJitter > 0.0)
    {
        float band = floor(isf_FragNormCoord.y * 48.0);
        float r = hash2(vec2(band, glitchStep));
        if (r > 1.0 - safeFuzzJitter)
            p.x += (hash2(vec2(band + 7.0, glitchStep)) - 0.5) * 0.3 * safeFuzzJitter;
    }
    if (safeFuzzTear > 0.0)
    {
        vec2 cell = floor(isf_FragNormCoord * vec2(8.0, 6.0));
        float tearStep = floor(roll * 0.5);
        if (hash2(cell + tearStep * 13.0) > 1.0 - safeFuzzTear * 0.6)
            p += (vec2(hash2(cell + tearStep), hash2(cell.yx + tearStep)) - 0.5) * 0.5 * safeFuzzTear;
    }

    if (safeWarpBend > 0.0)
    {
        float freq = mix(1.5, 14.0, safeWarpScale);
        p += safeWarpBend * 0.12 * vec2(sin(p.y * freq + 2.0 * 6.2831853 * flow),
                                        sin(p.x * freq * 0.8 - 6.2831853 * flow));
    }

    p = rotate(p, (angle + safeMoveSpin * turn) * 6.2831853);
    p -= safeMoveDrift * 0.3 * vec2(sin(6.2831853 * drift), sin(2.0 * 6.2831853 * drift + 1.0));
    float folds = floor(safeMoveMirror * 8.0 + 0.5);
    if (folds >= 3.0)
    {
        float sector = 6.2831853 / folds;
        float a = mod(safeAtan(p.y, p.x), sector);
        a = abs(a - sector * 0.5);
        p = length(p) * vec2(cos(a), sin(a));
    }
    else if (folds >= 2.0)
        p = abs(p);
    else if (folds >= 1.0)
        p.x = abs(p.x);

    float n     = clamp(floor(mix(clamp(count, 1.0, 16.0), float(MAX_BOXES), safeGrowCount) + 0.5), 1.0, float(MAX_BOXES));
    float nests = safeGrowNest * float(MAX_NEST);
    float kick  = 1.0 + safePulse * 0.6;
    float aa    = max(safeSoftness, 1.5 / safeRes.y);

    float painted = 0.0;
    float front   = 1e9;
    float parity  = 0.0;

    for (int i = 0; i < MAX_BOXES; ++i)
    {
        float fi = float(i);
        if (fi >= n)
            break;

        float h1 = hash(fi + 1.0);
        float h2 = hash(fi + 17.0);
        float h3 = hash(fi + 43.0);
        float life = fract(t + fi / n);

        vec2 centre = (vec2(h1, h2) - 0.5) * safeSpread * vec2(aspectRatio, 1.0);
        vec2 hs;

        if (mode == 0)
        {
            float s = mix(0.02, 0.35 + 0.6 * safeEnergy, life) * kick;
            hs = vec2(s * safeBoxAspect, s);
        }
        else if (mode == 1)
        {
            bool vertical = mod(fi, 2.0) < 1.0;
            float travel = (life * 2.0 - 1.0) * (0.6 + 0.6 * safeEnergy);
            float w = (0.03 + 0.12 * h3) * kick;
            if (vertical) { centre = vec2(travel * aspectRatio, centre.y); hs = vec2(w, 1.0); }
            else          { centre = vec2(centre.x, travel);               hs = vec2(aspectRatio, w); }
        }
        else if (mode == 2)
        {
            centre = (vec2(h1, h2) - 0.5) * (0.4 + 0.6 * safeSpread) * vec2(aspectRatio, 1.0);
            float s = (0.05 + 0.2 * h3) * (0.6 + 0.8 * safeEnergy * (0.5 + 0.5 * sin(6.2831853 * life))) * kick;
            hs = vec2(s * safeBoxAspect, s);
        }
        else
        {
            bool vertical = h3 > 0.5;
            float pos = (fract(life + h1) * 2.0 - 1.0) * 0.5;
            float w = safeThickness * kick * (0.5 + safeEnergy);
            if (vertical) { centre = vec2(pos * aspectRatio, 0.0); hs = vec2(w, 1.0); }
            else          { centre = vec2(0.0, pos);               hs = vec2(aspectRatio, w); }
        }

        float cover = 1.0 - smoothstep(-aa, aa, sdBox(p - centre, hs));

        float rings = 0.0;
        float inset = 0.18 * min(hs.x, hs.y);
        for (int k = 1; k <= MAX_NEST; ++k)
        {
            float fk = float(k);
            float weight = clamp(nests - fk + 1.0, 0.0, 1.0);
            vec2 inner = hs - fk * inset;
            if (weight <= 0.0 || min(inner.x, inner.y) <= 0.0)
                break;
            rings += weight * (1.0 - smoothstep(-aa, aa, sdBox(p - centre, inner)));
        }
        float bandLit = 1.0 - abs(mod(rings + 1.0, 2.0) - 1.0);

        float steps = clamp(floor(tones + 0.5), 1.0, 16.0);
        float grey = steps <= 1.0 ? 1.0 : floor(h2 * steps) / (steps - 1.0);
        grey = mix(0.25, 1.0, grey);

        float area = hs.x * hs.y;
        if (area < front)
        {
            painted = mix(painted, grey * bandLit, cover);
            if (cover > 0.5)
                front = area;
        }
        parity += cover + rings;
    }

    float v = (overlap == 0) ? painted : abs(mod(parity + 1.0, 2.0) - 1.0);
    if (invertGround)
        v = 1.0 - v;

    gl_FragColor = vec4(vec3(clamp(v, 0.0, 1.0)), 1.0);
}
