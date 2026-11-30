# Plugin Reference

Parameter reference for all plugins in this suite. For build/deploy instructions see [README.md](README.md).

---

## Rust Plugins

### Transform 3D (`Tx3D`)

Scale, swirl, translation and true 3-axis rotation in one pass: X and Y tilt the frame through a perspective camera, and Rotate Z is an aspect-correct spin. It samples with a 16-tap Catmull-Rom filter, which loses less detail than bilinear when the transform sits inside a feedback loop and is applied once per lap. Parts of the plane behind the camera, and the area near the horizon, fade to black.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Scale** | 0.5×–2.0× (exp) | Multiplies the sample coordinates around the center: above 1× the image gets smaller, below 1× it zooms in |
| **Perspective** | camera distance 12.6–0.6 | Low: near-orthographic (a tilt reads as a squash). High: wide-angle, strong vanishing point. Default ≈ 2.1 |
| **Rotate X** | −180°–+180° | Tilt about the horizontal axis |
| **Rotate Y** | −180°–+180° | Tilt about the vertical axis |
| **Rotate Z** | −180°–+180° | Rigid, aspect-correct spin |
| **Anamorph Rot** | −180°–+180° | Rotation in raw UV space, so on a non-square frame it also shears |
| **Swirl** | −2.0–+2.0 rad | Rotation that increases with distance from center |
| **Translate X** | −1.0–+1.0 UV | Horizontal pan |
| **Translate Y** | −1.0–+1.0 UV | Vertical pan |
| **Edges** | Soft Clip / Mirror Plane / Mirror Tile / Mirror Box | Soft Clip: outside fades to black. Mirror Plane: one mirror-tiled plane seen in perspective. Mirror Tile: the tilted plane tiled with whole copies of the transformed frame. Mirror Box: screen-space cells, every other cell's tilt flipped |
| **Fold Tile** | 0.25×–4.0× (exp) | Size of the mirror cells for the selected Edges mode. At 1.0×, Mirror Plane reflects at the frame edges |

### Logistic Feedback (`LgFb`)

Applies the logistic map `x → R·x·(1−x)` to each color channel once per frame. Put it in a feedback loop to iterate it: as R rises toward 4 the image goes through period doubling into chaos.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **R** | 0.0–4.0 | Logistic map parameter (default 3.0). Stable below ~3.0, chaotic from ~3.57 |
| **Sensitivity** | 0.0–1.0 | How far the spatial mode pushes R toward 4.0 |
| **Spatial Mode** | Off / Radial / Edge | Off: uniform R. Radial: R rises with distance from center. Edge: R rises with Sobel edge strength |
| **Dry/Wet** | 0.0–1.0 | Blend original vs. mapped |

### Channel Displace (`ChDp`)

Cross-channel UV displacement: each color channel is sampled from an offset that is scaled by the value of another channel. Gives chromatic aberration on its own, and spirals and attractor-like patterns in a feedback loop.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Amount** | 0.0–0.1 UV | Maximum offset, reached where the driving channel is 1.0 (10% of frame width) |
| **Pattern** | Cyclic / Mutual | Cyclic: R offset by G, G by B, B by R. Mutual: each offset by the average of the other two |
| **Angle** | 0°–360° | Direction of displacement, aspect-corrected so the angle holds on screen |
| **Dry/Wet** | 0.0–1.0 | Blend original vs. displaced |

### Slew Limiter (`SlwL`)

Limits how fast each pixel can change. Every frame, each channel moves toward the input by at most a fixed step, so motion leaves smeared trails and cuts fade in. It keeps the previous output in its own buffer.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Rate** | 0.0–1.0 (x⁴) | Maximum change per channel per frame = Rate⁴ (knob 0.4 ≈ 0.026). 1.0 follows the input. 0 holds the image. The buffer is 8-bit, so steps below about 1/255 (knob below about 0.25) may round to no change. Default 0.1 |

### Delay Write (`DlyW`)

The record head of the two-plugin delay. Delay Write and Delay Tap share a tape (a ring buffer of up to 120 full-resolution frames, 2 s at 60 fps) per channel, through the Delay Core shared library: stack them on one layer as `source → Delay Tap → effects → Delay Write` with the same Channel and every effect at 100% opacity, and the effects re-process the echo on every lap. The loop gain is Send × Wet. The shared Delay Core library (`delay_core.dll` / `libdelay_core.dylib`) must sit beside the plugins in Extra Effects.

