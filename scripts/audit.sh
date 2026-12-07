#!/usr/bin/env bash
# Private-to-Public Promotion Gate for video-feedback-tools.
#
# Runs deterministic security, FFI safety, shader, script, workflow, and tool checks.
# Locally (`make audit`), missing optional external scanners print install hints;
# in CI (`STRICT_AUDIT=1`), every scanner is required and any missing tool fails hard.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
STRICT="${STRICT_AUDIT:-0}"

# Ensure Windows cross-build target dir does not leak into native cargo checks.
unset CARGO_TARGET_DIR

PASS_COUNT=0
SKIP_COUNT=0
MISSING_HINTS=()

section() {
    echo ""
    echo "==> $1"
}

pass() {
    echo "    [PASS] $1"
    PASS_COUNT=$((PASS_COUNT + 1))
}

skip_or_fail() {
    local tool="$1"
    local hint="$2"
    if [ "$STRICT" = "1" ]; then
        echo "    [FAIL] Required scanner '$tool' is not installed (STRICT_AUDIT=1)." >&2
        echo "           Install: $hint" >&2
        exit 1
    fi
    echo "    [SKIP] '$tool' not installed locally — install with: $hint"
    SKIP_COUNT=$((SKIP_COUNT + 1))
    MISSING_HINTS+=("$tool: $hint")
}

CLIPPY_FLAGS=(
    -D warnings
    -D clippy::unwrap_used
    -D clippy::expect_used
    -D clippy::panic
    -D clippy::undocumented_unsafe_blocks
    -D clippy::missing_transmute_annotations
)

# 1. Rust strictness & tests
section "1/6 Rust FFI & plugin strict clippy"
if [ "$(uname -s)" = "Darwin" ] && [ -z "${SDKROOT:-}" ]; then
    SDKROOT="$(xcrun --show-sdk-path)"
    export SDKROOT
fi
cargo clippy --manifest-path "$ROOT/vendor/ffgl-rs/Cargo.toml" -p ffgl-core --all-targets -- "${CLIPPY_FLAGS[@]}"
pass "ffgl-core clippy (0 unwrap/expect/panic/undocumented-unsafe)"

cargo clippy --manifest-path "$ROOT/plugins/Cargo.toml" --workspace --lib -- "${CLIPPY_FLAGS[@]}"
pass "plugins workspace clippy (0 unwrap/expect/panic/undocumented-unsafe)"

section "2/6 Rust unit & FFI boundary tests"
cargo test --manifest-path "$ROOT/vendor/ffgl-rs/Cargo.toml" -p ffgl-core
pass "ffgl-core unit tests"

cargo test --manifest-path "$ROOT/plugins/Cargo.toml" --workspace
pass "plugins workspace unit tests"

# 2. Shader validation
section "3/6 ISF & embedded GLSL shader validation"
SHADER_ARGS=()
if [ "$STRICT" = "1" ]; then
    SHADER_ARGS+=(--require-glslang)
fi
python3 "$ROOT/scripts/validate-shaders.py" "${SHADER_ARGS[@]}"
pass "All ISF (.fs) and embedded (.glsl) shaders validated"

