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

// Motion Studies tests each box and throws the distance away (inside or not), so
// overlaps can only be counted. Here every box stays a signed distance: negative
// inside, positive outside, and the boxes are combined into one field first. Union,
// XOR and Subtract are min/max arithmetic on that field, Melt rounds the joins
// (smooth min), and the finished field is drawn as a fill, an outline (abs(d) - w)
// or contour rings (fract(d * freq)). Warp, Move and Fuzz act on the coordinates
// before the field is built, the same order as Motion Studies.
//
// The rhythm is Richter's measured one: each box holds a place on a coarse 4x3 grid,
// then jumps to a new place and size on the beat. Snap sets how much of the beat the
// jump takes, from a glide (0) to a cut (1). Odd boxes move on the off-beat.
//
// Every motion reads a phase, and each family input scales what its phase does.
// Clock Internal makes the phases from Tempo. Clock External takes them from the
// Clock inputs, so a VDMX LFO (Link-synced or not), audio or CV can drive each one.
// Externally, one Rhythm cycle is Steps beats and the step pattern repeats each
// cycle; change Seed for a new one. Speed itself can't be linked safely: a stateless
// shader can only compute TIME * tempo, so any change to Tempo moves everything at once.

const int MAX_SHAPES = 8;

// The step pattern hashes with an explicit seed, so a glide can draw two patterns at once.
float hashS(float n, float s) { return fract(sin(n * 12.9898 + s * 78.233) * 43758.5453); }
float hash(float n) { return hashS(n, seed); }
float hash2(vec2 v) { return hash(dot(v, vec2(1.0, 57.0))); }

// Which step of the pattern beat index s is. Internally the pattern never repeats;
// externally it wraps every Steps beats, so the Rhythm cycle loops seamlessly.
float stepOf(float s)
{
    if (clock != 1)
        return s;
    float n = floor(clkSteps + 0.5);
    return mod(s, n);
}

// Smooth value noise, for Warp.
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

// Polynomial smooth min and max (Inigo Quilez). k is the fillet radius; 0 is the hard op.
float smin(float a, float b, float k)
{
    if (k < 1e-4)
        return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}
float smax(float a, float b, float k) { return -smin(-a, -b, k); }

// Box i's place and half-size at step s of its rhythm, in the pattern of seed sd.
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

