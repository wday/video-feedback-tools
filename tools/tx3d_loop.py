# /// script
# requires-python = ">=3.12"
# dependencies = ["moderngl>=5.12", "numpy", "pillow"]
# ///
"""Run Transform 3D's fragment shader as a feedback loop, headless, and render a contact sheet.

usage: tx3d_loop.py out.png '{"edges":"tile"}' '{"edges":"clip"}' ... [--laps=60,300] [--size=480x270]
       [--inject=0.05] [--shader=path/to/transform3d.frag.glsl] [--base='{...}'] [--prescale=0.99901]

Each lap: frame = mix(T3D(pre(frame)), input, inject). pre() is optional: --prescale=s shrinks the frame
about its centre with black outside, like Resolume's Transform at Scale < 100% ahead of the plugin. Rows = param sets, columns = lap counts.
Params are the plugin's 0..1 slider values (Resolume shows these), mapped exactly as params.rs does:
  scale persp rot_x rot_y rot_z anamorph swirl tx ty fold, and edges = clip|plane|tile|box.
The input is a colour spiral, isotropic in pixels."""

from __future__ import annotations

import json
import math
import sys

DEFAULTS = dict(
    scale=0.5,
    persp=0.5,
    rot_x=0.5,
    rot_y=0.5,
    rot_z=0.5,
    anamorph=0.5,
    swirl=0.5,
    tx=0.5,
    ty=0.5,
    fold=0.5,
    edges="clip",
)
EDGES = dict(clip=0.0, plane=1.0, tile=2.0, box=3.0)


def uniforms(p: dict, width: int, height: int) -> dict:
    """Map 0..1 slider values to shader uniforms verbatim as params.rs does."""
    if width <= 0 or height <= 0:
        raise ValueError(f"size must be positive, got {width}x{height}")
    ang = lambda v: (v * 2 - 1) * math.pi
    return dict(
        u_scale=2 ** (p["scale"] * 2 - 1),
        u_persp=0.6 + 12 * (1 - p["persp"]) ** 3,
        u_rot_x=ang(p["rot_x"]),
        u_rot_y=ang(p["rot_y"]),
        u_rot_z=ang(p["rot_z"]),
        u_anamorph=ang(p["anamorph"]),
        u_swirl=(p["swirl"] * 2 - 1) * 2,
        u_translate_x=p["tx"] * 2 - 1,
        u_translate_y=p["ty"] * 2 - 1,
        u_edges=EDGES[p["edges"]],
        u_fold=2 ** (p["fold"] * 4 - 2),
        u_aspect=width / height,
        u_uv_scale=(1.0, 1.0),
        u_texel=(1 / width, 1 / height),
    )


