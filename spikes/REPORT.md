# Package 9 spike report

Machine: Apple M3, macOS 15.7, Rust 1.89, uniffi 0.28.3, .NET SDK 10. Full details in each spike's scripts.

| Question | Result |
|---|---|
| UniFFI → Swift | Works, from a Swift package and from an XCFramework (`uniffi-swift/`). |
| UniFFI → C# | Works with `uniffi-bindgen-cs` tag `v0.9.2+v0.28.3` (`uniffi-cs/`). Upgrading uniffi means upgrading the generator in step. |
| Tectonic | First run: 129 s, 389 downloads, 55 MB cache (10 MB zstd). Warm compile 2.4 to 2.9 s. Decision: ship the official CLI binary as a sidecar with a pre-filled cache. |

## Swift
- C module as a `.systemLibrary` target holding the generated header and a `module.modulemap` with `link "jobtracker_ffi"`; the generated Swift file is its own target.
- Link against a folder containing only the `.a` (a `.dylib` beside it wins otherwise) plus `Security`, `SystemConfiguration`, `CoreFoundation`.
- Build Rust with `MACOSX_DEPLOYMENT_TARGET=13.0`. `make-xcframework.sh` builds the XCFramework; the app consumes it as a `binaryTarget`, "Do Not Embed". Universal builds need `lipo` first.
- Sizes: release dylib 2.4 MB, linked binary 3.0 MB (before the stubs are filled).
- Ergonomics: `u32`/`u16` become `UInt32`/`UInt16`; records had no defaults (fixed in `ffi` with `#[uniffi(default)]`); `CoreError` cases are PascalCase; panics arrive as a fileprivate error type; nothing is `Sendable` or `Identifiable`, add one-line extensions in the app.

## C#
- `cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs --tag "v0.9.2+v0.28.3"`, then `uniffi-bindgen-cs --library target/debug/libjobtracker_ffi.dylib --config core/crates/ffi/uniffi.toml --out-dir ...`.
- `namespace = "JobTracker.Core"` collided with the `Core` class from any `JobTracker.*` namespace (CS0234): now `JobTrackerCore`, with `access_modifier = "public"`.
- Records are positional with camelCase properties; `Core` is `IDisposable`.
- Windows (not tested, no machine): build `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`, ship `jobtracker_ffi.dll` beside the exe (MSIX full trust loads it without registration), one package per architecture or a bundle.

## Tectonic
- `XDG_CACHE_HOME` is ignored on macOS; use `TECTONIC_CACHE_DIR`. Pass it to the child process.
- Cold: 128.97 s wall, 2.95 s CPU, 389 files, 55 MB (packages 32 MB, format 23 MB). Lato resolves through fontspec from the downloaded packages. Warm 2.4 to 2.9 s; `--only-cached` works; a copied cache works.
- A pre-filled cache covers only what was compiled to seed it: the cover-letter template (`11pt`) needs `size11.clo`, so the seeding step must compile every template we ship, and the app must fall back to online mode for anything else.
- The `tectonic` crate builds only with pins (`tectonic =0.16.9`, `tectonic_xetex_layout 0.3.3`, `tectonic_mac_core 0.1.2`), needs `pkgconf`, ICU, freetype, graphite2, libpng (about 50 MB static via vcpkg for a self-contained build), is not reentrant, and fails on a read-only cache. Warm compile 0.97 s. Not worth it.
- Official release binaries are self-contained: 50.6 MB macOS arm64, 49.6 MB Windows x64. Re-sign with our Developer ID and hardened runtime; pin version and checksum; rebuild the cache on every Tectonic upgrade.
