#!/usr/bin/env python3
"""Validate all ISF shaders (`shaders/*.fs`) and embedded Rust GLSL shaders (`plugins/**/*.glsl`).

Checks:
  1. ISF JSON metadata schema, input/target identifiers, and safe PASSES WIDTH/HEIGHT expressions.
  2. GLSL compilation via `glslangValidator` (desktop `#version 150` + WebGL ESSL `#version 100`)
     when available in PATH.
  3. Native OpenGL 3.2+ Core Profile compile + link check via macOS `OpenGL.framework` (CGL) when
     running on macOS, so local `make audit` validates every shader even without `glslangValidator`.
"""
from __future__ import annotations

import argparse
import ast
import ctypes
import json
import math
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

ISF_TYPE_TO_GLSL = {
    "float": "float",
    "long": "int",
    "bool": "bool",
    "event": "bool",
    "color": "vec4",
    "point2D": "vec2",
    "image": "sampler2D",
}

IDENT_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")

SAFE_FUNCS = {
    "min": min,
    "max": max,
    "floor": math.floor,
    "ceil": math.ceil,
    "round": round,
    "abs": abs,
}


def eval_isf_dim_expr(expr: object, width: int, height: int) -> int:
    """Safely evaluate an ISF PASSES WIDTH/HEIGHT expression using an AST whitelist."""
    if isinstance(expr, (int, float)):
        return max(1, int(expr))
    text = str(expr).strip().replace("$WIDTH", "WIDTH").replace("$HEIGHT", "HEIGHT")
    tree = ast.parse(text, mode="eval")
    variables = {"WIDTH": float(width), "HEIGHT": float(height)}

    def _eval(node: ast.AST) -> float:
        if isinstance(node, ast.Expression):
            return _eval(node.body)
        if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)) and not isinstance(node.value, bool):
            return float(node.value)
        if isinstance(node, ast.Name) and node.id in variables:
            return variables[node.id]
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.UAdd, ast.USub)):
            val = _eval(node.operand)
            return val if isinstance(node.op, ast.UAdd) else -val
        if isinstance(node, ast.BinOp) and isinstance(node.op, (ast.Add, ast.Sub, ast.Mult, ast.Div, ast.FloorDiv)):
            left = _eval(node.left)
            right = _eval(node.right)
            if isinstance(node.op, ast.Add):
                return left + right
            if isinstance(node.op, ast.Sub):
                return left - right
            if isinstance(node.op, ast.Mult):
                return left * right
            if right == 0:
                raise ValueError("division by zero in ISF dimension expression")
            return (left / right) if isinstance(node.op, ast.Div) else float(left // right)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
            fn_name = node.func.id.lower()
            if fn_name in SAFE_FUNCS and not node.keywords and 1 <= len(node.args) <= 2:
                vals = [_eval(a) for a in node.args]
                return float(SAFE_FUNCS[fn_name](*vals))
        raise ValueError(f"disallowed expression node in ISF dimension: {ast.dump(node)}")

    result = _eval(tree)
    if not math.isfinite(result) or result < 1:
        raise ValueError(f"invalid evaluated ISF dimension: {result}")
    return int(result)


def parse_isf(path: Path) -> tuple[dict, str]:
    src = path.read_text(encoding="utf-8")
    match = re.search(r"/\*(\{.*?\})\*/", src, re.S)
    if not match:
        raise ValueError(f"{path}: missing ISF JSON metadata comment")
    meta = json.loads(match.group(1))
    body = src[match.end():]

    for inp in meta.get("INPUTS", []):
        name = inp.get("NAME", "")
        typ = inp.get("TYPE", "")
        if not IDENT_RE.match(name):
            raise ValueError(f"{path}: invalid INPUTS[].NAME {name!r}")
        if typ not in ISF_TYPE_TO_GLSL:
            raise ValueError(f"{path}: unsupported INPUTS[].TYPE {typ!r}")

    for p in meta.get("PASSES", []):
        if "TARGET" in p and not IDENT_RE.match(p["TARGET"]):
            raise ValueError(f"{path}: invalid PASSES[].TARGET {p['TARGET']!r}")
        if "WIDTH" in p:
            eval_isf_dim_expr(p["WIDTH"], 1920, 1080)
        if "HEIGHT" in p:
            eval_isf_dim_expr(p["HEIGHT"], 1920, 1080)

    return meta, body


def synthesize_isf_glsl150(meta: dict, body: str) -> str:
    decls: list[str] = []
    for inp in meta.get("INPUTS", []):
        decls.append(f"uniform {ISF_TYPE_TO_GLSL[inp['TYPE']]} {inp['NAME']};")
    for p in meta.get("PASSES") or []:
        if "TARGET" in p:
            decls.append(f"uniform sampler2D {p['TARGET']};")

    header = "\n".join(
        [
            "#version 150",
            "uniform float TIME;",
            "uniform float TIMEDELTA;",
            "uniform int PASSINDEX;",
            "uniform int FRAMEINDEX;",
            "uniform vec2 RENDERSIZE;",
            "in vec2 isf_FragNormCoord;",
            "out vec4 isf_FragColor;",
            "#define gl_FragColor isf_FragColor",
            "#define IMG_NORM_PIXEL(img, uv) texture(img, uv)",
            "#define IMG_THIS_PIXEL(img) texture(img, isf_FragNormCoord)",
            "#define IMG_THIS_NORM_PIXEL(img) texture(img, isf_FragNormCoord)",
            "#define IMG_SIZE(img) vec2(textureSize(img, 0))",
            "#define IMG_PIXEL(img, coord) texture(img, (coord) / max(IMG_SIZE(img), vec2(1.0)))",
            *decls,
            "",
        ]
    )
    return header + body


def synthesize_isf_essl100(meta: dict, body: str) -> str:
    # Extract any leading #ifdef GL_ES ... #endif or #extension lines so #extension stays at top.
    ext_lines: list[str] = []
    cleaned_lines: list[str] = []
    in_es_block = False
    for line in body.splitlines():
        stripped = line.strip()
        if stripped == "#ifdef GL_ES":
            in_es_block = True
            continue
        if in_es_block and stripped == "#endif":
            in_es_block = False
            continue
        if in_es_block:
            if stripped.startswith("#extension"):
                ext_lines.append(stripped)
            continue
        cleaned_lines.append(line)

    decls: list[str] = []
    for inp in meta.get("INPUTS", []):
        decls.append(f"uniform {ISF_TYPE_TO_GLSL[inp['TYPE']]} {inp['NAME']};")
    for p in meta.get("PASSES") or []:
        if "TARGET" in p:
            decls.append(f"uniform sampler2D {p['TARGET']};")

    header = "\n".join(
        [
            "#version 100",
            *ext_lines,
            "precision highp float;",
            "precision highp int;",
            "uniform float TIME;",
            "uniform float TIMEDELTA;",
            "uniform int PASSINDEX;",
            "uniform int FRAMEINDEX;",
            "uniform vec2 RENDERSIZE;",
            "varying vec2 isf_FragNormCoord;",
            "#define IMG_NORM_PIXEL(img, uv) texture2D(img, uv)",
            "#define IMG_THIS_PIXEL(img) texture2D(img, isf_FragNormCoord)",
            "#define IMG_THIS_NORM_PIXEL(img) texture2D(img, isf_FragNormCoord)",
            "#define IMG_PIXEL(img, coord) texture2D(img, (coord) / max(RENDERSIZE, vec2(1.0)))",
            *decls,
            "",
        ]
    )
    return header + "\n".join(cleaned_lines)


ISF_VERT_150 = """#version 150
in vec2 position;
out vec2 isf_FragNormCoord;
void main() {
    isf_FragNormCoord = position * 0.5 + 0.5;
    gl_Position = vec4(position, 0.0, 1.0);
}
"""


class MacCglCompiler:
    """Thin ctypes wrapper around macOS OpenGL.framework 3.2 Core Profile shader compiler."""

    GL_VERTEX_SHADER = 0x8B31
    GL_FRAGMENT_SHADER = 0x8B30
    GL_COMPILE_STATUS = 0x8B81
    GL_LINK_STATUS = 0x8B82
    GL_INFO_LOG_LENGTH = 0x8B84

    def __init__(self) -> None:
        self.lib = ctypes.CDLL("/System/Library/Frameworks/OpenGL.framework/OpenGL")
        attrs = (ctypes.c_int * 3)(99, 0x3200, 0)  # kCGLPFAOpenGLProfile, 3.2 Core
        pix = ctypes.c_void_p()
        npix = ctypes.c_int()
        if self.lib.CGLChoosePixelFormat(attrs, ctypes.byref(pix), ctypes.byref(npix)) != 0:
            raise RuntimeError("CGLChoosePixelFormat failed")
        self.ctx = ctypes.c_void_p()
        if self.lib.CGLCreateContext(pix, None, ctypes.byref(self.ctx)) != 0:
            raise RuntimeError("CGLCreateContext failed")
        self.lib.CGLDestroyPixelFormat(pix)
        if self.lib.CGLSetCurrentContext(self.ctx) != 0:
            raise RuntimeError("CGLSetCurrentContext failed")

        self.lib.glCreateShader.argtypes = [ctypes.c_uint]
        self.lib.glCreateShader.restype = ctypes.c_uint
        self.lib.glShaderSource.argtypes = [
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_char_p),
            ctypes.POINTER(ctypes.c_int),
        ]
        self.lib.glCompileShader.argtypes = [ctypes.c_uint]
        self.lib.glGetShaderiv.argtypes = [ctypes.c_uint, ctypes.c_uint, ctypes.POINTER(ctypes.c_int)]
        self.lib.glGetShaderInfoLog.argtypes = [
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_int),
            ctypes.c_char_p,
        ]
        self.lib.glDeleteShader.argtypes = [ctypes.c_uint]
        self.lib.glCreateProgram.restype = ctypes.c_uint
        self.lib.glAttachShader.argtypes = [ctypes.c_uint, ctypes.c_uint]
        self.lib.glDetachShader.argtypes = [ctypes.c_uint, ctypes.c_uint]
        self.lib.glLinkProgram.argtypes = [ctypes.c_uint]
        self.lib.glGetProgramiv.argtypes = [ctypes.c_uint, ctypes.c_uint, ctypes.POINTER(ctypes.c_int)]
        self.lib.glGetProgramInfoLog.argtypes = [
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_int),
            ctypes.c_char_p,
        ]
        self.lib.glDeleteProgram.argtypes = [ctypes.c_uint]

    def compile_shader(self, src: str, stage: int) -> int:
        sh = self.lib.glCreateShader(stage)
        raw = src.encode("utf-8")
        ptr = ctypes.c_char_p(raw)
        ln = ctypes.c_int(len(raw))
        self.lib.glShaderSource(sh, 1, ctypes.byref(ptr), ctypes.byref(ln))
        self.lib.glCompileShader(sh)
        status = ctypes.c_int(0)
        self.lib.glGetShaderiv(sh, self.GL_COMPILE_STATUS, ctypes.byref(status))
        if status.value != 1:
            log_len = ctypes.c_int(0)
            self.lib.glGetShaderiv(sh, self.GL_INFO_LOG_LENGTH, ctypes.byref(log_len))
            cap = max(0, min(log_len.value, 65536))
            buf = ctypes.create_string_buffer(cap + 1)
            self.lib.glGetShaderInfoLog(sh, cap, None, buf)
            msg = buf.value.decode("utf-8", errors="replace").strip()
            self.lib.glDeleteShader(sh)
            raise ValueError(msg or "GL compile failed")
        return sh

    def compile_and_link(self, vert_src: str, frag_src: str) -> None:
        vs = self.compile_shader(vert_src, self.GL_VERTEX_SHADER)
        try:
            fs = self.compile_shader(frag_src, self.GL_FRAGMENT_SHADER)
        except Exception:
            self.lib.glDeleteShader(vs)
            raise
        prog = self.lib.glCreateProgram()
        self.lib.glAttachShader(prog, vs)
        self.lib.glAttachShader(prog, fs)
        self.lib.glLinkProgram(prog)
        status = ctypes.c_int(0)
        self.lib.glGetProgramiv(prog, self.GL_LINK_STATUS, ctypes.byref(status))
        err_msg = None
        if status.value != 1:
            log_len = ctypes.c_int(0)
            self.lib.glGetProgramiv(prog, self.GL_INFO_LOG_LENGTH, ctypes.byref(log_len))
            cap = max(0, min(log_len.value, 65536))
            buf = ctypes.create_string_buffer(cap + 1)
            self.lib.glGetProgramInfoLog(prog, cap, None, buf)
            err_msg = buf.value.decode("utf-8", errors="replace").strip() or "GL link failed"
        self.lib.glDetachShader(prog, vs)
        self.lib.glDetachShader(prog, fs)
        self.lib.glDeleteShader(vs)
        self.lib.glDeleteShader(fs)
        self.lib.glDeleteProgram(prog)
        if err_msg is not None:
            raise ValueError(err_msg)


