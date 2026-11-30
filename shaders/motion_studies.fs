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

// Richter's films are orthogonal, monochrome, and about the frame itself: squares
// that advance toward the viewer and recede, bars that wipe across, and overlaps where
// black on white turns into white on black. Each box below is one loop iteration,
// drawn back to front. In Invert mode coverage is counted and its parity decides the
// colour, so any overlap flips figure and ground the way the films do.
//
// The macro families act on the coordinates before any box is drawn, in this order:
// Fuzz tears the screen (discontinuous, stepped in time), Warp bends it smoothly,
// Move turns, drifts and mirrors the whole frame. Grow acts on the boxes themselves:
// more of them, and inset copies nested inside each. Every family input rests at 0,
// so a patch with all macros down draws exactly what it drew before the retrofit.
//
// Every motion reads a phase, and each family input scales what its phase does.
// Clock Internal makes the phases from Tempo. Clock External takes them from the
// Clock inputs, so a VDMX LFO (Link-synced or not), audio or CV can drive each one.
// Each phase loops over 0-1: a sawtooth LFO runs it forever, a sine rocks it. Speed
// itself can't be linked safely: a stateless shader can only compute TIME * tempo,
// so any change to Tempo moves everything at once.

const int MAX_BOXES = 16;
const int MAX_NEST  = 4;

float hash(float n) { return fract(sin(n * 12.9898 + seed * 78.233) * 43758.5453); }
float hash2(vec2 v) { return hash(dot(v, vec2(1.0, 57.0))); }

