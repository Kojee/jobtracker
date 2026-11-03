# JobTracker for macOS

SwiftUI app (macOS 14+, bundle id `net.marcofilippozzi.jobtracker`) over the Rust core in `core/`, linked through
UniFFI as a static library.

## Build

One-time: `brew install xcodegen` (Xcode 16 and the Rust toolchain from `rust-toolchain.toml` are assumed).

```sh
apps/macos/scripts/build-core.sh            # Rust ffi crate (debug) -> Core/JobTrackerCore.xcframework
                                            #   + Core/Generated/JobTrackerCore.swift; add --release for an optimised core
cd apps/macos
xcodegen generate                           # project.yml -> JobTracker.xcodeproj (git-ignored)
xcodebuild -scheme JobTracker -configuration Debug -derivedDataPath DerivedData build
open JobTracker.xcodeproj                   # or work in Xcode
```

Re-run `build-core.sh` after any change under `core/`. The Xcode build has a "Check Rust core" phase that fails when
the core was never built and warns when Rust sources are newer than the XCFramework; it does not run cargo itself.
Re-run `xcodegen generate` after adding or removing Swift files.

## Run against real data

```sh
cargo run -p jobtracker-cli -- --data-dir /tmp/jt-shell import-django ~/repos/job-app/data
open --env JOBTRACKER_DATA_DIR=/tmp/jt-shell apps/macos/DerivedData/Build/Products/Debug/JobTracker.app
curl http://127.0.0.1:47831/health          # the app starts the extension/MCP server at launch, stops it on quit
```

Data folder: `JOBTRACKER_DATA_DIR` (environment), else `-JOBTRACKER_DATA_DIR <path>` as a launch argument, else
`~/Library/Application Support/JobTracker`. (`open` does not pass your shell environment; use `--env`.)

Checking a screen without screen-recording permission (agents, scripts):

```sh
open -W --env JOBTRACKER_DATA_DIR=/tmp/jt-shell --env JOBTRACKER_SECTION=apply \
     --env JOBTRACKER_SNAPSHOT=/tmp/apply.png --env JOBTRACKER_SNAPSHOT_QUIT=1 path/to/JobTracker.app
```

`JOBTRACKER_SECTION` is a `SidebarItem` raw value; `JOBTRACKER_SNAPSHOT_DELAY` (seconds, default 3).

## Test

```sh
cd apps/macos
xcodebuild test -scheme JobTracker -derivedDataPath DerivedData
TEST_RUNNER_JOBTRACKER_DATA_DIR=/tmp/jt-shell xcodebuild test -scheme JobTracker -derivedDataPath DerivedData
```

The second form also runs `CoreIntegrationTests` (skipped otherwise). The test host app does not open a data
folder or start the server.

## Layout

```
project.yml                 XcodeGen spec (app + JobTrackerTests); all .swift under JobTracker/ is included
scripts/build-core.sh       Rust -> XCFramework + Swift bindings;  scripts/check-core.sh: pre-build check
Core/                       generated, git-ignored
JobTracker/App/             JobTrackerApp + AppDelegate (core lifecycle), RootView (NavigationSplitView),
                            SidebarItem (pages), CoreEnvironment (\.core), DebugLaunchOptions
JobTracker/Core/            CoreProviding (protocol views use), CoreClient (real), PreviewCore + Fixtures,
                            AppError, CoreStats (decoded statsJson), DataDirectory, CoreExtensions
JobTracker/Views/<Name>/    one folder per page, owned by one package
JobTracker/Views/Shared/    DesignTokens, StatusBadge, ErrorBanner, EmptyState, LoadingOverlay, LoadState,
                            DateFormatting, SectionPlaceholder (temporary)
JobTrackerTests/
```

## Adding a screen (packages 16 to 21)

Own `JobTracker/Views/<Name>/`. Replace the placeholder body of `<Name>View` (keep the type name: `SidebarItem`
refers to it) and add as many files as you like in that folder, then `xcodegen generate`. Read and write through
`@Environment(\.core) private var core` (`any CoreProviding`): every FFI `Core` method is there, async, off the main
thread, throwing `AppError`. Show errors inline with `ErrorBanner` or globally with `core.report(error)`; use
`LoadState`, `.loadingOverlay`, `EmptyState`, `StatusBadge`, `DateFormatting` and the tokens in `DesignTokens`
instead of literals. Call `await core.refreshStats()` after a write that changes counters (sidebar badges). Give
every view a `#Preview` with `.environment(\.core, PreviewCore())`; add fixtures to `Fixtures` in `PreviewCore.swift`
if you need them (append, do not reshape). Decode `*_json` strings with `Codable` structs kept in your own folder.
Sub-pages (a drawer, the document editor) are pushed or presented from your view; you do not need to touch
`RootView`. If the FFI lacks something, report it rather than working around it.
