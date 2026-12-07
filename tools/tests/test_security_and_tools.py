"""Unit tests for security & reliability hardening across Python/JS tools and scripts."""

from __future__ import annotations

import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = REPO_ROOT / "tools"
HARNESS_DIR = TOOLS_DIR / "shader-harness"
AVC_DIR = TOOLS_DIR / "avc-query"

for p in (str(TOOLS_DIR), str(HARNESS_DIR), str(AVC_DIR)):
    if p not in sys.path:
        sys.path.insert(0, p)

import golden_spiral  # noqa: E402
import harness  # noqa: E402
import isf_preview  # noqa: E402
import tx3d_loop  # noqa: E402
from avc_query import media, migrate, parse, query, relink, resolume  # noqa: E402


def _load_resolume_calc():
    spec = importlib.util.spec_from_file_location(
        "resolume_calc", TOOLS_DIR / "resolume-calc.py"
    )
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


resolume_calc = _load_resolume_calc()


class TestIsfPreviewSafeEval(unittest.TestCase):
    def test_valid_dimension_expressions(self):
        self.assertEqual(isf_preview.eval_isf_dim(512, 1920, 1080), 512)
        self.assertEqual(isf_preview.eval_isf_dim("$WIDTH", 1920, 1080), 1920)
        self.assertEqual(isf_preview.eval_isf_dim("$HEIGHT * 0.5", 1920, 1080), 540)
        self.assertEqual(isf_preview.eval_isf_dim("$WIDTH // 3", 1920, 1080), 640)
        self.assertEqual(
            isf_preview.eval_isf_dim("max(16, floor($WIDTH / 4))", 1920, 1080), 480
        )
        self.assertEqual(
            isf_preview.eval_isf_dim("min(1024, ceil($HEIGHT * 1.25))", 1920, 1080),
            1024,
        )

    def test_rejects_code_execution_and_invalid_expressions(self):
        malicious = [
            "__import__('os').system('echo pwned')",
            "(1).__class__.__mro__[1].__subclasses__()",
            "open('/etc/passwd').read()",
            "eval('1+1')",
            "lambda: 64",
            "[x for x in range(4)]",
            "$WIDTH ** 32",
            "$WIDTH / 0",
            "$WIDTH // 0",
            "$OTHER",
            "0",
            "-32",
            "999999",
            True,
            "",
        ]
        for payload in malicious:
            with self.subTest(payload=payload):
                with self.assertRaises(ValueError):
                    isf_preview.eval_isf_dim(payload, 320, 180)

    def test_synthesized_header_defines_this_pixel_macros(self):
        meta = {"INPUTS": [{"NAME": "inputImage", "TYPE": "image"}]}
        glsl = isf_preview.synthesize_isf_fragment(meta, "void main() { gl_FragColor = IMG_THIS_PIXEL(inputImage); }")
        self.assertIn("#define IMG_THIS_PIXEL(", glsl)
        self.assertIn("#define IMG_THIS_NORM_PIXEL(", glsl)