// Signed distance to an axis-aligned box of hs-size b centred on the origin.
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
    float aspectRatio = RENDERSIZE.x / RENDERSIZE.y;
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(aspectRatio, 1.0);
    bool  ext   = clock == 1;
    float t     = ext ? clkRhythm : TIME * tempo + phase;   // each box's life cycle
    float flow  = ext ? clkFlow   : t / 8.0;                // Warp's flow
    float turn  = ext ? clkTurn   : t * 0.25;               // Spin's angle, in turns
    float drift = ext ? clkDrift  : t / 4.0;                // Drift's place on its path
    float roll  = ext ? clkRoll * 16.0 : TIME * 12.0;       // Fuzz re-rolls when this crosses a whole number

    // Fuzz. Internally it re-rolls in real time, so it flickers even when tempo is 0;
    // externally a Roll sweep from 0 to 1 re-rolls it 16 times.
    // Jitter shoves a few horizontal bands sideways; more bands join as it rises.
    // Tear lifts blocks of the frame and drops them elsewhere.
    float glitchStep = floor(roll);
    if (fuzzJitter > 0.0)
    {
        float band = floor(isf_FragNormCoord.y * 48.0);
        float r = hash2(vec2(band, glitchStep));
        if (r > 1.0 - fuzzJitter)
            p.x += (hash2(vec2(band + 7.0, glitchStep)) - 0.5) * 0.3 * fuzzJitter;
    }
    if (fuzzTear > 0.0)
    {
        vec2 cell = floor(isf_FragNormCoord * vec2(8.0, 6.0));
        float tearStep = floor(roll * 0.5);
        if (hash2(cell + tearStep * 13.0) > 1.0 - fuzzTear * 0.6)
            p += (vec2(hash2(cell + tearStep), hash2(cell.yx + tearStep)) - 0.5) * 0.5 * fuzzTear;
    }

    // Warp: a smooth flowing bend. Scale runs from broad swells to tight ripples.
    if (warpBend > 0.0)
    {
        float freq = mix(1.5, 14.0, warpScale);
        // Whole turns of Flow, so the bend loops seamlessly when Flow wraps.
        p += warpBend * 0.12 * vec2(sin(p.y * freq + 2.0 * 6.2831853 * flow),
                                    sin(p.x * freq * 0.8 - 6.2831853 * flow));
    }

    // Move. Angle turns the whole frame: 0.125 of a turn is Rhythmus 23's diagonal.
    // Spin turns it by Turn: a quarter turn per beat internally. At Spin 1 a sawtooth on
    // Turn spins seamlessly; below 1, rock it with a sine or triangle instead.
    p = rotate(p, (angle + moveSpin * turn) * 6.2831853);
    // Drift slides the frame round a figure-eight that closes once per Drift cycle.
    p -= moveDrift * 0.3 * vec2(sin(6.2831853 * drift), sin(2.0 * 6.2831853 * drift + 1.0));
    // Mirror folds the frame: 1 = left/right, 2 = four quadrants, 3 to 8 = kaleidoscope sectors.
    float folds = floor(moveMirror * 8.0 + 0.5);
    if (folds >= 3.0)
    {
        float sector = 6.2831853 / folds;
        float a = mod(atan(p.y, p.x), sector);
        a = abs(a - sector * 0.5);
        p = length(p) * vec2(cos(a), sin(a));
    }
    else if (folds >= 2.0)
        p = abs(p);
    else if (folds >= 1.0)
        p.x = abs(p.x);

    // Grow: Count raises the box count toward the maximum; Nest adds inset copies.
    float n    = floor(mix(count, float(MAX_BOXES), growCount) + 0.5);
    float nests = growNest * float(MAX_NEST);
    float kick = 1.0 + pulse * 0.6;
    float aa   = max(softness, 1.5 / RENDERSIZE.y);

    float painted = 0.0;   // Paint: grey of the front-most box
    float front   = 1e9;   // Paint: area of the box currently in front
    float parity  = 0.0;   // Invert: number of boxes covering this pixel

    for (int i = 0; i < MAX_BOXES; ++i)
    {
        float fi = float(i);
        if (fi >= n)
            break;

        float h1 = hash(fi + 1.0);
        float h2 = hash(fi + 17.0);
        float h3 = hash(fi + 43.0);
        float life = fract(t + fi / n);          // each box's place in its cycle

        vec2 centre = (vec2(h1, h2) - 0.5) * spread * vec2(aspectRatio, 1.0);
        vec2 hs;

        if (mode == 0)
        {
            // Advance: nested squares grow from the centre toward the viewer, then
            // recede. Energy deepens the travel; Pulse throws them all forward.
            float s = mix(0.02, 0.35 + 0.6 * energy, life) * kick;
            hs = vec2(s * boxAspect, s);
        }
        else if (mode == 1)
        {
            // Slide: full-length bars wipe in from alternating edges.
            bool vertical = mod(fi, 2.0) < 1.0;
            float travel = (life * 2.0 - 1.0) * (0.6 + 0.6 * energy);
            float w = (0.03 + 0.12 * h3) * kick;
            if (vertical) { centre = vec2(travel * aspectRatio, centre.y); hs = vec2(w, 1.0); }
            else          { centre = vec2(centre.x, travel);               hs = vec2(aspectRatio, w); }
        }
        else if (mode == 2)
        {
            // Scatter: rectangles fixed in place that breathe out of phase.
            centre = (vec2(h1, h2) - 0.5) * (0.4 + 0.6 * spread) * vec2(aspectRatio, 1.0);
            float s = (0.05 + 0.2 * h3) * (0.6 + 0.8 * energy * (0.5 + 0.5 * sin(6.2831853 * life))) * kick;
            hs = vec2(s * boxAspect, s);
        }
        else
        {
            // Lines: thin rules sweeping the frame, horizontal and vertical.
            bool vertical = h3 > 0.5;
            float pos = (fract(life + h1) * 2.0 - 1.0) * 0.5;
            float w = thickness * kick * (0.5 + energy);
            if (vertical) { centre = vec2(pos * aspectRatio, 0.0); hs = vec2(w, 1.0); }
            else          { centre = vec2(0.0, pos);               hs = vec2(aspectRatio, w); }
        }

        float cover = 1.0 - smoothstep(-aa, aa, sdBox(p - centre, hs));

        // Nest: inset copies, a fixed step apart so adding one never moves the others.
        // Each fades in as Nest passes its threshold. Counting them flips the box's
        // interior in bands, so a nested box reads as concentric frames.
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
        float bandLit = 1.0 - abs(mod(rings + 1.0, 2.0) - 1.0);   // 1 on the outer band, 0 on the next

        // Grey steps, lightest in front: quantised so the palette stays Richter's.
        float steps = max(floor(tones + 0.5), 1.0);
        float grey = steps <= 1.0 ? 1.0 : floor(h2 * steps) / (steps - 1.0);
        grey = mix(0.25, 1.0, grey);

        // Paint: smaller boxes sit in front of larger ones, as Richter's advancing
        // squares do, whatever order the loop meets them in.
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

    gl_FragColor = vec4(vec3(v), 1.0);
}
