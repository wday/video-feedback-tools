#!/usr/bin/env bash
# Build a single plugin from plugins.json
# Usage: ./scripts/build-plugin.sh <plugin_name>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REGISTRY="$PROJECT_DIR/plugins.json"

NAME="${1:?Usage: build-plugin.sh <plugin_name>}"
if [[ ! "$NAME" =~ ^[a-zA-Z0-9_-]+$ ]]; then
    echo "==> ERROR: invalid plugin name '$NAME'" >&2
    exit 1
fi

# Read plugin config from registry via sys.argv (never interpolate into Python source).
PLUGIN_JSON="$(python3 -c '
import json, sys
reg_path, name = sys.argv[1], sys.argv[2]
with open(reg_path, encoding="utf-8") as fh:
    plugins = {p["name"]: p for p in json.load(fh)["plugins"]}
p = plugins.get(name)
if not p:
    print(f"Unknown plugin: {name}", file=sys.stderr)
    sys.exit(1)
print(json.dumps(p))
' "$REGISTRY" "$NAME")"

PTYPE="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["type"])' "$PLUGIN_JSON")"
PDLL="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["dll"])' "$PLUGIN_JSON")"

if [[ ! "$PDLL" =~ ^[a-zA-Z0-9_-]+\.dll$ ]]; then
    echo "==> ERROR: invalid dll filename '$PDLL' for plugin '$NAME'" >&2
    exit 1
fi

# macOS: native cargo, no Windows interop. Each build is staged as build/macos/<stem>.dylib
# for scripts/deploy-mac.sh to wrap in a bundle.
if [ "$(uname -s)" = "Darwin" ]; then
    STEM="${PDLL%.dll}"
    MAC_OUT="$PROJECT_DIR/build/macos"
    mkdir -p "$MAC_OUT"
    # bindgen (ffgl-core) needs the SDK headers
    if [ -z "${SDKROOT:-}" ]; then
        SDKROOT="$(xcrun --show-sdk-path)"
    fi
    export SDKROOT

    if [ "$PTYPE" = "isf" ]; then
        PSHADER="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["shader"])' "$PLUGIN_JSON")"
        PDISPLAY="$(python3 -c 'import json, sys; d = json.loads(sys.argv[1]); print(d.get("display_name", d["name"]))' "$PLUGIN_JSON")"
        if [[ ! "$PSHADER" =~ ^[a-zA-Z0-9_./-]+$ ]] || [[ "$PSHADER" == *..* ]]; then
            echo "==> ERROR: invalid shader path '$PSHADER'" >&2
            exit 1
        fi
        echo "==> Building ISF plugin: $NAME ($PSHADER) as '$PDISPLAY'"
        (cd "$PROJECT_DIR/vendor/ffgl-rs" && \
            ISF_SOURCE="$PROJECT_DIR/$PSHADER" ISF_NAME="$PDISPLAY" cargo build --release -p ffgl-isf)
        cp "$PROJECT_DIR/vendor/ffgl-rs/target/release/libffgl_isf.dylib" "$MAC_OUT/$STEM.dylib"
    elif [ "$PTYPE" = "rust" ]; then
        PCRATE="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["crate"])' "$PLUGIN_JSON")"
        if [[ ! "$PCRATE" =~ ^[a-zA-Z0-9_-]+$ ]]; then
            echo "==> ERROR: invalid crate name '$PCRATE'" >&2
            exit 1
        fi
        echo "==> Building Rust plugin: $NAME (crate: $PCRATE)"
        (cd "$PROJECT_DIR/plugins" && cargo build --release -p "$PCRATE")
        cp "$PROJECT_DIR/plugins/target/release/lib$STEM.dylib" "$MAC_OUT/$STEM.dylib"
    else
        echo "Unknown plugin type: $PTYPE" >&2
        exit 1
    fi
    echo "==> Built: $MAC_OUT/$STEM.dylib"
    exit 0
fi

