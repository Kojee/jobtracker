#!/bin/sh
# Download the official, self-contained Tectonic release binary for the host architecture into
# apps/macos/Core/Tectonic/tectonic (git-ignored). The app build copies it to JobTracker.app/Contents/Helpers,
# where the core looks first (core/crates/docs/src/engine.rs), so users do not need `brew install tectonic`.
#
#   apps/macos/scripts/fetch-tectonic.sh           # no-op when the pinned version is already there
#   apps/macos/scripts/fetch-tectonic.sh --force   # download again
#
# The Homebrew binary cannot be bundled: it links Homebrew's ICU, harfbuzz and freetype dylibs.
# Upgrading: change VERSION and both checksums (the `digest` of each asset on the GitHub release), then compile
# the base CV and a cover letter with the new binary before shipping it.
set -eu

VERSION=0.16.9
SHA256_ARM64=edb67c61aba768289f6da441c9e6f523cfaff4f8b2a5708523ef29c543f8e88e
SHA256_X86_64=79d8839fa3594bfea9b2bf2ac0a0455bcc4d0de956a5e5c403107e9a72f79e86

FORCE=0
for arg in "$@"; do
    case "$arg" in
        --force) FORCE=1 ;;
        -h|--help) sed -n '2,11p' "$0"; exit 0 ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

case "$(uname -m)" in
    arm64) TRIPLE=aarch64-apple-darwin; SHA256=$SHA256_ARM64 ;;
    x86_64) TRIPLE=x86_64-apple-darwin; SHA256=$SHA256_X86_64 ;;
    *) echo "unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$(cd "$HERE/.." && pwd)/Core/Tectonic
BIN="$OUT/tectonic"
STAMP="$OUT/version"
WANT="$VERSION $TRIPLE $SHA256"

if [ "$FORCE" = 0 ] && [ -x "$BIN" ] && [ "$(cat "$STAMP" 2>/dev/null)" = "$WANT" ]; then
    echo "tectonic $VERSION ($TRIPLE) already in $OUT"
    exit 0
fi

ASSET="tectonic-$VERSION-$TRIPLE.tar.gz"
URL="https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%40$VERSION/$ASSET"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

echo "downloading $ASSET"
curl --fail --location --silent --show-error --output "$TMP/$ASSET" "$URL"
GOT=$(shasum -a 256 "$TMP/$ASSET" | cut -d' ' -f1)
if [ "$GOT" != "$SHA256" ]; then
    echo "error: checksum mismatch for $ASSET" >&2
    echo "  expected $SHA256" >&2
    echo "  got      $GOT" >&2
    exit 1
fi

tar -xzf "$TMP/$ASSET" -C "$TMP"
if [ ! -f "$TMP/tectonic" ]; then
    echo "error: $ASSET does not contain a 'tectonic' binary" >&2
    exit 1
fi

mkdir -p "$OUT"
rm -f "$BIN" "$STAMP"
cp "$TMP/tectonic" "$BIN"
chmod 755 "$BIN"
echo "$WANT" > "$STAMP"
echo "tectonic $VERSION ($TRIPLE) -> $BIN"