# 3. Shell syntax, workflow policy, & Python/Node tool unit tests
section "4/6 Built-in supply-chain policy & Python/Node unit tests"
bash -n "$ROOT"/scripts/*.sh
pass "Shell script syntax check (bash -n scripts/*.sh)"

python3 - "$ROOT" <<'PY'
import json
import pathlib
import re
import sys

root = pathlib.Path(sys.argv[1])

# Verify release profiles never revert to panic = "abort"
for cargo_toml in (root / "plugins" / "Cargo.toml", root / "vendor" / "ffgl-rs" / "Cargo.toml"):
    txt = cargo_toml.read_text(encoding="utf-8")
    if re.search(r'^\s*panic\s*=\s*"abort"', txt, flags=re.M):
        sys.exit(f"Policy violation: {cargo_toml} sets panic = \"abort\" (breaks catch_unwind FFI barrier)")
    if not re.search(r'^\s*panic\s*=\s*"unwind"', txt, flags=re.M):
        sys.exit(f"Policy violation: {cargo_toml} must explicitly set panic = \"unwind\" in [profile.release]")

# Verify all GitHub Actions workflows enforce least privilege and 40-char SHA pins
workflows = sorted((root / ".github" / "workflows").glob("*.yml"))
if not workflows:
    sys.exit("Policy violation: no .github/workflows/*.yml found")

uses_re = re.compile(r"^\s*(?:-\s*)?uses:\s*([^\s#]+)", re.M)
sha_pin_re = re.compile(r"^[^@]+@[0-9a-f]{40}$")

for wf in workflows:
    txt = wf.read_text(encoding="utf-8")
    if not re.search(r"^permissions:\s*\n\s+contents:\s*read\b", txt, flags=re.M):
        sys.exit(f"Policy violation: {wf.name} is missing top-level 'permissions: contents: read'")
    for match in uses_re.finditer(txt):
        target = match.group(1).strip("'\"")
        if target.startswith("./"):
            continue  # local reusable workflow in same repo/commit
        if not sha_pin_re.match(target):
            sys.exit(
                f"Policy violation in {wf.name}: external action '{target}' is not pinned to a 40-char commit SHA"
            )

# Verify preview/package-lock.json does not reintroduce vulnerable mathjs
lock_path = root / "preview" / "package-lock.json"
lock_data = json.loads(lock_path.read_text(encoding="utf-8"))
for pkg_key in lock_data.get("packages", {}):
    if "mathjs" in pkg_key:
        sys.exit(f"Policy violation: {lock_path} contains banned package '{pkg_key}'")
PY
pass "Release panic=unwind, workflow SHA-pinning, least-privilege permissions, and preview lockfile policy"

python3 -m unittest discover -s "$ROOT/tools/tests" -v
pass "Python/Node security & tool unit tests"

# 4. Rust dependency & license advisories
section "5/6 Dependency & license audits (Rust, Node, Python)"
if cargo audit --version >/dev/null 2>&1; then
    cargo audit --file "$ROOT/plugins/Cargo.lock"
    pass "cargo audit (plugins/Cargo.lock)"
else
    skip_or_fail "cargo-audit" "brew install cargo-audit"
fi

if cargo deny --version >/dev/null 2>&1; then
    cargo deny --manifest-path "$ROOT/plugins/Cargo.toml" check
    pass "cargo deny check (advisories, licenses, bans, sources)"
else
    skip_or_fail "cargo-deny" "brew install cargo-deny"
fi

if command -v npm >/dev/null 2>&1; then
    if [ "$STRICT" = "1" ]; then
        npm audit --prefix "$ROOT/preview" --audit-level=high
        pass "npm audit --prefix preview --audit-level=high"
    elif npm audit --prefix "$ROOT/preview" --audit-level=high >/dev/null 2>&1; then
        pass "npm audit --prefix preview --audit-level=high"
    else
        # Distinguish offline/proxy-restricted environments from real vulnerabilities
        AUDIT_OUT="$(npm audit --prefix "$ROOT/preview" --audit-level=high 2>&1 || true)"
        if echo "$AUDIT_OUT" | grep -qiE "ENOTFOUND|EAI_AGAIN|ECONNREFUSED|EPERM|network|fetch failed|audit endpoint returned an error|not allowed by policy"; then
            echo "    [SKIP] npm audit skipped (offline / no network access to registry.npmjs.org)"
            SKIP_COUNT=$((SKIP_COUNT + 1))
        else
            echo "$AUDIT_OUT" >&2
            exit 1
        fi
    fi
else
    skip_or_fail "npm" "brew install node"
fi

if command -v pip-audit >/dev/null 2>&1 && command -v uv >/dev/null 2>&1; then
    for py_proj in "$ROOT/tools/shader-harness" "$ROOT/tools/avc-query"; do
        TMP_REQ="$(mktemp)"
        uv export --frozen --no-hashes --no-emit-project --directory "$py_proj" > "$TMP_REQ"
        if grep -qE '^[A-Za-z0-9_.-]+==' "$TMP_REQ"; then
            pip-audit --no-deps --disable-pip -r "$TMP_REQ"
        fi
        rm -f "$TMP_REQ"
    done
    pass "pip-audit (tools/shader-harness & tools/avc-query lockfiles)"
else
    skip_or_fail "pip-audit" "brew install pip-audit uv"
fi

# 5. Static scanners for shell, GitHub Actions, and secrets
section "6/6 Shell, CI workflow, and secret scanners"
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck "$ROOT"/scripts/*.sh
    pass "shellcheck scripts/*.sh"
else
    skip_or_fail "shellcheck" "brew install shellcheck"
fi

if command -v actionlint >/dev/null 2>&1; then
    (cd "$ROOT" && actionlint)
    pass "actionlint"
else
    skip_or_fail "actionlint" "brew install actionlint"
fi

if command -v zizmor >/dev/null 2>&1; then
    zizmor "$ROOT/.github/workflows"
    pass "zizmor .github/workflows"
else
    skip_or_fail "zizmor" "brew install zizmor"
fi

if command -v gitleaks >/dev/null 2>&1; then
    gitleaks detect --source "$ROOT" --no-banner
    pass "gitleaks detect"
else
    skip_or_fail "gitleaks" "brew install gitleaks"
fi

echo ""
echo "=================================================================="
echo "Promotion Gate PASSED: $PASS_COUNT check(s) succeeded, $SKIP_COUNT optional local check(s) skipped."
if [ "${#MISSING_HINTS[@]}" -gt 0 ]; then
    echo "To enable all optional local scanners (mandatory in CI):"
    echo "  brew install cargo-audit cargo-deny glslang shellcheck actionlint zizmor gitleaks pip-audit"
fi
echo "=================================================================="