// The combined field of seed sd's pattern at beat t: n boxes joined by Op, filleted by k.
float field(vec2 p, float t, float n, float k, float sd, float aspectRatio)
{
    float d  = 1e9;   // Union and XOR build this directly
    float dA = 1e9;   // Subtract: the even boxes, which add
    float dC = 1e9;   // Subtract: the odd boxes, which cut

    for (int i = 0; i < MAX_SHAPES; ++i)
    {
        float fi = float(i);
        if (fi >= n)
            break;

        float lt = t + mod(fi, 2.0) * 0.5;
        float e = smoothstep(0.0, max(1.0 - snap, 1e-3), fract(lt));
        vec2 c0, h0, c1, h1;
        stepPose(fi, stepOf(floor(lt) - 1.0), sd, aspectRatio, c0, h0);
        stepPose(fi, stepOf(floor(lt)), sd, aspectRatio, c1, h1);
        float b = sdBox(p - mix(c0, c1, e), mix(h0, h1, e)) - roundR;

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

// Box 0's place at beat t in seed sd's pattern, which the kaleidoscope aims at.
vec2 aimAt(float t, float sd, float aspectRatio)
{
    vec2 aim0, aimH0, aim1, aimH1;
    float e0 = smoothstep(0.0, max(1.0 - snap, 1e-3), fract(t));
    stepPose(0.0, stepOf(floor(t) - 1.0), sd, aspectRatio, aim0, aimH0);
    stepPose(0.0, stepOf(floor(t)), sd, aspectRatio, aim1, aimH1);
    return mix(aim0, aim1, e0);
}

// Glide. Pass 0 renders one float pixel that carries (from, to, progress, lastRhythm)
// from frame to frame, since a stateless shader can't see that Seed changed. When it
// does, the image morphs from the old pattern's field to the new one's over Glide
// beats. It blends distances rather than pixels, so boxes melt into their new shapes
// instead of cross-fading. Beats are Tempo x TIMEDELTA internally. Externally they are
// how far Clock · Rhythm moved since the last frame (either way, across the wrap) x
// Steps, so the glide keeps time with whatever drives the clock.
vec4 updateGlide()
{
    if (FRAMEINDEX == 0)
        return vec4(seed, seed, 1.0, clkRhythm);
    vec4 st = IMG_NORM_PIXEL(glideState, vec2(0.5));
    float from = st.x, to = st.y, g = st.z;

    float dBeats = TIMEDELTA * tempo;
    if (clock == 1)
    {
        float dr = clkRhythm - st.w;
        dBeats = abs(dr - floor(dr + 0.5)) * floor(clkSteps + 0.5);
    }

    // A new Seed mid-glide starts from whichever pattern dominates the blend now, at
    // the same weight, so the image jumps by at most half a morph. A dragged Seed
    // slider retargets every frame and keeps gliding towards where it lands.
    if (abs(seed - to) > 1e-4)
    {
        if (g >= 0.5)
        {
            from = to;
            g = 1.0 - g;
        }
        to = seed;
    }
    g = (glide > 1e-3) ? min(g + dBeats / glide, 1.0) : 1.0;
    return vec4(from, to, g, clkRhythm);
}

void main()
{
    if (PASSINDEX == 0)
    {
        gl_FragColor = updateGlide();
        return;
    }
    // Between glides this is Seed itself, which also keeps the image right on a host
    // that can't give the state pass float precision.
    vec4 gs = IMG_NORM_PIXEL(glideState, vec2(0.5));
    bool gliding = gs.z < 1.0;
    float seedTo = gliding ? gs.y : seed;
    float blend  = smoothstep(0.0, 1.0, gs.z);

    float aspectRatio = RENDERSIZE.x / RENDERSIZE.y;
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(aspectRatio, 1.0);
    bool  ext   = clock == 1;
    float t     = ext ? clkRhythm * floor(clkSteps + 0.5) : TIME * tempo + phase;   // in beats
    float flow  = ext ? clkFlow : t / 8.0;                  // Warp's flow
    float turn  = ext ? clkTurn : t * 0.25;                 // Spin's angle, in turns
    float zoom  = ext ? clkZoom : t / 4.0;                  // Zoom's push in and out
    float roll  = ext ? clkRoll * 16.0 : TIME * 12.0;       // Fuzz re-rolls when this crosses a whole number

    // Fuzz. Internally it re-rolls in real time, so it flickers even when tempo is 0;
    // externally a Roll sweep from 0 to 1 re-rolls it 16 times.
    // Block snaps the frame to a coarse mosaic that re-rolls a few times a second.
    // Jitter shoves a few horizontal bands sideways; more join as it rises.
    float glitchStep = floor(roll);
    if (fuzzBlock > 0.0)
    {
        float q = mix(0.005, 0.08, fuzzBlock) * (0.6 + 0.8 * hash(floor(roll / 3.0)));
        p = (floor(p / q) + 0.5) * q;
    }
    if (fuzzJitter > 0.0)
    {
        float band = floor(isf_FragNormCoord.y * 48.0);
        if (hash2(vec2(band, glitchStep)) > 1.0 - fuzzJitter)
            p.x += (hash2(vec2(band + 7.0, glitchStep)) - 0.5) * 0.3 * fuzzJitter;
    }

    // Warp: Noise pushes space around with slow flowing noise. (Melt acts later, on the joins.)
    if (warpNoise > 0.0)
    {
        float freq = mix(1.0, 8.0, warpScale);
        // The sample point circles through the noise once per Flow cycle, so it loops.
        vec2 q = p * freq + 2.0 * vec2(cos(6.2831853 * flow), sin(6.2831853 * flow));
        p += warpNoise * 0.15 * (vec2(noise(q), noise(q + 19.7)) - 0.5) * 2.0;
    }

    // Move: Spin turns the frame by Turn (a quarter turn per beat internally; at Spin 1
    // a sawtooth on Turn spins seamlessly, below 1 rock it with a sine). Zoom pushes in
    // and back out once per Zoom cycle. Mirror folds: 1 = left/right, 2 = quadrants,
    // 3 to 8 = kaleidoscope sectors.
    p = rotate(p, moveSpin * turn * 6.2831853);
    p /= 1.0 + moveZoom * 0.8 * (0.5 - 0.5 * cos(6.2831853 * zoom));
    float folds = floor(moveMirror * 8.0 + 0.5);
    if (folds >= 3.0)
    {
        // A kaleidoscope only shows one wedge of the frame, which can be empty. Aim
        // the wedge at box 0's current place so there is always something in it.
        vec2 aim = aimAt(t, seedTo, aspectRatio);
        if (gliding)
            aim = mix(aimAt(t, gs.x, aspectRatio), aim, blend);
        float sector = 6.2831853 / folds;
        float a = mod(atan(p.y, p.x), sector);
        a = abs(a - sector * 0.5) - sector * 0.25 + atan(aim.y, aim.x);
        p = length(p) * vec2(cos(a), sin(a));
    }
    else if (folds >= 2.0)
        p = abs(p);
    else if (folds >= 1.0)
        p.x = abs(p.x);

    float n = floor(mix(count, float(MAX_SHAPES), growCount) + 0.5);
    // Melt fillets Union and Subtract. XOR stays hard: smoothing it smears grey.
    float k = (op == 1) ? 0.0 : warpMelt * 0.25;

    float d = field(p, t, n, k, seedTo, aspectRatio);
    if (gliding)
    {
        // A blend of two fields can flatten out where their slopes oppose, leaving a
        // wide patch within a pixel of an edge that draws as a grey smear. Dividing by
        // the slope (per pixel, capped) turns it back into a distance for the edges.
        d = mix(field(p, t, n, k, gs.x, aspectRatio), d, blend);
        float slope = length(vec2(dFdx(d), dFdy(d))) * RENDERSIZE.y;
        d /= clamp(slope, 0.2, 1.0);
    }

    // After Warp or Melt the field is only an estimate of distance, so edges are
    // smoothed by how fast d actually changes per pixel rather than a fixed width.
    // Capped at a few pixels, or the jumps between Fuzz Block's cells would smear
    // grey. While Block is on, every pixel in a cell shares one distance, so a cell
    // whose centre sits on an edge would turn uniformly grey: cut edges hard instead.
    float px = 1.0 / RENDERSIZE.y;
    float aa = (fuzzBlock > 0.0) ? 1e-5 : clamp(fwidth(d), px, 4.0 * px);

    // Grow: Rings adds echo lines outside the figure in every shade, and packs the
    // contour rings tighter in Contours.
    float spacing = mix(0.1, 0.02, growRings);
    float echoes  = floor(growRings * 6.0 + 0.5);

    float v;
    if (shade == 0)
        v = 1.0 - smoothstep(-aa, aa, d);
    else
        v = 1.0 - smoothstep(-aa, aa, abs(d) - lineWidth);

    if (shade == 2 || echoes > 0.0)
    {
        float l = abs(fract(d / spacing + 0.5) - 0.5) * spacing;
        float la = (fuzzBlock > 0.0) ? 1e-5 : clamp(fwidth(l), px, 4.0 * px);
        float w = min(lineWidth, spacing * 0.25);   // keep dense rings from merging into grey
        float ring = 1.0 - smoothstep(w - la, w + la, l);
        float inside = (shade == 2) ? 1.0 - step(0.0, d) : 0.0;
        float outside = step(0.0, d) * (1.0 - step((echoes + 0.5) * spacing, d));
        v = max(v, ring * max(inside, outside));
    }

    if (invertGround)
        v = 1.0 - v;
    gl_FragColor = vec4(vec3(v), 1.0);
}
