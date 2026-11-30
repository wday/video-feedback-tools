# Credits & Sources

This project builds on foundational work from the real-time graphics community.
Below are the techniques used and their origins, for anyone who wants to learn
more or trace the lineage.

--

## Thanks and Acknowledgements

- **Deftly Demolition** - For many discussions about video looping and feedback theory, the design of the loopers was based on these discussions.
- **Jeff La** — For discussions leading to the application of Knutsson & Westin's
  normalized convolution for image-driven Voronoi density.

---

## Shader Generators -- Artistic Sources

Three generators take their vocabulary from the abstract films of the 1920s.
They are original code that evokes each film's visual grammar, such as squares
advancing and receding or combs gaining and losing teeth. 

### Hans Richter — *Rhythmus 21*, *Rhythmus 23*

Used by **Motion Studies** (`shaders/motion_studies.fs`) and **SDF Rhythmus**
(`shaders/sdf_rhythmus.fs`): orthogonal, monochrome rectangles that advance,
recede and wipe across the frame, with overlaps inverting figure and ground.

- **Films:** *Rhythmus 21* (conventionally dated 1921) and *Rhythmus 23* (1923)
- **Status:** public domain in the United States (published before 1931).
  **Not** public domain in the EU or other life + 70 countries: Richter died in
  1976, so his films stay under copyright there until the end of 2046.

### Viking Eggeling — *Symphonie Diagonale*

Used by **Diagonal Combs** (`shaders/diagonal_combs.fs`): comb, harp and fan
figures on a diagonal axis, built up and taken away tooth by tooth.

- **Film:** *Symphonie Diagonale* (1924)
- **Status:** public domain worldwide. Eggeling died in 1925, and the film was
  published before 1931.

---

## Hash Functions — Dave Hoskins

The "hash without sine" functions (`hash1`, `hash2`) avoid the
`fract(sin(dot(...)))` pattern, which produces machine-dependent results due to
floating-point precision variance across GPUs.