# WSL -> Windows cross-build: invoke cargo.exe directly via WSLENV rather than cmd.exe /c
# so no shell/cmd metacharacter interpretation occurs on paths or display names.
WIN_USER="${WIN_USER:-${WSL_USER:-$(cmd.exe /c 'echo %USERNAME%' 2>/dev/null | tr -d '\r')}}"
: "${WIN_USER:?could not detect your Windows user name; set WIN_USER}"
if [[ ! "$WIN_USER" =~ ^[a-zA-Z0-9_.\ -]+$ ]] || [[ "$WIN_USER" == *..* ]]; then
    echo "==> ERROR: unsafe WIN_USER '$WIN_USER'" >&2
    exit 1
fi

WIN_CARGO_BIN="${WIN_CARGO_BIN:-C:\\Users\\${WIN_USER}\\scoop\\apps\\rustup\\current\\.cargo\\bin}"
WIN_SCOOP="${WIN_SCOOP:-C:\\Users\\${WIN_USER}\\scoop\\shims}"
WIN_TARGET="C:\\Users\\${WIN_USER}\\.cargo-target\\ffgl-rs"
TARGET_DIR="/mnt/c/Users/${WIN_USER}/.cargo-target/ffgl-rs/release"

WIN_CARGO_DIR="$(wslpath -u "$WIN_CARGO_BIN")"
WIN_SCOOP_DIR="$(wslpath -u "$WIN_SCOOP")"
if [ -x "$WIN_CARGO_DIR/cargo.exe" ]; then
    CARGO_EXE="$WIN_CARGO_DIR/cargo.exe"
else
    CARGO_EXE="cargo.exe"
fi

if [ "$PTYPE" = "isf" ]; then
    PSHADER="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["shader"])' "$PLUGIN_JSON")"
    PDISPLAY="$(python3 -c 'import json, sys; d = json.loads(sys.argv[1]); print(d.get("display_name", d["name"]))' "$PLUGIN_JSON")"
    if [[ ! "$PSHADER" =~ ^[a-zA-Z0-9_./-]+$ ]] || [[ "$PSHADER" == *..* ]]; then
        echo "==> ERROR: invalid shader path '$PSHADER'" >&2
        exit 1
    fi
    WIN_ISF_SRC="$(wslpath -w "$PROJECT_DIR/$PSHADER")"

    echo "==> Building ISF plugin: $NAME ($PSHADER) as '$PDISPLAY'"
    (
        cd "$PROJECT_DIR/vendor/ffgl-rs"
        PATH="$WIN_CARGO_DIR:$WIN_SCOOP_DIR:$PATH" \
        CARGO_TARGET_DIR="$WIN_TARGET" \
        ISF_SOURCE="$WIN_ISF_SRC" \
        ISF_NAME="$PDISPLAY" \
        WSLENV="CARGO_TARGET_DIR:ISF_SOURCE:ISF_NAME${WSLENV:+:$WSLENV}" \
        "$CARGO_EXE" build --release -p ffgl-isf
    )

    cp "${TARGET_DIR}/ffgl_isf.dll" "${TARGET_DIR}/${PDLL}"
    echo "==> Built: ${TARGET_DIR}/${PDLL}"

elif [ "$PTYPE" = "rust" ]; then
    PCRATE="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["crate"])' "$PLUGIN_JSON")"
    if [[ ! "$PCRATE" =~ ^[a-zA-Z0-9_-]+$ ]]; then
        echo "==> ERROR: invalid crate name '$PCRATE'" >&2
        exit 1
    fi

    echo "==> Building Rust plugin: $NAME (crate: $PCRATE)"
    (
        cd "$PROJECT_DIR/plugins"
        PATH="$WIN_CARGO_DIR:$WIN_SCOOP_DIR:$PATH" \
        CARGO_TARGET_DIR="$WIN_TARGET" \
        WSLENV="CARGO_TARGET_DIR${WSLENV:+:$WSLENV}" \
        "$CARGO_EXE" build --release -p "$PCRATE"
    )

    echo "==> Built: ${TARGET_DIR}/${PDLL}"
else
    echo "Unknown plugin type: $PTYPE" >&2
    exit 1
fi
