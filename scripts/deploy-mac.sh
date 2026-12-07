#!/usr/bin/env bash
# Deploy one built plugin (build/macos/<stem>.dylib) into Resolume's Extra Effects on macOS.
# Usage: ./scripts/deploy-mac.sh <plugin_name>
#
# Plugins become <stem>.bundle/Contents/{MacOS/<stem>,Info.plist}, ad-hoc signed.
# Shared cores ("shared_lib": true in plugins.json) are copied loose as lib<stem>.dylib
# beside the bundles: pluglib's loader steps out of the bundle to find them there, so
# every Write/Tap/Read pair dlopens the same file and shares one registry.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REGISTRY="$PROJECT_DIR/plugins.json"
MAC_OUT="$PROJECT_DIR/build/macos"
RESOLUME_DIR="${RESOLUME_DIR:-$HOME/Documents/Resolume Avenue/Extra Effects}"

NAME="${1:?Usage: deploy-mac.sh <plugin_name>}"
if [[ ! "$NAME" =~ ^[a-zA-Z0-9_-]+$ ]]; then
    echo "==> ERROR: invalid plugin name '$NAME'" >&2
    exit 1
fi

read -r STEM SHARED < <(python3 -c '
import json, sys
reg_path, name = sys.argv[1], sys.argv[2]
with open(reg_path, encoding="utf-8") as fh:
    p = {p["name"]: p for p in json.load(fh)["plugins"]}.get(name)
if not p:
    sys.exit(f"Unknown plugin: {name}")
print(p["dll"].removesuffix(".dll"), int(p.get("shared_lib", False)))
' "$REGISTRY" "$NAME")

# STEM names what gets replaced in Extra Effects below; refuse anything unexpected.
if [[ ! "$STEM" =~ ^[a-z0-9_]+$ ]]; then
    echo "==> ERROR: bad plugin stem '$STEM' for $NAME" >&2
    exit 1
fi

LIB="$MAC_OUT/$STEM.dylib"
if [ ! -f "$LIB" ]; then
    echo "==> ERROR: $LIB not found. Run 'make build PLUGIN=$NAME' first." >&2
    exit 1
fi

mkdir -p "$RESOLUME_DIR"

if [ "$SHARED" = "1" ]; then
    DEST_DYLIB="$RESOLUME_DIR/lib$STEM.dylib"
    cp "$LIB" "$DEST_DYLIB"
    install_name_tool -id "@loader_path/lib$STEM.dylib" "$DEST_DYLIB"
    codesign --force -s - "$DEST_DYLIB"
    echo "==> Deployed lib$STEM.dylib (shared core) to $RESOLUME_DIR/"
    exit 0
fi

# A previous deploy is moved aside into the build tree, never deleted in place.
BUNDLE="$RESOLUME_DIR/$STEM.bundle"
if [ -e "$BUNDLE" ]; then
    mkdir -p "$MAC_OUT/replaced"
    REPLACED="$(mktemp -d "$MAC_OUT/replaced/$(date +%Y%m%d-%H%M%S)-XXXX")"
    mv "$BUNDLE" "$REPLACED/"
fi
mkdir -p "$BUNDLE/Contents/MacOS"
cp "$LIB" "$BUNDLE/Contents/MacOS/$STEM"
install_name_tool -id "@loader_path/$STEM" "$BUNDLE/Contents/MacOS/$STEM"
cat > "$BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>$STEM</string>
    <key>CFBundleIdentifier</key>
    <string>com.github.wday.video-feedback-tools.${STEM//_/-}</string>
    <key>CFBundleName</key>
    <string>$STEM</string>
    <key>CFBundlePackageType</key>
    <string>BNDL</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
</dict>
</plist>
EOF
codesign --force -s - "$BUNDLE"
echo "==> Deployed $STEM.bundle to $RESOLUME_DIR/"