Delay Write records `Send × input` into the current slot, and its output is the unchanged input. Without a Delay Tap on the same channel nothing is played back.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Channel** | 1 / 2 | Tape to record into |
| **Sync Mode** | Subdivision / Ms / Frames | How the tape length (delay time) is set |
| **Subdivision** | 1/16, 1/8, 1/4, 1/2, 1 bar, 2 bars, 4 bars | Delay at host BPM (when Sync Mode = Subdivision) |
| **Delay Ms** | 1–2000 ms | Delay in ms (when Sync Mode = Ms) |
| **Delay Frames** | 1–119 | Delay in frames (when Sync Mode = Frames) |
| **Send** | 0.0–1.0 | Record level. Pulse it with the Tap's Wet held high for dub echoes. 0 stops recording, and the tape is empty one lap later |

### Delay Tap (`DlyT`)

The read head. It reads the tape one full lap back (the slot Delay Write is about to overwrite) and outputs `Dry × input + Wet × tape`. Put it first in the stack. Dry and Wet are separate gains, not a crossfade. With no Delay Write on the channel, only Dry passes.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Channel** | 1 / 2 | Tape to read |
| **Dry** | 0.0–1.0 | Gain on the live input passed into the effect chain. 0 = no new material enters the loop |
| **Wet** | 0.0–1.0 | Gain on the delayed frame (the feedback). 1.0 with Send 1.0 = an echo that does not decay |
| **Blend Space** | Perceptual / Linear | Linear (default): sum in approximate linear light (gamma 2.2), with brighter additive highlights. Perceptual: sum the encoded values directly |

### Varispeed Write (`VsWr`)

The record head of the Varispeed pair. Varispeed Write and Varispeed Read share a short loop tape (up to 60 frames, full-resolution 16-bit float) per channel, through the Varispeed Core shared library. Stack them as `source → Varispeed Read → effects → Varispeed Write` on the same Channel, and the Read plays the loop back at a variable rate. Use one Write per channel. The shared Varispeed Core library (`varispeed_core.dll` / `libvarispeed_core.dylib`) must sit beside the plugins in Extra Effects.

Varispeed Write records `Send × input`, one frame per host frame, and its output is the unchanged input.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Channel** | 1 / 2 | Tape to record into |
| **Send** | 0.0–1.0 | Record level. 0 freezes the loop: recording stops and the tape is kept, so the Read keeps playing the captured frames |

### Varispeed Read (`VsRd`)

The playback head. It reads the tape at a fractional position, interpolated between frames, and plays it forwards, backwards, faster, slower or frozen, with a beat-locked Doppler wobble. Output is `Dry × input + Wet × loop`.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Channel** | 1 / 2 | Tape to read |
| **Sync Mode** | Subdivision / Ms / Frames | How Loop Length is set |
| **Subdivision** | 1/16, 1/8, 1/4, 1/2, 1 bar, 2 bars, 4 bars | Loop length at host BPM, capped at 60 frames |
| **Loop Ms** | 1–1000 ms | Loop length in ms (when Sync Mode = Ms) |
| **Loop Frames** | 1–60 | Loop length in frames (when Sync Mode = Frames) |
| **Rate** | −2x, −1x, −1/2x, Freeze, 1/2x, 1x, 2x | Playback speed and direction. Freeze holds one frame |
| **Dry** | 0.0–1.0 | Gain on the live input |
| **Wet** | 0.0–1.0 | Gain on the played-back loop |
| **Blend Space** | Perceptual / Linear | As Delay Tap (default Linear) |
| **Warp Depth** | 0–30 frames | Doppler swing of the read position. 0 = off |
| **Warp Rate** | 1 bar, 1/2, 1/4, 1/8, 1/16 | Period of the warp LFO, locked to the host bar phase (assumes 4/4) |
| **Loop Mode** | Free / Confined | Confined (default): the Read plays a fixed window and the Write records back into the slot just read, so any Rate builds up effects in place and decays at Send × Wet. Use one Confined Read per channel. Free: the Read trails the record position by Loop Length. At Rate 1x this is a plain delay. At other rates while recording, playback compounds lap over lap (experimental). Several Free Reads can share one channel as separate taps |

---

## ISF Shaders

### Voronoi Reactive

