#!/usr/bin/env bash
# Build a single plugin from plugins.json
# Usage: ./scripts/build-plugin.sh <plugin_name>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REGISTRY="$PROJECT_DIR/plugins.json"

# WSL → Windows cross-build. WIN_USER is your Windows account name (detected via
# cmd.exe when unset); the checkout can live anywhere in WSL.
if [ "$(uname -s)" != "Darwin" ]; then
    WIN_USER="${WIN_USER:-${WSL_USER:-$(cmd.exe /c 'echo %USERNAME%' 2>/dev/null | tr -d '\r')}}"
    : "${WIN_USER:?could not detect your Windows user name; set WIN_USER}"
    WIN_CARGO_BIN="${WIN_CARGO_BIN:-C:\\Users\\${WIN_USER}\\scoop\\apps\\rustup\\current\\.cargo\\bin}"
    WIN_SCOOP="${WIN_SCOOP:-C:\\Users\\${WIN_USER}\\scoop\\shims}"
    WIN_TARGET="C:\\Users\\${WIN_USER}\\.cargo-target\\ffgl-rs"
    WIN_PROJECT="$(wslpath -w "$PROJECT_DIR")"
    TARGET_DIR="/mnt/c/Users/${WIN_USER}/.cargo-target/ffgl-rs/release"
fi

NAME="${1:?Usage: build-plugin.sh <plugin_name>}"

# Read plugin config from registry
PLUGIN_JSON=$(python3 -c "
import json, sys
plugins = {p['name']: p for p in json.load(open('$REGISTRY'))['plugins']}
p = plugins.get('$NAME')
if not p:
    print(f'Unknown plugin: $NAME', file=sys.stderr)
    sys.exit(1)
import json as j
print(j.dumps(p))
")

PTYPE=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['type'])")
PDLL=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['dll'])")

# macOS: native cargo, no cmd.exe. Each build is staged as build/macos/<stem>.dylib
# for scripts/deploy-mac.sh to wrap in a bundle.
if [ "$(uname -s)" = "Darwin" ]; then
    STEM="${PDLL%.dll}"
    MAC_OUT="$PROJECT_DIR/build/macos"
    mkdir -p "$MAC_OUT"
    # bindgen (ffgl-core) needs the SDK headers
    export SDKROOT="${SDKROOT:-$(xcrun --show-sdk-path)}"

    if [ "$PTYPE" = "isf" ]; then
        PSHADER=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['shader'])")
        PDISPLAY=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d.get('display_name', d['name']))")
        echo "==> Building ISF plugin: $NAME ($PSHADER) as '$PDISPLAY'"
        (cd "$PROJECT_DIR/vendor/ffgl-rs" && \
            ISF_SOURCE="$PROJECT_DIR/$PSHADER" ISF_NAME="$PDISPLAY" cargo build --release -p ffgl-isf)
        cp "$PROJECT_DIR/vendor/ffgl-rs/target/release/libffgl_isf.dylib" "$MAC_OUT/$STEM.dylib"
    elif [ "$PTYPE" = "rust" ]; then
        PCRATE=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['crate'])")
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

if [ "$PTYPE" = "isf" ]; then
    PSHADER=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['shader'])")
    PDISPLAY=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d.get('display_name', d['name']))")
    # pushd maps the \\wsl$ share to Z:, so the Linux path is reachable under Z:.
    WIN_ISF_SRC="Z:$(echo "$PROJECT_DIR/$PSHADER" | tr '/' '\\')"

    echo "==> Building ISF plugin: $NAME ($PSHADER) as '$PDISPLAY'"
    cd /mnt/c && cmd.exe /c \
        "pushd ${WIN_PROJECT}\\vendor\\ffgl-rs&&set PATH=${WIN_CARGO_BIN};${WIN_SCOOP};%PATH%&&set ISF_SOURCE=${WIN_ISF_SRC}&&set ISF_NAME=${PDISPLAY}&&set CARGO_TARGET_DIR=${WIN_TARGET}&&cargo build --release -p ffgl-isf"

    cp "${TARGET_DIR}/ffgl_isf.dll" "${TARGET_DIR}/${PDLL}"
    echo "==> Built: ${TARGET_DIR}/${PDLL}"

elif [ "$PTYPE" = "rust" ]; then
    PCRATE=$(echo "$PLUGIN_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['crate'])")

    echo "==> Building Rust plugin: $NAME (crate: $PCRATE)"
    cd /mnt/c && cmd.exe /c \
        "pushd ${WIN_PROJECT}\\plugins&&set PATH=${WIN_CARGO_BIN};${WIN_SCOOP};%PATH%&&set CARGO_TARGET_DIR=${WIN_TARGET}&&cargo build --release -p ${PCRATE}"

    echo "==> Built: ${TARGET_DIR}/${PDLL}"
else
    echo "Unknown plugin type: $PTYPE" >&2
    exit 1
fi