- **Author:** Dave Hoskins
- **Original shader:** [Hash without Sine (Shadertoy)](https://www.shadertoy.com/view/4djSRW)
- **License:** [MIT](https://opensource.org/licenses/MIT) (specified in shader source)
- **Academic survey:** ["Hash Functions for GPU Rendering" (JCGT, 2020)](https://jcgt.org/published/0009/03/02/paper.pdf)
  (run `./scripts/download-refs.sh` for a local copy)

## Voronoi / Cellular Noise — Steven Worley, Inigo Quilez

The F1/F2 distance computation with a 3×3 neighbor cell search is the standard
approach to cellular noise, introduced by Steven Worley and widely popularized
in GLSL by Inigo Quilez.

- **Original paper:** Steven Worley, "A Cellular Texture Basis Function",
  SIGGRAPH 1996 — [ACM Digital Library](https://dl.acm.org/doi/10.1145/237170.237267)
- **Inigo Quilez articles:**
  - [Voronoi Edges](https://iquilezles.org/articles/voronoilines/) — correct edge-distance computation
  - [Cellular Effects](https://iquilezles.org/articles/cellularffx/) — overview of cellular techniques
- **Reference implementations (Shadertoy):**
  - [Voronoi - distances](https://www.shadertoy.com/view/ldl3W8)
  - [Voronoi - basic](https://www.shadertoy.com/view/MslGD8)
- **Tutorial:** [The Book of Shaders, Chapter 12](https://thebookofshaders.com/12/)

## HSV to RGB — Sam Hocevar

The branchless `vec4 K` conversion pattern.

- **Author:** Sam Hocevar
- **Stack Overflow answer (2013):** [stackoverflow.com/a/17897228](https://stackoverflow.com/a/17897228)
- **Blog post:** ~~[lolengine.net — RGB to HSV in GLSL](http://lolengine.net/blog/2013/07/27/rgb-to-hsv-in-glsl)~~ (site returns 403 as of March 2026)
- **License:** [WTFPL](http://www.wtfpl.net/) (essentially public domain)
- **glslify package:** [glsl-hsv2rgb](https://github.com/hughsk/glsl-hsv2rgb)

## Value Noise & Hermite Interpolation — Ken Perlin, Inigo Quilez

The smooth value noise used for spatial warp uses cubic Hermite interpolation
(`3t² − 2t³`, i.e. `smoothstep`), a technique dating back to Perlin's original
noise function.

- **Original paper:** Ken Perlin, "An Image Synthesizer", SIGGRAPH 1985 —
  [ACM Digital Library](https://dl.acm.org/doi/10.1145/325165.325247)
- **Improved noise (quintic curve):** Ken Perlin, "Improving Noise",
  SIGGRAPH 2002 — [PDF (NYU)](https://cs.nyu.edu/~perlin/paper445.pdf)
  (run `./scripts/download-refs.sh` for a local copy)
- **Inigo Quilez:** [Value Noise Derivatives](https://iquilezles.org/articles/morenoise/)
- **Tutorial:** [The Book of Shaders, Chapter 11: Noise](https://thebookofshaders.com/11/)

## Normalized Convolution — Hans Knutsson, Carl-Fredrik Westin

Image-driven Voronoi density uses normalized convolution to reconstruct a
smooth certainty field from sparse image samples. The certainty field biases
seed placement and cell size, producing a Voronoi tessellation that tracks
image structure.

- **Original paper:** Hans Knutsson & Carl-Fredrik Westin, "Normalized and
  Differential Convolution: Methods for Interpolation and Filtering of
  Incomplete and Uncertain Data", CVPR 1993, pp. 515–523 —
  [IEEE Xplore](https://ieeexplore.ieee.org/document/341081)
  (run `./scripts/download-refs.sh` for a local copy via CiteSeerX)
- **Key equations used:** Definition 2 (eq. 3), 0th-order interpolation (eq. 12)

## Signed Distance Functions & Smooth Minimum — Inigo Quilez

The exact 2D box distance `sdBox` (Motion Studies, SDF Rhythmus, Diagonal
Combs) and the quadratic polynomial smooth minimum `smin` / `smax` (SDF
Rhythmus) follow Quilez's articles. Each is a one-line formula: SDF Rhythmus
uses the quadratic form with `k` as the fillet width, written without the
article's `k *= 4` rescale.

- **Articles:** [2D distance functions](https://iquilezles.org/articles/distfunctions2d/),
  [Smooth minimum](https://iquilezles.org/articles/smin/)
- **License:** the articles state no license. The formulas are mathematical
  expressions. No Shadertoy source was copied.

## Sine Hash — GLSL folklore

The newer ISF shaders (Motion Studies, SDF Rhythmus, Diagonal Combs)
use the ubiquitous `fract(sin(x) * 43758.5453)` hash rather than Hoskins'.
Its origin is unclear. It is a single expression, and every artist-facing
GLSL tutorial carries it. The precision caveat in the Hoskins section above
applies, but these shaders only need visual randomness, not exact
repeatability across GPUs.

## Stable Fluids — Jos Stam

Euler Soup (`shaders/flow_euler.fs`) advects velocity and dye
semi-Lagrangially: each pixel traces back along the velocity field and samples
where the fluid came from. That makes the solver unconditionally stable at any
time step.

- **Paper:** Jos Stam, "Stable Fluids", SIGGRAPH 1999 —
  [doi:10.1145/311535.311548](https://doi.org/10.1145/311535.311548)

## Vorticity Confinement — Steinhoff; Fedkiw, Stam & Jensen

Euler Soup's Curl / Vorticity control pushes velocity along the gradient of
the curl magnitude, so the small eddies that semi-Lagrangian advection damps
out are put back.

- **Original method:** John Steinhoff & David Underhill, "Modification of the
  Euler equations for 'vorticity confinement'", Physics of Fluids 6(8),
  pp. 2738–2744, 1994 — [doi:10.1063/1.868164](https://doi.org/10.1063/1.868164)
- **Graphics adaptation:** Ronald Fedkiw, Jos Stam & Henrik Wann Jensen,
  "Visual Simulation of Smoke", SIGGRAPH 2001 —
  [doi:10.1145/383259.383260](https://doi.org/10.1145/383259.383260)

## Wavefolding — Don Buchla

Wavefolder borrows the analog-synthesis wavefolder: over-range signal folds
back into range instead of clipping. Its Sine fold `0.5 − 0.5·cos(πx)` is the
smooth, sine-shaped fold associated with Buchla's west-coast designs (the 259
Complex Waveform Generator's timbre circuit).

## ISF (Interactive Shader Format) — VIDVOX

The shader metadata format (the JSON header, built-in uniforms like `TIME`,
`RENDERSIZE`, `isf_FragNormCoord`).

- **Specification:** [isf.video](https://isf.video/) / [docs.isf.video](https://docs.isf.video/)
- **GitHub:** [ISF_Spec](https://github.com/mrRay/ISF_Spec) / [ISF-Files](https://github.com/Vidvox/ISF-Files)

---

## Logistic Map — Robert May

The logistic-feedback plugin applies the discrete logistic map
`x(n+1) = r * x(n) * (1 - x(n))` per color channel. This is the canonical
example of a simple system exhibiting bifurcation and deterministic chaos.

- **Original paper:** Robert M. May, "Simple mathematical models with very
  complicated dynamics", Nature 261, pp. 459–467, 1976 —
  [doi:10.1038/261459a0](https://doi.org/10.1038/261459a0)
- **Reference:** Steven Strogatz, *Nonlinear Dynamics and Chaos*, Chapter 10

## FFGL — Resolume

The Free Frame GL plugin specification used by Resolume and other VJ software.

- **Specification:** [freeframe.org](http://freeframe.org/)
- **Rust bindings:** `ffgl-rs` (git submodule, see `vendor/ffgl-rs/`)

## Licensing Notes

| Component | License | Commercial use? |
|---|---|---|
| Hash functions (Hoskins) | MIT | Yes |
| Voronoi algorithm | Mathematical technique (not copyrightable) | Yes |
| HSV conversion (Hocevar) | WTFPL | Yes |
| Normalized convolution (Knutsson & Westin) | Mathematical technique | Yes |
| Value noise | Mathematical technique | Yes |
| Logistic map | Mathematical technique | Yes |
| Box SDF, smooth min (Quilez) | Formulas; articles state no license | Yes |
| Sine hash | Folklore one-liner | Yes |
| Stable fluids, vorticity confinement | Published methods (mathematical techniques) | Yes |
| Wavefolding | Analog-synthesis technique | Yes |
| Richter / Eggeling films | Stylistic reference only; no footage used | Yes |
| ISF format | Open specification | Yes |
| FFGL | Open specification | Yes |
| ffgl-rs (`vendor/ffgl-rs`) | GPL-3.0-or-later | Yes, under GPL terms |

This repository's own code is dedicated to the public domain under CC0.
Hoskins' hash is the one exception: its MIT notice is reproduced in
[LICENSING.md](LICENSING.md). Every technique above is permissively licensed
or an uncopyrightable method. The compiled FFGL plugins link ffgl-rs, so
released binaries are distributed under GPL-3.0-or-later.
