#!/bin/sh
# Development on macOS or Linux: build the Rust core for this machine and generate the C# bindings, so that
# JobTracker.ViewModels builds and its tests run here. (The app itself only builds on Windows: build-core.ps1.)
#
#   scripts/build-core.sh [--release]
#
# Output (git-ignored): Core/Generated/jobtracker_ffi.cs, Core/native/host/<the library and the CLI>.
# CARGO_TARGET_DIR is honoured (git worktrees can share one build cache); UNIFFI_BINDGEN_CS names an existing
# generator binary to use instead of installing one under .tools/.
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
PROFILE=debug
FLAG=
if [ "${1:-}" = "--release" ]; then PROFILE=release; FLAG=--release; fi

cd "$ROOT"
cargo build $FLAG -p jobtracker-ffi -p jobtracker-cli
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}/$PROFILE
case "$(uname -s)" in
  Darwin) LIB=libjobtracker_ffi.dylib ;;
  *) LIB=libjobtracker_ffi.so ;;
esac

# uniffi-bindgen-cs tags are vX.Y.Z+v<uniffi-rs version>; the workspace uses uniffi 0.28.3. Upgrade both together.
GEN=${UNIFFI_BINDGEN_CS:-$HERE/.tools/bin/uniffi-bindgen-cs}
if [ ! -x "$GEN" ]; then
  cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs \
    --tag "v0.9.2+v0.28.3" --root "$HERE/.tools"
fi
mkdir -p "$HERE/Core/Generated" "$HERE/Core/native/host"
"$GEN" --library "$TARGET/$LIB" --config "$ROOT/core/crates/ffi/uniffi.toml" --out-dir "$HERE/Core/Generated" 2>&1 \
  | grep -v CSharpier || true
cp "$TARGET/$LIB" "$TARGET/jobtracker" "$HERE/Core/native/host/"
echo "Core ($PROFILE) ready: $HERE/Core"
