/*{
    "ISFVSN": "2",
    "DESCRIPTION": "Reactive layered Voronoi — 3-layer multi-scale Voronoi with animated seeds, edge glow, spatial warp, and HSV coloring. Designed as a control surface for external audio reactivity.",
    "CREDIT": "wday | Hash functions: Dave Hoskins | Voronoi: Worley/Quilez | HSV: Sam Hocevar",
    "CATEGORIES": [
        "Fx",
        "Generator"
    ],
    "INPUTS": [
        {
            "NAME": "density",
            "LABEL": "Density",
            "TYPE": "float",
            "MIN": 2.0,
            "MAX": 30.0,
            "DEFAULT": 8.0
        },
        {
            "NAME": "layerSpread",
            "LABEL": "Layer Spread",
            "TYPE": "float",
            "MIN": 1.5,
            "MAX": 4.0,
            "DEFAULT": 2.0
        },
        {
            "NAME": "layerMix",
            "LABEL": "Layer Mix",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.5
        },
        {
            "NAME": "driftSpeed",
            "LABEL": "Drift Speed",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 3.0,
            "DEFAULT": 0.5
        },
        {
            "NAME": "driftChaos",
            "LABEL": "Drift Chaos",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.3
        },
        {
            "NAME": "edgeWidth",
            "LABEL": "Edge Width",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 0.15,
            "DEFAULT": 0.04
        },
        {
            "NAME": "edgeGlow",
            "LABEL": "Edge Glow",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.4
        },
        {
            "NAME": "warp",
            "LABEL": "Warp",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.0
        },
        {
            "NAME": "colorShift",
            "LABEL": "Color Shift",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.0
        },
        {
            "NAME": "colorSat",
            "LABEL": "Color Sat",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.7
        },
        {
            "NAME": "brightness",
            "LABEL": "Brightness",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 2.0,
            "DEFAULT": 1.0
        },
        {
            "NAME": "contrast",
            "LABEL": "Contrast",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 2.0,
            "DEFAULT": 1.0
        },
        {
            "NAME": "tint",
            "LABEL": "Tint",
            "TYPE": "color",
            "DEFAULT": [1.0, 1.0, 1.0, 1.0]
        },
        {
            "NAME": "inputImage",
            "TYPE": "image"
        },
        {
            "NAME": "blendAmount",
            "LABEL": "Image Blend",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.0
        },
        {
            "NAME": "imageInfluence",
            "LABEL": "Image Influence",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.0
        },
        {
            "NAME": "kernelRadius",
            "LABEL": "NC Kernel",
            "TYPE": "float",
            "MIN": 0.01,
            "MAX": 0.5,
            "DEFAULT": 0.1
        },
        {
            "NAME": "certContrast",
            "LABEL": "Cert Contrast",
            "TYPE": "float",
            "MIN": 0.1,
            "MAX": 5.0,
            "DEFAULT": 1.0
        },
        {
            "NAME": "certBrightness",
            "LABEL": "Cert Brightness",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.6
        }
    ]
}*/


// --- Hash functions (Dave Hoskins, no sine) ---
// Hash without Sine, https://www.shadertoy.com/view/4djSRW
// Copyright (c) 2014 David Hoskins. MIT License: see LICENSING.md.

float hash1(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec2 hash2(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}


// --- Smooth value noise for spatial warp ---

vec2 valueNoise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);

    vec2 a = hash2(i) - 0.5;
    vec2 b = hash2(i + vec2(1.0, 0.0)) - 0.5;
    vec2 c = hash2(i + vec2(0.0, 1.0)) - 0.5;
    vec2 d = hash2(i + vec2(1.0, 1.0)) - 0.5;

    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}


// --- HSV to RGB ---

