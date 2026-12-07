# video-feedback-tools

** VERIFCATION LEVEL: NON-PRODUCTION** local play tested only
**
** Code is here for review and reference and is not production quality
** Some useful mathametical tricks in here
** It's RUST! so it's safe! try grep'ing for unsafe and contemplate
**
** It's not crashing for me, but not recommended for the risk-averse
** and do not recommend for situations where failure is not acceptable
** this is very much "there is a plan B ready to go software"

FFGL plugin suite for Resolume — real-time fragment shaders for live visual performance. Started as a reactive Voronoi surface (the project was called voronoi-reactive-shader until v0.9.0), grew into a modular toolkit of feedback transforms, temporal effects, and chaos-theory primitives.

*Designer's note:* This project is complicated. The ideas, inspiration, testing, and taste are human. The implementation is AI generated. It's hard to reconcile this. The only solution that seems fair is to be transparent about it. Where possible, I made the choice that since the code was generated from amalgamations of public code without attribution, the output should be shared without attribution. From the public, to the public.

**

**[Design, Development, and Ethics](./DESIGN_AND_DEVELOPMENT.md)** - Notes about the development process.

**[Interactive math walkthrough](https://wday.github.io/video-feedback-tools/)** — theory content from `THEORY.md` with embedded WebGL demos.

## Plugins

**Generators**

| Plugin | Type | What it does |
|--------|------|-------------|
| **Voronoi Reactive** | ISF | 3-layer Voronoi with animated seeds, edge glow, spatial warp, HSV coloring |
| **Motion Studies** | ISF | Rectangles advance, recede, slide and pulse in grey steps or figure/ground inversion, after Hans Richter's *Rhythmus* films |
| **SDF Rhythmus** | ISF | Richter's squares as one signed distance field: beat-stepped boxes combined by Union, XOR or Subtract, drawn filled, outlined or as contours |
| **Diagonal Combs** | ISF | Comb, harp and fan figures on a diagonal axis, built up tooth by tooth, after Viking Eggeling's *Symphonie Diagonale* |

**Feedback transforms**

| Plugin | Type | What it does |
|--------|------|-------------|
| **Transform 3D** | Rust | X/Y tilt through a perspective projection plus Z spin, on a Catmull-Rom resampler that survives deep feedback |
| **Logistic Feedback** | Rust | Per-channel logistic map with Sobel edge detection, radial mode |
| **Channel Displace** | Rust | Cross-channel UV displacement for strange attractor dynamics |
| **Slew Limiter** | Rust | Per-pixel temporal slew: each pixel moves toward its input at a capped rate per frame |
| **Wavefolder** | ISF | Folds over-range intensity back into range instead of clipping, so blowout becomes contour bands |

**Fluid**

| Plugin | Type | What it does |
|--------|------|-------------|
| **Euler Soup** | ISF | Stable-fluid dye soup or raw Eulerian field, with semi-Lagrangian advection and vorticity confinement |

**Time**

| Plugin | Type | What it does |
|--------|------|-------------|
| **Delay Write / Delay Tap** | Rust | Record and read heads of the v3 delay line, sharing a ring buffer |
| **Varispeed Write / Read** | Rust | Record head and variable-rate playback head over a shared tape |

Rust and ISF plugins all build as FFGL plugins: Windows DLLs, or macOS bundles. The `.fs` ISF shaders also run as-is in any ISF host (VDMX, Resolume's own ISF loader, the [ISF editor](https://editor.isf.video/)). See [PLUGINS.md](PLUGINS.md) for the parameter reference and `plugins.json` for the registry.

## Install

Download the archive for your platform from [Releases](https://github.com/wday/video-feedback-tools/releases), unzip it, and copy its contents into Resolume's `Extra Effects` folder: `Documents/Resolume Avenue/Extra Effects` (or `Resolume Arena`). Then restart Resolume. Generators appear under Sources, and effects appear under Effects.

- Copy the whole folder. The paired plugins (Delay Write/Tap, Varispeed Write/Read) load a shared core library (`*_core.dll` / `lib*_core.dylib`) that must sit beside them.
- **macOS:** builds are for Apple Silicon and are ad-hoc signed, not notarized. Clear the download quarantine flag, or macOS will refuse to load them:
  ```
  xattr -dr com.apple.quarantine ~/Documents/Resolume\ Avenue/Extra\ Effects
  ```
- **ISF shaders only:** the `.fs` files in `shaders/` also run as-is in any ISF host, with nothing to install.

## Build

Clone with submodules: `git clone --recursive https://github.com/wday/video-feedback-tools.git` (or run `git submodule update --init --recursive` in an existing clone).

Windows: requires WSL2 with Windows-side Rust toolchain. See `WINDOWS_ENVIRONMENT.md` for setup. The build detects your Windows user name; set `WIN_USER=...` if it can't.

macOS (Apple Silicon): native `cargo` plus the Command Line Tools — the same `make` targets work.
Builds are staged in `build/macos/`; `make deploy` wraps each in an ad-hoc-signed `.bundle` in
`~/Documents/Resolume Avenue/Extra Effects` (override with `RESOLUME_DIR=...`). The shared
delay/varispeed cores go there loose as `lib*_core.dylib`, beside the bundles. Restart Resolume after deploying.

```
make list                           # show registered plugins
make build                          # build all plugins
make build PLUGIN=mirror_transform  # build one
make deploy                         # copy DLLs to Resolume
```

## Shader Test Harness

Offline tools for checking shaders without Resolume.

```
# Interactive viewer for the Rust plugins' GLSL: tweak uniforms live in a feedback loop
cd tools/shader-harness
uv run python harness.py --shaders transform logistic displace

# Contact sheet of an ISF shader over time, headless
uv run tools/isf_preview.py shaders/motion_studies.fs out.png '{"count": 8}'
```

## Structure

```
shaders/          ISF fragment shaders
plugins/          Rust plugin workspace
vendor/ffgl-rs/   FFGL build pipeline (git submodule, fork of edeetee/ffgl-rs)
vendor/ffgl/      Resolume FFGL SDK (git submodule)
tools/            Shader harness, ISF preview, Resolume composition tools
preview/          Browser ISF preview
docs/             GitHub Pages + reference papers
scripts/          Build, deploy, utility scripts
```

## Credits

See [CREDITS.md](CREDITS.md) for full attribution: the algorithms and papers each plugin builds on, and the 1920s abstract films (Richter, Eggeling) behind the generators.

## License

Public domain, as far as possible: code and docs are dedicated under [CC0 1.0](LICENSE). The implementation was written with an AI model at the author's direction, and [DESIGN_AND_DEVELOPMENT.md](DESIGN_AND_DEVELOPMENT.md) explains who did what. Exceptions are listed in [LICENSING.md](LICENSING.md): Dave Hoskins' hash stays MIT, submodules under `vendor/` keep their own licenses, and compiled plugins link [ffgl-rs](https://github.com/edeetee/ffgl-rs), so released binaries are GPL-3.0-or-later. The `.fs` ISF shaders stand alone under CC0.