def main(argv: list[str] | None = None) -> None:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args:
        raise SystemExit(
            "usage: tx3d_loop.py out.png ['{\"edges\":\"tile\"}' ...] "
            "[--laps=60,300] [--size=480x270]"
        )

    out = args[0]
    specs = [a for a in args[1:] if not a.startswith("--")] or ["{}"]
    opt = dict(a[2:].split("=", 1) for a in args[1:] if a.startswith("--"))
    laps = [int(x) for x in opt.get("laps", "60,300").split(",") if x]
    W, H = (int(x) for x in opt.get("size", "480x270").split("x", 1))
    inject = float(opt.get("inject", "0.05"))
    shader = opt.get("shader", "plugins/transform-3d/src/shaders/transform3d.frag.glsl")
    base = json.loads(opt.get("base", "{}"))
    prescale = float(opt.get("prescale", "1"))

    if W <= 0 or H <= 0:
        raise ValueError(f"--size must be positive, got {W}x{H}")
    if not laps or any(n <= 0 for n in laps):
        raise ValueError(f"--laps must contain positive integers, got {laps!r}")
    if not math.isfinite(prescale) or abs(prescale) < 1e-6:
        raise ValueError(f"--prescale must be finite and non-zero, got {prescale}")

    import moderngl
    import numpy as np
    from PIL import Image, ImageDraw

    ctx = moderngl.create_standalone_context(require=410)
    with open("plugins/transform-3d/src/shaders/fullscreen.vert.glsl", encoding="utf-8") as fh:
        vert = fh.read()
    with open(shader, encoding="utf-8") as fh:
        frag_src = fh.read()
    prog = ctx.program(vertex_shader=vert, fragment_shader=frag_src)
    mix = ctx.program(
        vertex_shader=vert,
        fragment_shader="""#version 150
in vec2 v_uv; out vec4 o; uniform sampler2D a, b; uniform float k;
void main() { o = mix(texture(a, v_uv), texture(b, v_uv), k); }""",
    )
    pre = ctx.program(
        vertex_shader=vert,
        fragment_shader="""#version 150
in vec2 v_uv; out vec4 o; uniform sampler2D a; uniform float s;
void main() {
    vec2 uv = (v_uv - 0.5) / s + 0.5;
    o = all(greaterThanEqual(uv, vec2(0.0))) && all(lessThanEqual(uv, vec2(1.0))) ? texture(a, uv) : vec4(0.0, 0.0, 0.0, 1.0);
}""",
    )
    quad = ctx.buffer(np.array([-1, -1, 0, 0, 1, -1, 1, 0, -1, 1, 0, 1, 1, 1, 1, 1], "f4").tobytes())
    vao = ctx.vertex_array(prog, [(quad, "2f 2f", "position", "texcoord")])
    vao_mix = ctx.vertex_array(mix, [(quad, "2f 2f", "position", "texcoord")])
    vao_pre = ctx.vertex_array(pre, [(quad, "2f 2f", "position", "texcoord")])

    y, x = np.mgrid[0:H, 0:W].astype("f4")
    cx, cy = (x - W / 2) / H, (H / 2 - y) / H
    ph = np.hypot(cx, cy) * 40 - np.arctan2(cy, cx) * 2
    rgb = np.stack([0.5 + 0.5 * np.sin(ph), 0.5 + 0.5 * np.sin(ph + 2.1), 0.5 + 0.5 * np.sin(ph + 4.2)], -1)
    src = np.concatenate([rgb, np.ones_like(rgb[..., :1])], -1)[::-1]
    tex = lambda data=None: ctx.texture(
        (W, H), 4, None if data is None else np.ascontiguousarray(data).astype("f4").tobytes(), dtype="f4"
    )
    inp = tex(src)
    inp.repeat_x = inp.repeat_y = False

    def run(p):
        u = uniforms(p, W, H)
        a, b = tex(src), tex()
        fa, fb = ctx.framebuffer([a]), ctx.framebuffer([b])
        shots, want = [], sorted(laps)
        for lap in range(1, max(laps) + 1):
            for t in (a, b):
                t.repeat_x = t.repeat_y = False  # the host samples its input clamped
            if prescale != 1:
                fb.use()
                a.use(0)
                pre["a"] = 0
                pre["s"] = prescale
                vao_pre.render(moderngl.TRIANGLE_STRIP)
                a, b, fa, fb = b, a, fb, fa
            fb.use()
            a.use(0)
            prog["u_input"] = 0
            for k, v in u.items():
                if k in prog:
                    prog[k].value = v
            vao.render(moderngl.TRIANGLE_STRIP)
            fa.use()
            b.use(0)
            inp.use(1)
            mix["a"] = 0
            mix["b"] = 1
            mix["k"] = inject
            vao_mix.render(moderngl.TRIANGLE_STRIP)
            if lap in want:
                img = np.frombuffer(fa.read(components=3, dtype="f4"), "f4").reshape(H, W, 3)[::-1]
                shots.append(Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1")))
        return shots

    sheet = Image.new("RGB", ((W + 4) * len(laps), (H + 18) * len(specs)), (60, 0, 60))
    draw = ImageDraw.Draw(sheet)
    for r, s in enumerate(specs):
        p = {**DEFAULTS, **base, **json.loads(s)}
        for c, img in enumerate(run(p)):
            sheet.paste(img, (c * (W + 4), r * (H + 18) + 18))
        draw.text((4, r * (H + 18) + 3), f"{s}   laps={laps}", fill=(255, 255, 255))
    sheet.save(out)
    print("wrote", out)


if __name__ == "__main__":
    main()
