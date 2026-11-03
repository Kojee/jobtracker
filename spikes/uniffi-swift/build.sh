#!/bin/sh
# Build the Rust core, regenerate Swift bindings and lay them out for SwiftPM. Run from anywhere.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
cd "$ROOT"
cargo build -p jobtracker-ffi
cargo run -q -p jobtracker-ffi --bin uniffi-bindgen -- generate \
    --library target/debug/libjobtracker_ffi.dylib --language swift --out-dir spikes/uniffi-swift/Generated
G="$HERE/Generated"
mkdir -p "$HERE/Sources/JobTrackerCore" "$HERE/Sources/JobTrackerCoreFFI"
cp "$G/JobTrackerCore.swift" "$HERE/Sources/JobTrackerCore/"
cp "$G/JobTrackerCoreFFI.h" "$HERE/Sources/JobTrackerCoreFFI/"
# SwiftPM wants module.modulemap; add the link directive so the static lib is linked automatically.
awk '/^}$/ { print "    link \"jobtracker_ffi\"" } { print }' "$G/JobTrackerCoreFFI.modulemap" > "$HERE/Sources/JobTrackerCoreFFI/module.modulemap"
# SwiftPM prefers the .dylib when both sit in the -L dir; hide it so the binary is self-contained.
# (Comment the next line out to test dynamic linking instead.)
mkdir -p "$ROOT/target/debug/static-only" && cp "$ROOT/target/debug/libjobtracker_ffi.a" "$ROOT/target/debug/static-only/"
cd "$HERE" && swift build && echo "built: $(swift build --show-bin-path)/spike"
