#!/bin/sh
# Xcode pre-build phase: fail early with a clear message when the Rust core has not been built, and warn when
# the Rust sources are newer than the XCFramework. Building the core stays a manual step (scripts/build-core.sh).
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
MACOS=$(cd "$HERE/.." && pwd)
ROOT=$(cd "$MACOS/../.." && pwd)
LIB="$MACOS/Core/JobTrackerCore.xcframework/Info.plist"
SWIFT="$MACOS/Core/Generated/JobTrackerCore.swift"
if [ ! -f "$LIB" ] || [ ! -f "$SWIFT" ]; then
    echo "error: Rust core not built. Run apps/macos/scripts/build-core.sh, then xcodegen generate."
    exit 1
fi
NEWER=$(find "$ROOT/core/crates" -name '*.rs' -newer "$LIB" 2>/dev/null | head -1)
if [ -n "$NEWER" ]; then
    echo "warning: Rust sources changed since the core was built ($NEWER). Re-run apps/macos/scripts/build-core.sh."
fi