class TestShaderHarnessIncludes(unittest.TestCase):
    def test_valid_nested_include(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "sub").mkdir()
            (root / "sub" / "math.glsl").write_text("float sq(float x) { return x * x; }\n", encoding="utf-8")
            main_glsl = root / "main.frag.glsl"
            main_glsl.write_text('#version 150\n//#include "sub/math.glsl"\nvoid main() {}\n', encoding="utf-8")

            expanded = harness.load_shader_source(main_glsl, allowed_root=root)
            self.assertIn("#version 330", expanded)
            self.assertIn("float sq(float x)", expanded)

    def test_rejects_path_traversal_and_absolute_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            outer = Path(tmp)
            secret = outer / "secret.txt"
            secret.write_text("TOP_SECRET", encoding="utf-8")
            allowed = outer / "shaders"
            allowed.mkdir()
            bad_rel = allowed / "bad.frag.glsl"
            bad_rel.write_text('//#include "../secret.txt"\n', encoding="utf-8")

            with self.assertRaises(ValueError):
                harness.load_shader_source(bad_rel, allowed_root=allowed)

            with self.assertRaises(ValueError):
                harness._expand_includes(f'//#include "{secret}"\n', allowed, allowed_root=allowed)

    def test_rejects_direct_and_indirect_cycles(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            a = root / "a.glsl"
            b = root / "b.glsl"
            a.write_text('//#include "b.glsl"\n', encoding="utf-8")
            b.write_text('//#include "a.glsl"\n', encoding="utf-8")
            with self.assertRaises(ValueError):
                harness.load_shader_source(a, allowed_root=root)

            self_inc = root / "self.glsl"
            self_inc.write_text('//#include "self.glsl"\n', encoding="utf-8")
            with self.assertRaises(ValueError):
                harness.load_shader_source(self_inc, allowed_root=root)

    def test_rejects_diamond_amplification_dos(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            leaf = root / "lvl_8.glsl"
            leaf.write_text("// " + ("x" * 4096) + "\n", encoding="utf-8")
            for idx in range(7, -1, -1):
                nxt = f"lvl_{idx + 1}.glsl"
                (root / f"lvl_{idx}.glsl").write_text(
                    "\n".join([f'//#include "{nxt}"'] * 4) + "\n",
                    encoding="utf-8",
                )
            with self.assertRaises(ValueError):
                harness.load_shader_source(root / "lvl_0.glsl", allowed_root=root)


class TestAvcQuerySecurity(unittest.TestCase):
    def test_composition_name_rejects_traversal(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "legit.avc").write_text("<Composition/>", encoding="utf-8")
            for bad in ("../secret", "..\\secret", "sub/comp", "bad\x00name", "..", "."):
                with self.subTest(bad=bad):
                    with mock.patch.object(resolume, "composition_name", return_value=bad):
                        q = query.Query(verb="list", subject="blocks", live=True)
                        with self.assertRaises(ValueError):
                            query.resolve_scope(q, tmp)

            with mock.patch.object(resolume, "composition_name", return_value="legit"):
                q = query.Query(verb="list", subject="blocks", live=True)
                files, origin = query.resolve_scope(q, tmp)
                self.assertEqual(
                    [f.resolve() for f in files],
                    [(Path(tmp) / "legit.avc").resolve()],
                )
                self.assertIn("legit", origin)

    def test_resolume_url_scheme_and_wsl_gateway_guards(self):
        self.assertIsNone(resolume._validate_http_url("file:///etc/passwd"))
        self.assertIsNone(resolume._validate_http_url("ftp://127.0.0.1/product"))
        self.assertIsNone(resolume._validate_http_url("http://127.0.0.1:8080/api\r\nX-Inj: 1"))
        self.assertEqual(
            resolume._validate_http_url("http://127.0.0.1:8080/api/v1"),
            "http://127.0.0.1:8080/api/v1",
        )
        # Ensure _get never invokes network opener on forbidden schemes
        with mock.patch.object(resolume._OPENER, "open") as mock_open:
            self.assertIsNone(resolume._get("file:///etc", "passwd"))
            mock_open.assert_not_called()

        # On non-WSL Linux, _gateway() must return None without probing LAN gateway
        with mock.patch.dict(os.environ, {}, clear=False):
            env_clean = {
                k: v for k, v in os.environ.items() if k not in ("WSL_DISTRO_NAME", "WSL_INTEROP")
            }
            with mock.patch.dict(os.environ, env_clean, clear=True):
                with mock.patch.object(
                    resolume.pathlib.Path,
                    "read_text",
                    return_value="Linux version 6.8.0-generic (buildd@ubuntu)",
                ):
                    self.assertFalse(resolume._is_wsl())
                    self.assertIsNone(resolume._gateway())

    def test_xml_rejects_doctype_and_entities_and_handles_deep_nesting(self):
        xxe = b'<?xml version="1.0"?><!DOCTYPE foo [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><Composition>&xxe;</Composition>'
        billion_laughs = (
            b'<?xml version="1.0"?><!DOCTYPE lolz [<!ENTITY lol "lol">'
            b'<!ENTITY lol2 "&lol;&lol;&lol;&lol;">]><Composition>&lol2;</Composition>'
        )
        utf16_dtd = '<?xml version="1.0" encoding="UTF-16"?><!DOCTYPE foo><Composition/>'.encode("utf-16")

        for payload in (xxe, billion_laughs, utf16_dtd):
            with self.assertRaises(ValueError):
                parse.safe_fromstring(payload)

        # Deep nesting beyond Python's default recursion limit (1000)
        depth = 1800
        deep_xml = (
            "<Composition>"
            + ("<Group>" * depth)
            + '<Layer layerIndex="0"><Clip columnIndex="0"><Params><Param name="Name" value="DeepClip"/></Params>'
            + '<VideoTrack><PrimarySource><VideoSource type="VideoSourceFeedback"/></PrimarySource></VideoTrack>'
            + "</Clip></Layer>"
            + ("</Group>" * depth)
            + "</Composition>"
        )
        with tempfile.TemporaryDirectory() as tmp:
            avc = Path(tmp) / "deep.avc"
            avc.write_text(deep_xml, encoding="utf-8")
            blocks, sources = parse.parse_avc(avc)
            self.assertEqual(blocks, [])
            self.assertEqual(len(sources), 1)
            self.assertEqual(sources[0].clip, "DeepClip")

    def test_relink_quote_escaping_single_pass_and_atomic_apply(self):
        src_xml = (
            '<?xml version="1.0" encoding="utf-8"?>\r\n'
            '<Composition>\r\n'
            '  <CompositionInfo name="MySet v1.0.0"/>\r\n'
            '  <Params><Param name="Name" value="MySet v1.0.0"/></Params>\r\n'
            '  <VideoFormatReaderSource fileName="D:\\media\\a.mov"/>\r\n'
            '  <VideoFormatReaderSource fileName="D:\\media\\ab.mov"/>\r\n'
            '</Composition>\r\n'
        )
        # Simultaneous non-cascading swap + quote characters in destination path
        mapping = {
            "D:\\media\\a.mov": "D:\\media\\ab.mov",
            "D:\\media\\ab.mov": 'D:\\media\\bob\'s "hap" clip.mov',
        }
        rewritten, count = relink.rewrite(src_xml, mapping, "MySet v1.0.0", 'MySet "Live" v1.0.1')
        self.assertEqual(count, 2)
        # a.mov became ab.mov (did NOT cascade into bob's "hap" clip.mov!)
        self.assertIn('fileName="D:\\media\\ab.mov"', rewritten)
        self.assertIn('fileName="D:\\media\\bob&apos;s &quot;hap&quot; clip.mov"', rewritten)
        # Output parses as valid DTD-free XML
        parse.safe_fromstring(rewritten.encode("utf-8"))

        with tempfile.TemporaryDirectory() as tmp:
            src_avc = Path(tmp) / "MySet v1.0.0.avc"
            dst_avc = Path(tmp) / "MySet v1.0.1.avc"
            src_avc.write_bytes(src_xml.encode("utf-8"))
            plan = relink.RelinkPlan(
                source_avc=src_avc,
                target_avc=dst_avc,
                old_stem="MySet v1.0.0",
                new_stem="MySet v1.0.1",
                mapping=mapping,
                needs_conversion=[],
                unresolvable=[],
            )
            applied = relink.apply(plan)
            self.assertEqual(applied, 2)
            self.assertTrue(dst_avc.is_file())
            # Preserves CRLF and leaves zero leftover .tmp files
            self.assertIn(b"\r\n", dst_avc.read_bytes())
            self.assertEqual(list(Path(tmp).glob("*.tmp")), [])

    def test_migrate_crlf_manifest_and_media_collision_guard(self):
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "manifest.tsv"
            manifest.write_bytes(
                b"Source\tTargetRel\tBytes\tClass\r\n"
                b"D:\\Dropbox\\Clips\\loop.mov\tsets/loop.mov\t1024\tstage\r\n"
            )
            entries = migrate.load_manifest(manifest)
            self.assertEqual(len(entries), 1)
            self.assertEqual(entries[0].target_rel, "sets/loop.mov")
            self.assertEqual(entries[0].cls, "stage")
            self.assertFalse(entries[0].cls.endswith("\r"))

            m1 = media.Media(
                file_path="D:\\a\\clip.mp4",
                wsl_path=str(Path(tmp) / "a" / "clip.mp4"),
                name="clip.mp4",
                verdict="convert",
                width=1920,
                height=1080,
            )
            m2 = media.Media(
                file_path="D:\\b\\clip.mov",
                wsl_path=str(Path(tmp) / "b" / "clip.mov"),
                name="clip.mov",
                verdict="convert",
                width=1920,
                height=1080,
            )
            opts = media.ConvertOpts(out_dir=str(Path(tmp) / "hap_out"), dry_run=True)
            with self.assertRaises(ValueError):
                media.convert_all([m1, m2], opts)

            cmd = media.ffmpeg_cmd(m1, opts)
            self.assertIn("-nostdin", cmd)


class TestMinorToolAndNodeGuards(unittest.TestCase):
    def test_cli_zero_dimension_and_scale_guards(self):
        with self.assertRaises(ValueError):
            resolume_calc.grid_size(0.0)
        with self.assertRaises(ValueError):
            resolume_calc.grid_size(-0.25)

        arc = golden_spiral.canonical_arcs(1)[0]
        with self.assertRaises(ValueError):
            golden_spiral.sample_arc(arc, 0)
        with self.assertRaises(ValueError):
            golden_spiral.apply_origin(0.0, 0.0, 0, 1080, golden_spiral.ORIGINS["norm01-bl"])

        with self.assertRaises(ValueError):
            tx3d_loop.uniforms(tx3d_loop.DEFAULTS, 0, 270)
        with self.assertRaises(ValueError):
            tx3d_loop.main(["out.png", "--prescale=0"])

    @unittest.skipUnless(shutil.which("node"), "node not installed")
    def test_preview_js_safe_dim_eval_and_syntax(self):
        for js_file in (
            REPO_ROOT / "preview" / "isf-renderer.js",
            REPO_ROOT / "preview" / "server.js",
            REPO_ROOT / "docs" / "demos.js",
        ):
            r = subprocess.run(
                ["node", "--check", str(js_file)],
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(r.returncode, 0, msg=r.stderr)

        script = """
        const assert = require('assert');
        const { evalIsfDim } = require('./preview/isf-renderer.js');
        assert.strictEqual(evalIsfDim('$WIDTH * 0.5', 1920, 1080), 960);
        assert.strictEqual(evalIsfDim('max(1, floor($HEIGHT / 3))', 1920, 1080), 360);
        assert.throws(() => evalIsfDim('process.exit(1)', 1920, 1080));
        assert.throws(() => evalIsfDim('globalThis.constructor', 1920, 1080));
        assert.throws(() => evalIsfDim('$WIDTH / 0', 1920, 1080));
        """
        r = subprocess.run(
            ["node", "-e", script],
            cwd=str(REPO_ROOT),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(r.returncode, 0, msg=r.stderr)


if __name__ == "__main__":
    unittest.main()