3-layer multi-scale Voronoi with animated seeds, edge glow, spatial warp, and HSV coloring. Designed as a generative control surface for audio reactivity. An input image can be blended in, and its brightness can drive cell size, seed drift and cell brightness.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Density** | 2.0–30.0 | Voronoi cell scale (higher = smaller cells) |
| **Layer Spread** | 1.5–4.0 | Scale multiplier between layers |
| **Layer Mix** | 0.0–1.0 | Weight of the second and third layers (first layer is always full weight) |
| **Drift Speed** | 0.0–3.0 | Seed animation velocity |
| **Drift Chaos** | 0.0–1.0 | Blend from circular orbits to a random walk in seed drift |
| **Edge Width** | 0.0–0.15 | Voronoi border thickness |
| **Edge Glow** | 0.0–1.0 | Soft glow around edges; widens the glow range and its strength |
| **Warp** | 0.0–1.0 | Spatial distortion (value noise) |
| **Color Shift** | 0.0–1.0 | HSV hue rotation |
| **Color Sat** | 0.0–1.0 | Saturation |
| **Brightness** | 0.0–2.0 | Overall luminance |
| **Contrast** | 0.0–2.0 | Tonal range, stretched around mid-grey |
| **Tint** | RGBA color | Multiplies the output color; alpha sets output alpha |
| **Image Blend** | 0.0–1.0 | Mix with input image |
| **Image Influence** | 0.0–1.0 | Input brightness modulates cell size (dark = smaller cells), anchors seeds in bright areas, and dims edges in dark areas |
| **NC Kernel** | 0.01–0.5 | Gaussian kernel size for smoothing image brightness across neighbouring seeds |
| **Cert Contrast** | 0.1–5.0 | Exponent applied to image brightness before it is used |
| **Cert Brightness** | 0.0–1.0 | How much local image brightness sets cell brightness, scaled by Image Influence (0 = off) |

### Motion Studies

Rhythm of simple black, white and grey rectangles after Hans Richter's Rhythmus 21/23: boxes advance and recede, slide in from the edges, scatter and pulse, or sweep as lines, and overlaps paint in grey steps or invert figure and ground. Pulse and Energy are meant for audio: Pulse kicks every box outward on a hit, Energy widens the motion.

