#!/bin/sh
# Build the Rust FFI crate for the host architecture, generate the Swift bindings and package the static library
# as apps/macos/Core/JobTrackerCore.xcframework (+ Core/Generated/JobTrackerCore.swift, compiled into the app).
#
#   apps/macos/scripts/build-core.sh            # debug build of the Rust core (default)
#   apps/macos/scripts/build-core.sh --release  # optimised build (use for profiling / packaging)
#
# Re-run it after any change under core/. Both outputs are git-ignored.
set -eu

PROFILE=debug
for arg in "$@"; do
    case "$arg" in
        --release) PROFILE=release ;;
        --debug) PROFILE=debug ;;
        -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

HERE=$(cd "$(dirname "$0")" && pwd)
MACOS=$(cd "$HERE/.." && pwd)
ROOT=$(cd "$MACOS/../.." && pwd)
OUT="$MACOS/Core"

# Xcode script phases run with a minimal PATH.
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

case "$(uname -m)" in
    arm64) TARGET=aarch64-apple-darwin ;;
    x86_64) TARGET=x86_64-apple-darwin ;;
    *) echo "unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

# Without this the bundled C dependencies (sqlite, ...) target the host SDK and ld warns when linking the app.
export MACOSX_DEPLOYMENT_TARGET=13.0

cd "$ROOT"
if [ "$PROFILE" = release ]; then
    cargo build -p jobtracker-ffi --release --target "$TARGET"
else
    cargo build -p jobtracker-ffi --target "$TARGET"
fi
LIB="$ROOT/target/$TARGET/$PROFILE/libjobtracker_ffi.a"

WORK="$OUT/.build"
rm -rf "$WORK" && mkdir -p "$WORK/generated" "$WORK/headers" "$WORK/lib"
cargo run -q -p jobtracker-ffi --bin uniffi-bindgen -- generate --library "$LIB" \
    --language swift --out-dir "$WORK/generated"

cp "$WORK/generated/JobTrackerCoreFFI.h" "$WORK/headers/"
cp "$WORK/generated/JobTrackerCoreFFI.modulemap" "$WORK/headers/module.modulemap"
# Only the .a in the library folder, so nothing can pick a .dylib instead.
cp "$LIB" "$WORK/lib/"

rm -rf "$OUT/JobTrackerCore.xcframework"
xcodebuild -create-xcframework -library "$WORK/lib/libjobtracker_ffi.a" -headers "$WORK/headers" \
    -output "$OUT/JobTrackerCore.xcframework" >/dev/null

mkdir -p "$OUT/Generated"
cp "$WORK/generated/JobTrackerCore.swift" "$OUT/Generated/JobTrackerCore.swift"
rm -rf "$WORK"

echo "built $PROFILE core for $TARGET:"
echo "  $OUT/JobTrackerCore.xcframework"
echo "  $OUT/Generated/JobTrackerCore.swift"
