/*{
    "DESCRIPTION": "Diagonal Combs — after Viking Eggeling, Symphonie Diagonale (1924). Comb, harp and fan figures on a diagonal axis whose teeth are revealed and hidden in rhythm: built up tooth by tooth, occluded by a sweeping band, or alternating odd and even. Pulse pushes the reveal forward on a hit; Energy stretches the teeth.",
    "CREDIT": "wday, after Viking Eggeling; box SDF after Inigo Quilez",
    "ISFVSN": "2",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        { "NAME": "reveal", "LABEL": "Reveal", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1, 2], "LABELS": ["Build", "Occlude", "Alternate"] },
        { "NAME": "profile", "LABEL": "Profile", "TYPE": "long", "DEFAULT": 0,
          "VALUES": [0, 1, 2], "LABELS": ["Comb", "Harp", "Fan"] },
        { "NAME": "figures", "LABEL": "Figures", "TYPE": "float", "DEFAULT": 3.0, "MIN": 1.0, "MAX": 6.0 },
        { "NAME": "teeth", "LABEL": "Teeth", "TYPE": "float", "DEFAULT": 14.0, "MIN": 3.0, "MAX": 40.0 },
        { "NAME": "tempo", "LABEL": "Tempo", "TYPE": "float", "DEFAULT": 0.2, "MIN": 0.0, "MAX": 2.0 },
        { "NAME": "phase", "LABEL": "Phase", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "pulse", "LABEL": "Pulse", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "energy", "LABEL": "Energy", "TYPE": "float", "DEFAULT": 0.4, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "growth", "LABEL": "Growth", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "angle", "LABEL": "Angle", "TYPE": "float", "DEFAULT": 0.125, "MIN": 0.0, "MAX": 1.0 },
        { "NAME": "toothLength", "LABEL": "Length", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.1, "MAX": 1.5 },
        { "NAME": "toothWidth", "LABEL": "Tooth Width", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.05, "MAX": 0.9 },
        { "NAME": "mirror", "LABEL": "Mirror", "TYPE": "bool", "DEFAULT": false },
        { "NAME": "invertGround", "LABEL": "White Ground", "TYPE": "bool", "DEFAULT": false },
        { "NAME": "softness", "LABEL": "Softness", "TYPE": "float", "DEFAULT": 0.0015, "MIN": 0.0, "MAX": 0.05 },
        { "NAME": "seed", "LABEL": "Seed", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.0, "MAX": 100.0 }
    ]
}*/

const int MAX_FIGURES = 6;

float hash(float n) { return fract(sin(n * 12.9898 + seed * 78.233) * 43758.5453); }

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

float visibility(float i, float n, float life, float safePulse, float safeGrowth)
{
    if (reveal == 0)
    {
        float grown = life < 0.5 ? life * 2.0 * n + safePulse * n * 0.5 : n;
        float gone  = life < 0.5 ? 0.0 : (life - 0.5) * 2.0 * n;
        if (gone - i >= 1.0)
            return 0.0;
        float part = clamp(grown - i, 0.0, 1.0);
        return mix(step(0.001, part), part, safeGrowth);
    }
    if (reveal == 1)
    {
        float band = mix(-0.3, 1.3, life) * n;
        float halfWidth = n * (0.18 + 0.12 * safePulse);
        return step(halfWidth, abs(i + 0.5 - band));
    }
    float k = floor(life * 8.0) + step(0.5, safePulse);
    return step(0.5, mod(i + k, 2.0));
}

void main()
{
    vec2 safeRes = max(RENDERSIZE, vec2(1.0));
    float aspectRatio = safeRes.x / safeRes.y;
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(aspectRatio, 1.0);
    float axis = angle * 6.2831853;
    float aa = max(clamp(softness, 0.0, 0.5), 1.5 / safeRes.y);

    float nf = clamp(floor(figures + 0.5), 1.0, float(MAX_FIGURES));
    float nt = clamp(floor(teeth + 0.5), 1.0, 64.0);
    float safePulse = clamp(pulse, 0.0, 1.0);
    float safeEnergy = clamp(energy, 0.0, 2.0);
    float safeGrowth = clamp(growth, 0.0, 1.0);
    float safeToothLen = clamp(toothLength, 0.02, 3.0);
    float safeToothWidth = clamp(toothWidth, 0.02, 1.0);

    float t  = TIME * max(tempo, 0.0) + phase;
    float v  = 0.0;

    for (int f = 0; f < MAX_FIGURES; ++f)
    {
        float ff = float(f);
        if (ff >= nf)
            break;

        float along = (ff + 0.5) / nf - 0.5;
        float side  = (mod(ff, 2.0) < 1.0 ? -1.0 : 1.0) * (0.08 + 0.12 * hash(ff + 5.0));
        float size  = 0.35 + 0.35 * hash(ff + 11.0);
        vec2 diag = normalize(vec2(aspectRatio, 1.0));
        vec2 centre = vec2(along * 0.55 * aspectRatio, along * 0.4) + vec2(-diag.y, diag.x) * side;
        if (!mirror)
            centre -= rotate(vec2(0.0, 1.0), axis) * safeToothLen * size * 0.5;

        vec2 q = rotate(p - centre, -axis);
        float spineLen = max((0.5 + 0.3 * hash(ff + 23.0)) * aspectRatio / (0.9 + 0.45 * nf), 1e-4);
        q.x += spineLen * 0.5;
        float spacing = max(spineLen / nt, 1e-5);
        float life = fract(t + ff / nf);

        float i = floor(q.x / spacing);
        float cover = 0.0;
        if (i >= 0.0 && i < nt)
        {
            float u = (i + 0.5) / nt;
            float prof = profile == 0 ? 1.0
                       : profile == 1 ? 0.25 + 0.75 * u
                       : sin(3.14159265 * u);
            float len = safeToothLen * size * prof * (0.6 + 0.8 * safeEnergy);
            float vis = visibility(i, nt, life, safePulse, safeGrowth);
            len *= vis;

            float xc = (i + 0.5) * spacing;
            float w  = spacing * safeToothWidth * 0.5;
            float y  = mirror ? abs(q.y) : q.y;
            float d  = sdBox(vec2(q.x - xc, y - len * 0.5), vec2(w, len * 0.5));
            cover = (1.0 - smoothstep(-aa, aa, d)) * step(0.001, vis);
        }

        float reach = 0.0;
        if (reveal == 0)
            reach = life < 0.5 ? clamp(life * 2.0 + safePulse * 0.5, 0.0, 1.0) : 1.0 - (life - 0.5) * 2.0;
        else
            reach = 1.0;
        float x0 = (reveal == 0 && life >= 0.5) ? spineLen * (1.0 - reach) : 0.0;
        float x1 = (reveal == 0 && life < 0.5) ? spineLen * reach : spineLen;
        float sw = spacing * safeToothWidth * 0.35;
        float ds = sdBox(vec2(q.x - (x0 + x1) * 0.5, q.y), vec2(max(x1 - x0, 0.0) * 0.5, sw));
        cover = max(cover, (1.0 - smoothstep(-aa, aa, ds)) * step(0.0001, x1 - x0));

        v = max(v, cover);
    }

    if (invertGround)
        v = 1.0 - v;

    gl_FragColor = vec4(vec3(clamp(v, 0.0, 1.0)), 1.0);
}
