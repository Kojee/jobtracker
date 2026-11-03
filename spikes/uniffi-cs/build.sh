#!/bin/sh
# Build the Rust core, (re)install the matching C# generator if needed, regenerate the bindings, build the app.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
DOTNET=${DOTNET:-$(command -v dotnet || echo /usr/local/share/dotnet/dotnet)}
cd "$ROOT"
cargo build -p jobtracker-ffi
# uniffi-bindgen-cs tags are vX.Y.Z+v<uniffi-rs version>; ours is uniffi 0.28.3.
[ -x "$HERE/.tools/bin/uniffi-bindgen-cs" ] || cargo install uniffi-bindgen-cs \
    --git https://github.com/NordSecurity/uniffi-bindgen-cs --tag "v0.9.2+v0.28.3" --root "$HERE/.tools"
"$HERE/.tools/bin/uniffi-bindgen-cs" --library target/debug/libjobtracker_ffi.dylib \
    --config "$HERE/uniffi.toml" --out-dir "$HERE/Generated"
cd "$HERE" && "$DOTNET" build -nologo -v q