vec3 hsv2rgb(vec3 c) {
    vec4 K = vec4(1.0, 2.0 / 3.0, 1.0 / 3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}


// --- NC output: smooth local certainty (set by voronoiLayer) ---
float ncLocalCertainty = 0.0;

// --- Image certainty: luminance as importance ---

float imageCertainty(vec2 seedUV) {
    vec4 col = IMG_NORM_PIXEL(inputImage, clamp(seedUV, 0.0, 1.0));
    return clamp(dot(col.rgb, vec3(0.299, 0.587, 0.114)), 0.0, 1.0);
}

float imageCertaintyBlur(vec2 uv, float r) {
    float s = imageCertainty(uv);
    s += imageCertainty(uv + vec2(r, 0.0));
    s += imageCertainty(uv - vec2(r, 0.0));
    s += imageCertainty(uv + vec2(0.0, r));
    s += imageCertainty(uv - vec2(0.0, r));
    return s / 5.0;
}


// --- Voronoi for a single layer ---
// Returns vec4(F1, F2, cellID.x, cellID.y)

vec4 voronoiLayer(vec2 uv, float scale, float animTime, float aspect) {
    float safeInfluence = clamp(imageInfluence, 0.0, 1.0);
    bool useImage = (safeInfluence > 0.001);
    float safeCertContrast = clamp(certContrast, 0.1, 5.0);
    float safeChaos = clamp(driftChaos, 0.0, 1.0);

    float densityMult = 1.0;
    if (useImage) {
        vec2 fragNormUV = vec2(uv.x / aspect, uv.y);
        float localBright = imageCertaintyBlur(fragNormUV, 0.012);
        densityMult = mix(1.0, mix(1.8, 0.5, localBright), safeInfluence);
    }
    float modScale = max(scale * densityMult, 1e-4);

    vec2 center = vec2(aspect, 1.0) * 0.5;
    vec2 p = (uv - center) * modScale;
    vec2 cell = floor(p);
    vec2 localP = fract(p);

    float f1 = 10.0;
    float f2 = 10.0;
    vec2 nearestCell = vec2(0.0);

    float certWeightedSum = 0.0;
    float certWeightSum = 0.0;

    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            vec2 neighbor = vec2(float(i), float(j));
            vec2 cellPos = cell + neighbor;

            vec2 seedHash = hash2(cellPos);
            vec2 seedBase = seedHash * 0.8 + 0.1;

            float cert = 0.0;
            if (useImage) {
                vec2 seedWorldUV = (cellPos + seedBase) / modScale + center;
                vec2 seedNormUV = vec2(seedWorldUV.x / aspect, seedWorldUV.y);
                float rawCert = imageCertainty(seedNormUV);
                // Guard pow(0.0, y) against log2(0) NaN on strict drivers.
                cert = (rawCert > 1e-6) ? pow(rawCert, safeCertContrast) : 0.0;

                vec2 point0 = neighbor + seedBase;
                float dist0 = length(point0 - localP);
                float kr = max(clamp(kernelRadius, 0.01, 0.5) * modScale, 0.5);
                float ncWeight = exp(-0.5 * (dist0 * dist0) / (kr * kr));
                certWeightedSum += cert * ncWeight;
                certWeightSum += ncWeight;
            }

            float angle = 6.2832 * seedHash.x + animTime * (0.3 + seedHash.y * 0.7);
            vec2 circularDrift = 0.35 * vec2(cos(angle), sin(angle));

            float phase = floor(animTime * 0.3);
            float blend = fract(animTime * 0.3);
            blend = blend * blend * (3.0 - 2.0 * blend);
            vec2 rA = hash2(cellPos + vec2(phase * 17.3, phase * 7.1)) - 0.5;
            vec2 rB = hash2(cellPos + vec2((phase + 1.0) * 17.3, (phase + 1.0) * 7.1)) - 0.5;
            vec2 chaoticDrift = mix(rA, rB, blend) * 0.7;

            float driftScale = 1.0 - cert * 0.8 * safeInfluence;
            vec2 drift = mix(circularDrift, chaoticDrift, safeChaos) * driftScale;
            vec2 point = neighbor + seedBase + drift;

            float dist = length(point - localP);

            if (dist < f1) {
                f2 = f1;
                f1 = dist;
                nearestCell = cellPos;
            } else if (dist < f2) {
                f2 = dist;
            }
        }
    }

    ncLocalCertainty = (useImage && certWeightSum > 0.001) ? (certWeightedSum / certWeightSum) : 0.0;

    return vec4(f1, f2, nearestCell);
}


