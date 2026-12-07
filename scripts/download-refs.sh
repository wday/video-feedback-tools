#!/usr/bin/env bash
# Download reference PDFs cited in CREDITS.md with strict TLS and SHA-256 verification.
# These are not committed to the repo to avoid licensing issues.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
DIR="$(cd "$SCRIPT_DIR/.." && pwd)/docs/references"
mkdir -p "$DIR"

sha256_file() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    elif command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    else
        python3 -c 'import hashlib, pathlib, sys; print(hashlib.sha256(pathlib.Path(sys.argv[1]).read_bytes()).hexdigest())' "$1"
    fi
}

fetch_verified() {
    local url="$1"
    local filename="$2"
    local expected_sha256="$3"
    local tmp
    tmp="$(mktemp "$DIR/.download.XXXXXX")"

    if ! curl --fail --proto '=https' --tlsv1.2 -sSL "$url" -o "$tmp"; then
        rm -f "$tmp"
        echo "ERROR: failed to download $filename from $url" >&2
        return 1
    fi

    local actual_sha256
    actual_sha256="$(sha256_file "$tmp")"
    if [ "$actual_sha256" != "$expected_sha256" ]; then
        rm -f "$tmp"
        echo "ERROR: SHA-256 mismatch for $filename" >&2
        echo "  expected: $expected_sha256" >&2
        echo "  actual:   $actual_sha256" >&2
        return 1
    fi

    mv "$tmp" "$DIR/$filename"
    echo "  $filename (SHA-256 verified)"
}

echo "Downloading references to $DIR"

fetch_verified \
    "https://jcgt.org/published/0009/03/02/paper.pdf" \
    "hash-functions-gpu-rendering-jcgt-2020.pdf" \
    "76ef5212e4b267e28e6a588f32552cf9d6809f6a1ece9900d0bd3a2a976df70e"

fetch_verified \
    "https://cs.nyu.edu/~perlin/paper445.pdf" \
    "perlin-improving-noise-2002.pdf" \
    "a5f7b97046d71fe86ba5f92a04c13b31b1f79ffdbc9b107cd7a8a9d417aa2594"

fetch_verified \
    "https://citeseerx.ist.psu.edu/document?repid=rep1&type=pdf&doi=c57dfd79e1a887408d56d60a7a89055b367bcab6" \
    "knutsson-westin-normalized-convolution-1993.pdf" \
    "63648a0adcefec528031d51b608257c36d22708d9418301f9e5d38061f6cebf4"

echo ""
echo "Manual downloads (ACM blocks automated requests, but open access in browser):"
echo "  Perlin, 'An Image Synthesizer' (SIGGRAPH 1985)"
echo "    https://dl.acm.org/doi/epdf/10.1145/325165.325247"
echo "    -> save as: $DIR/perlin-image-synthesizer-siggraph-1985.pdf"
echo ""
echo "Done."
