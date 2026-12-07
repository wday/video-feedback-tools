#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/../preview"

if [ ! -d node_modules ]; then
    if [ -f package-lock.json ]; then
        npm ci
    else
        npm install
    fi
fi

exec node server.js "$@"