With Clock on Internal, every motion phase is derived from Tempo; on External, each phase is taken from its own Clock · input (0–1, looping), so an LFO, audio or CV can drive it. The Warp, Move, Fuzz and Grow inputs all rest at 0, where they have no effect.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Mode** | Advance / Slide / Scatter / Lines | Motion: squares growing from the centre, bars wiping in from alternating edges, fixed rectangles breathing out of phase, or thin rules sweeping the frame |
| **Overlap** | Paint / Invert | Paint: smaller boxes sit in front in grey steps. Invert: each overlap flips black and white |
| **Count** | 1.0–16.0 | Number of boxes |
| **Tempo** | 0.0–2.0 | Box life cycles per second (Internal clock) |
| **Phase** | 0.0–1.0 | Offset added to the internal clock |
| **Clock** | Internal / External | Internal: phases from Tempo. External: phases from the Clock · inputs |
| **Clock · Rhythm** | 0.0–1.0 | External phase of each box's life cycle |
| **Clock · Flow** | 0.0–1.0 | External phase of Warp's flow |
| **Clock · Turn** | 0.0–1.0 | External Spin angle, in turns |
| **Clock · Drift** | 0.0–1.0 | External position on Drift's figure-eight path |
| **Clock · Roll** | 0.0–1.0 | External Fuzz re-roll; a sweep from 0 to 1 re-rolls 16 times |
| **Pulse** | 0.0–1.0 | Scales every box up (up to 1.6x); for audio hits |
| **Energy** | 0.0–1.0 | Widens travel and size changes; thickens Lines |
| **Spread** | 0.0–1.0 | How far box centres scatter from the middle of the frame |
| **Aspect** | 0.2–5.0 | Width-to-height ratio of boxes (Advance and Scatter) |
| **Line Width** | 0.002–0.3 | Rule thickness in Lines mode |
| **Angle** | 0.0–1.0 | Rotates the whole frame, in turns (0.125 = Rhythmus 23's diagonal) |
| **Grey Steps** | 1.0–8.0 | Number of grey levels in Paint mode (1 = white only) |
| **Softness** | 0.0–0.1 | Edge softness (minimum is about 1.5 pixels) |
| **White Ground** | Off / On | Invert the output: black boxes on white |
| **Seed** | 0.0–100.0 | Random seed for box positions, sizes and greys |
| **Warp · Bend** | 0.0–1.0 | Smooth flowing sine bend of the frame |
| **Warp · Scale** | 0.0–1.0 | Bend frequency, from broad swells to tight ripples |
| **Move · Spin** | 0.0–1.0 | Rotates the frame by the Turn phase (a quarter turn per beat internally) |
| **Move · Drift** | 0.0–1.0 | Slides the frame round a figure-eight |
| **Move · Mirror** | 0.0–1.0 | Folds the frame: left/right, then four quadrants, then 3 to 8 kaleidoscope sectors |
| **Fuzz · Jitter** | 0.0–1.0 | Shoves horizontal bands sideways; more bands join as it rises |
| **Fuzz · Tear** | 0.0–1.0 | Lifts blocks of the frame and drops them elsewhere |
| **Grow · Count** | 0.0–1.0 | Raises the box count from Count toward 16 |
| **Grow · Nest** | 0.0–1.0 | Adds up to 4 inset copies inside each box, read as concentric frames |

### SDF Rhythmus

Richter's squares built as one signed distance field: up to 8 rectangles hold, then jump to new places on a coarse 4x3 grid every beat, odd ones on the off-beat. The boxes combine by Union, XOR or Subtract and the result is drawn filled, outlined or as contour rings; changing Seed morphs to a new pattern over Glide beats.

With Clock on Internal, every motion phase is derived from Tempo; on External, each phase is taken from its own Clock · input (0–1, looping), and one Rhythm cycle covers Steps beats with the step pattern repeating each cycle. The Warp, Move, Fuzz and Grow inputs all rest at 0, where they have no effect.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Op** | Union / XOR / Subtract | How boxes combine. Subtract: odd boxes cut out of even ones |
| **Shade** | Fill / Outline / Contours | Draw the combined field filled, as an outline, or as contour rings |
| **Count** | 2.0–8.0 | Number of boxes |
| **Tempo** | 0.0–4.0 | Beats per second (Internal clock) |
| **Phase** | 0.0–1.0 | Offset added to the internal clock, in beats |
| **Clock** | Internal / External | Internal: phases from Tempo. External: phases from the Clock · inputs |
| **Clock · Rhythm** | 0.0–1.0 | External position in the step pattern; one cycle = Steps beats |
| **Clock · Steps** | 1.0–16.0 | Beats per Rhythm cycle in External mode (default 8) |
| **Clock · Flow** | 0.0–1.0 | External phase of Warp · Noise |
| **Clock · Turn** | 0.0–1.0 | External Spin angle, in turns |
| **Clock · Zoom** | 0.0–1.0 | External phase of the Zoom push in and out |
| **Clock · Roll** | 0.0–1.0 | External Fuzz re-roll; a sweep from 0 to 1 re-rolls 16 times |
| **Snap** | 0.0–1.0 | How much of the beat a jump takes, from a glide (0) to a cut (1) |
| **Round** | 0.0–0.2 | Rounds box corners and grows boxes by this amount |
| **Line Width** | 0.002–0.08 | Outline and contour line thickness |
| **White Ground** | Off / On | Invert the output: black on white |
| **Seed** | 0.0–100.0 | Random seed for the step pattern |
| **Glide** | 0.0–8.0 | Beats taken to morph to a new Seed (0 = instant) |
| **Warp · Melt** | 0.0–1.0 | Rounds the joins between boxes (smooth min); no effect in XOR |
| **Warp · Noise** | 0.0–1.0 | Pushes space around with slow flowing noise |
| **Warp · Scale** | 0.0–1.0 | Noise frequency |
| **Move · Spin** | 0.0–1.0 | Rotates the frame by the Turn phase (a quarter turn per beat internally) |
| **Move · Mirror** | 0.0–1.0 | Folds the frame: left/right, then quadrants, then 3 to 8 kaleidoscope sectors aimed at box 0 |
| **Move · Zoom** | 0.0–1.0 | Pushes in and back out once per Zoom cycle |
| **Fuzz · Block** | 0.0–1.0 | Snaps the frame to a coarse mosaic that re-rolls a few times a second |
| **Fuzz · Jitter** | 0.0–1.0 | Shoves horizontal bands sideways; more join as it rises |
| **Grow · Rings** | 0.0–1.0 | Adds up to 6 echo lines outside the figure, and packs contour rings tighter |
| **Grow · Count** | 0.0–1.0 | Raises the box count from Count toward 8 |

### Diagonal Combs

Comb, harp and fan figures on a diagonal axis after Viking Eggeling's Symphonie Diagonale. Each figure is a spine with perpendicular teeth that are revealed and hidden in rhythm: built up tooth by tooth, occluded by a sweeping band, or alternating odd and even. Pulse pushes the reveal forward on a hit; Energy stretches the teeth.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Reveal** | Build / Occlude / Alternate | Build: teeth added then removed along the spine. Occlude: a band sweeps along and hides teeth. Alternate: odd and even teeth trade places each step |
| **Profile** | Comb / Harp / Fan | Tooth length along the spine: even, rising, or arched |
| **Figures** | 1.0–6.0 | Number of figures ranged along the frame's diagonal |
| **Teeth** | 3.0–40.0 | Teeth per figure |
| **Tempo** | 0.0–2.0 | Reveal cycles per second |
| **Phase** | 0.0–1.0 | Offset added to the cycle |
| **Pulse** | 0.0–1.0 | Pushes the reveal forward (Build), widens the band (Occlude), or flips early (Alternate) |
| **Energy** | 0.0–1.0 | Stretches tooth length |
| **Growth** | 0.0–1.0 | 0 snaps each tooth in whole; 1 lets the newest tooth grow out smoothly (Build) |
| **Angle** | 0.0–1.0 | Spine angle, in turns (default 0.125) |
| **Length** | 0.1–1.5 | Tooth length |
| **Tooth Width** | 0.05–0.9 | Tooth width as a fraction of tooth spacing |
| **Mirror** | Off / On | Teeth on both sides of the spine |
| **White Ground** | Off / On | Invert the output: black on white |
| **Softness** | 0.0–0.05 | Edge softness (minimum is about 1.5 pixels) |
| **Seed** | 0.0–100.0 | Random seed for figure sizes, offsets and spine lengths |

### Euler Soup

Fluid simulation with two modes. Soup (default) runs a persistent, self-advecting velocity field (vorticity confinement, viscosity, image-driven turbulence) that carries the input's RGB colour as dye, with a colour grade on the output. Field runs the original Eulerian solver on a field texture (RG = velocity, B = curl, A = density), for patches that feed it a velocity field; in Field mode only Curl / Vorticity, Viscosity, Sim Rate, Persistence, Input Mix, Reset and Boundary apply.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Mode** | Soup / Field | Soup: velocity field carrying the input colour as dye. Field: raw velocity/density solver output |
| **Flow Angle** | 0.0–1.0 | Direction of a constant drift added to dye advection, in turns (Soup) |
| **Flow Speed** | 0.0–1.0 | Strength of that constant drift (Soup) |
| **Flow Scale** | 0.0–0.2 | Distance moved per unit of velocity during advection (Soup) |
| **Curl / Vorticity** | 0.0–3.0 | Vorticity confinement strength; sustains eddies |
| **Turbulence** | 0.0–3.0 | The dye's luminance gradient, rotated 90°, stirs the fluid (Soup) |
| **Churn** | 0.0–2.0 | Advection backtraces in 1–6 substeps for more energetic, finer folds; above 1 also eases damping and scales curl up to 2x (Soup) |
| **Seed** | 0.0–1.0 | Per-pixel, per-frame velocity noise, so motion can start with Turbulence at 0 (Soup) |
| **Reset** | Event | While held, wipes velocity and refills the dye from the input |
| **Fine Grain** | -1.0–1.0 | Damps (<0) or feeds (>0) the pixel-scale checkerboard pattern, independent of Viscosity (Soup) |
| **Viscosity** | 0.0–1.0 | Velocity diffusion (smoothing) |
| **Sim Rate** | 0.01–2.0 | Scales the curl and turbulence forces per frame (Soup); timestep for forces and advection (Field) |
| **Diffusion** | 0.0–1.0 | Blur of the dye per frame (Soup) |
| **Persistence** | 0.8–1.0 | Per-frame decay of the dye (Soup) or of velocity and density (Field) |
| **Input Mix** | 0.0–1.0 | Blend of fresh input into the dye (Soup) or into velocity and density (Field) |
| **Hue Shift** | 0.0–1.0 | Output hue rotation (Soup) |
| **Saturation** | 0.0–2.0 | Output saturation multiplier (Soup) |
| **Gain** | 0.0–2.0 | Output brightness multiplier (Soup) |
| **Tint** | RGBA color | Multiplies the output colour (Soup) |
| **Boundary** | Wrap / Reflect / Absorb | Edge behavior. Absorb zeroes velocity outside the frame and repeats the edge colour for dye |

### Wavefolder

Folds over-range pixel values back into 0–1 instead of clipping, so blown-out highlights turn into contoured colour bands rather than flat white. Works per RGB channel, so neutral blowout breaks into colour fringes. Each stage applies fold(x × Drive + Bias); intended for taming blowout in live camera/projector feedback.

| Parameter | Values | Description |
|-----------|--------|-------------|
| **Drive** | 1.0–8.0 | Gain before each fold |
| **Stages** | 1.0–8.0 | Number of fold stages; the fractional part partly applies the last stage |
| **Shape** | 0.0–1.0 | Fold curve: Triangle (0) → Sine (0.5) → Wrap (1) |
| **Bias** | -0.5–0.5 | Offset added before each fold |
| **Mix** | 0.0–1.0 | Dry/wet mix |