// --- Main ---

void main() {
    vec2 uv = isf_FragNormCoord;
    vec2 safeRes = max(RENDERSIZE, vec2(1.0));
    float aspect = safeRes.x / safeRes.y;
    uv.x *= aspect;

    float safeWarp = clamp(warp, 0.0, 1.0);
    if (safeWarp > 0.001) {
        vec2 warpOffset = valueNoise2(uv * 3.0 + TIME * 0.08);
        warpOffset += valueNoise2(uv * 7.0 - TIME * 0.05) * 0.5;
        uv += warpOffset * safeWarp * 0.25;
    }

    float animTime = TIME * clamp(driftSpeed, 0.0, 10.0);
    float safeDensity = clamp(density, 2.0, 30.0);
    float safeSpread = clamp(layerSpread, 1.5, 4.0);
    float safeMix = clamp(layerMix, 0.0, 1.0);
    float safeInfluence = clamp(imageInfluence, 0.0, 1.0);
    float safeSat = clamp(colorSat, 0.0, 1.0);
    float safeCertBright = clamp(certBrightness, 0.0, 1.0);
    float safeEdgeWidth = clamp(edgeWidth, 0.0, 0.5);
    float safeEdgeGlow = clamp(edgeGlow, 0.0, 1.0);
    float safeContrast = clamp(contrast, 0.0, 4.0);
    float safeBrightness = clamp(brightness, 0.0, 4.0);
    float safeBlend = clamp(blendAmount, 0.0, 1.0);

    vec3 color = vec3(0.0);
    float totalWeight = 0.0;

    for (int layer = 0; layer < 3; layer++) {
        // Explicit per-layer products avoid `pow(0.0, 0.0)` GLSL undefined behavior at layerMix=0.
        float layerWeight = (layer == 0) ? 1.0 : ((layer == 1) ? safeMix : (safeMix * safeMix));
        if (layerWeight <= 0.0) {
            continue;
        }
        float spreadFactor = (layer == 0) ? 1.0 : ((layer == 1) ? safeSpread : (safeSpread * safeSpread));
        float fl = float(layer);
        float scale = safeDensity * spreadFactor;

        vec4 vor = voronoiLayer(uv, scale, animTime + fl * 1.7, aspect);

        float edgeDist = vor.y - vor.x;

        float hue = fract(hash1(vor.zw) + colorShift + fl * 0.15);
        float cellValue = mix(0.55, ncLocalCertainty, safeCertBright * safeInfluence);
        vec3 cellRGB = hsv2rgb(vec3(hue, safeSat, cellValue));

        float edgeFactor = 1.0 - smoothstep(0.0, max(safeEdgeWidth, 0.001), edgeDist);
        float glowRange = safeEdgeWidth * (1.0 + safeEdgeGlow * 4.0);
        float glowFactor = (1.0 - smoothstep(0.0, max(glowRange, 0.001), edgeDist)) * safeEdgeGlow;
        float totalEdge = clamp(max(edgeFactor, glowFactor), 0.0, 1.0);

        float edgeBright = mix(1.0, mix(0.15, 1.0, ncLocalCertainty), safeInfluence);
        vec3 edgeRGB = hsv2rgb(vec3(hue, safeSat * 0.2, edgeBright));
        vec3 layerColor = mix(cellRGB, edgeRGB, totalEdge);

        layerColor = clamp((layerColor - 0.5) * safeContrast + 0.5, 0.0, 1.0);

        color += layerColor * layerWeight;
        totalWeight += layerWeight;
    }

    color /= max(totalWeight, 0.001);
    color *= safeBrightness;
    color *= clamp(tint.rgb, 0.0, 2.0);

    if (safeBlend > 0.001) {
        vec4 inputColor = IMG_THIS_PIXEL(inputImage);
        color = mix(color, clamp(inputColor.rgb, 0.0, 1.0), safeBlend);
    }

    gl_FragColor = vec4(clamp(color, 0.0, 1.0), clamp(tint.a, 0.0, 1.0));
}
