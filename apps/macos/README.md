# JobTracker for macOS

SwiftUI app (macOS 14+, bundle id `net.marcofilippozzi.jobtracker`) over the Rust core in `core/`, linked through
UniFFI as a static library.

## Build

One-time: `brew install xcodegen` (Xcode 16 and the Rust toolchain from `rust-toolchain.toml` are assumed).

```sh
apps/macos/scripts/build-core.sh            # Rust ffi crate (debug) -> Core/JobTrackerCore.xcframework
                                            #   + Core/Generated/JobTrackerCore.swift; add --release for an optimised core
apps/macos/scripts/fetch-tectonic.sh        # once: the LaTeX engine bundled into the app -> Core/Tectonic/tectonic
cd apps/macos
xcodegen generate                           # project.yml -> JobTracker.xcodeproj (git-ignored)
xcodebuild -scheme JobTracker -configuration Debug -derivedDataPath DerivedData build
open JobTracker.xcodeproj                   # or work in Xcode
```

Re-run `build-core.sh` after any change under `core/`. The Xcode build has a "Check Rust core" phase that fails when
the core was never built and warns when Rust sources are newer than the XCFramework; it does not run cargo itself.
Re-run `xcodegen generate` after adding or removing Swift files.

Tectonic (LaTeX): the "Bundle Tectonic" build phase copies `Core/Tectonic/tectonic` (the official self-contained
release binary, version and checksum pinned in `fetch-tectonic.sh`) to `JobTracker.app/Contents/Helpers`, so the app
compiles CVs without `brew install tectonic`. The core looks for `$JOBTRACKER_TECTONIC`, then that bundled binary,
then `tectonic` on PATH, then Homebrew. Without the fetch step the build only warns and the app falls back to an
installed Tectonic. The first compile on a Mac still downloads about 55 MB of LaTeX packages into
`~/Library/Caches/Tectonic` (one to two minutes, network needed).

## Install (daily use)

From the repo root:

```sh
make install    # release core + Tectonic + app, quits a running JobTracker, copies it to /Applications
make plugin     # once: point Claude Code's jobtracker plugin at /Applications/JobTracker.app (re-enter the token after)
make run        # or launch it from Finder / Spotlight / the Dock
curl http://127.0.0.1:47831/health          # the app starts the extension/MCP server at launch, stops it on quit
```

The installed app is launched without an override, so it uses `~/Library/Application Support/JobTracker`.
That folder holds your real data: never point a development build at it, and never keep real data under `/tmp`
(macOS and cleanup tools delete files there; a running app keeps working on the deleted file until it quits).

Data folder: `JOBTRACKER_DATA_DIR` (environment), else `-JOBTRACKER_DATA_DIR <path>` as a launch argument or user
default, else `~/Library/Application Support/JobTracker`. (`open` does not pass your shell environment; use `--env`.)

## CI and the published build

The `macos` GitHub Actions workflow runs the tests, `make dist` and `scripts/test-dist.sh` (unpacks the zip, starts the
app on an empty data folder, checks its server) on pull requests and on `main`. A push to `main` that passes replaces
the `latest-macos` pre-release; `JobTracker-macos-arm64.zip` there is always the newest build. The version is
`<major>.<minor>` of `MARKETING_VERSION` with the workflow's run number as the patch. Windows has its own release,
`latest`, with its own numbering. Changes to `apps/windows` and to documentation alone do not start a build.

## Run a development build

Use a separate, durable data folder, e.g. `data/dev` at the repo root (git-ignored), seeded from a copy of the real
one while the installed app is quit:

```sh
mkdir -p data && cp -R ~/Library/Application\ Support/JobTracker data/dev
open --env JOBTRACKER_DATA_DIR="$PWD/data/dev" apps/macos/DerivedData/Build/Products/Debug/JobTracker.app
```

Quit the installed app first: both builds serve on port 47831. (A fresh folder can also be filled from the old
Django app: `cargo run -p jobtracker-cli -- --data-dir data/dev import-django ~/repos/job-app/data`.)

Checking a screen without screen-recording permission (agents, scripts):

```sh
open -W --env JOBTRACKER_DATA_DIR="$PWD/data/dev" --env JOBTRACKER_SECTION=apply \
     --env JOBTRACKER_SNAPSHOT=/tmp/apply.png --env JOBTRACKER_SNAPSHOT_QUIT=1 path/to/JobTracker.app
```

`JOBTRACKER_SECTION` is a `SidebarItem` raw value; `JOBTRACKER_SNAPSHOT_DELAY` (seconds, default 3).

The Get started page (`Views/Guide/`, raw value `guide`) is the in-app version of `INSTALL.md`: keep the two in
step, and the Windows guide (`apps/windows`, `Guide/`) with them. `GuideChecklist` decides which steps are done from the profile, the stats and the server status; an empty
data folder opens on that page.

## Test

```sh
cd apps/macos
xcodebuild test -scheme JobTracker -derivedDataPath DerivedData
TEST_RUNNER_JOBTRACKER_DATA_DIR="$PWD/../../data/dev" xcodebuild test -scheme JobTracker -derivedDataPath DerivedData
```

The second form also runs `CoreIntegrationTests` (skipped otherwise). The test host app does not open a data
folder or start the server.

## Layout

```
project.yml                 XcodeGen spec (app + JobTrackerTests); all .swift under JobTracker/ is included
scripts/build-core.sh       Rust -> XCFramework + Swift bindings;  scripts/check-core.sh: pre-build check
scripts/fetch-tectonic.sh   pinned Tectonic release binary -> Core/Tectonic/ (bundled as Contents/Helpers/tectonic)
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
