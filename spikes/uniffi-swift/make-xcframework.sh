#!/bin/sh
# Release static library -> JobTrackerCoreFFI.xcframework (what the Xcode SwiftUI app embeds).
# Universal macOS: add `rustup target add x86_64-apple-darwin`, build both, `lipo -create` them into one .a first.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
cd "$ROOT"
# Without this the C deps (bundled sqlite) are built for the host SDK version and ld warns when the app targets older.
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build -p jobtracker-ffi --release --target aarch64-apple-darwin
LIB="$ROOT/target/aarch64-apple-darwin/release/libjobtracker_ffi.a"
cargo run -q -p jobtracker-ffi --bin uniffi-bindgen -- generate --library "$LIB" \
    --language swift --out-dir "$HERE/Generated"
H="$HERE/.build/xcf-headers"
rm -rf "$H" "$HERE/JobTrackerCoreFFI.xcframework" && mkdir -p "$H"
cp "$HERE/Generated/JobTrackerCoreFFI.h" "$H/"
cp "$HERE/Generated/JobTrackerCoreFFI.modulemap" "$H/module.modulemap"
xcodebuild -create-xcframework -library "$LIB" -headers "$H" -output "$HERE/JobTrackerCoreFFI.xcframework"
ls -la "$LIB"; du -sh "$HERE/JobTrackerCoreFFI.xcframework"