def run_glslang(validator: str, src: str, stage: str, label: str) -> None:
    suffix = ".vert" if stage == "vert" else ".frag"
    with tempfile.NamedTemporaryFile("w", suffix=suffix, encoding="utf-8", delete=True) as tmp:
        tmp.write(src)
        tmp.flush()
        proc = subprocess.run(
            [validator, "-S", stage, tmp.name],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            out = (proc.stdout + "\n" + proc.stderr).strip()
            raise ValueError(f"{label} failed glslangValidator:\n{out}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--require-glslang",
        action="store_true",
        help="Fail if glslangValidator is not installed (used in CI).",
    )
    args = parser.parse_args()

    glslang = shutil.which("glslangValidator")
    if args.require_glslang and not glslang:
        print("ERROR: glslangValidator not found in PATH", file=sys.stderr)
        return 1

    cgl: MacCglCompiler | None = None
    if sys.platform == "darwin":
        try:
            cgl = MacCglCompiler()
        except Exception as exc:
            if not glslang:
                print(f"ERROR: neither glslangValidator nor macOS CGL available: {exc}", file=sys.stderr)
                return 1

    if not glslang and cgl is None:
        print(
            "ERROR: no GLSL compiler available (install glslangValidator: "
            "'apt-get install glslang-tools' or 'brew install glslang')",
            file=sys.stderr,
        )
        return 1

    isf_files = sorted((REPO_ROOT / "shaders").glob("*.fs"))
    rust_glsl = sorted((REPO_ROOT / "plugins").glob("**/src/shaders/*.glsl"))
    shared_vs = (REPO_ROOT / "plugins/pluglib/src/shaders/fullscreen.vert.glsl").read_text(encoding="utf-8")

    failures: list[str] = []
    checked = 0

    for fs_path in isf_files:
        rel = fs_path.relative_to(REPO_ROOT)
        try:
            meta, body = parse_isf(fs_path)
            glsl150 = synthesize_isf_glsl150(meta, body)
            essl100 = synthesize_isf_essl100(meta, body)
            if glslang:
                run_glslang(glslang, glsl150, "frag", f"{rel} [GLSL 150]")
                run_glslang(glslang, essl100, "frag", f"{rel} [WebGL ESSL 100]")
            if cgl is not None:
                cgl.compile_and_link(ISF_VERT_150, glsl150)
            checked += 1
        except Exception as exc:
            failures.append(f"{rel}: {exc}")

    for glsl_path in rust_glsl:
        rel = glsl_path.relative_to(REPO_ROOT)
        src = glsl_path.read_text(encoding="utf-8")
        is_vert = glsl_path.name.endswith(".vert.glsl")
        try:
            if glslang:
                run_glslang(glslang, src, "vert" if is_vert else "frag", str(rel))
            if cgl is not None:
                if is_vert:
                    cgl.compile_shader(src, MacCglCompiler.GL_VERTEX_SHADER)
                else:
                    cgl.compile_and_link(shared_vs, src)
            checked += 1
        except Exception as exc:
            failures.append(f"{rel}: {exc}")

    backends = []
    if glslang:
        backends.append("glslangValidator")
    if cgl is not None:
        backends.append("macOS-CGL-OpenGL-3.2-Core")

    if failures:
        for f in failures:
            print(f"FAIL: {f}", file=sys.stderr)
        return 1

    print(f"OK: validated {checked} shaders ({len(isf_files)} ISF + {len(rust_glsl)} embedded GLSL) via {', '.join(backends)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
