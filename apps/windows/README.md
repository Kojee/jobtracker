# JobTracker for Windows

The Windows app: C# and WinUI 3 over the shared Rust core (`core/`), the same core the macOS app uses.
It opens the data folder in-process and starts the local server for the browser extension and the agent (MCP).

## Layout

| Path | What |
| --- | --- |
| `JobTracker.ViewModels/` | Portable library (`net10.0`): the async core client, fakes, formatting and every view model. No UI types. |
| `JobTracker.ViewModels.Tests/` | xunit tests of the above, against the real Rust core in a temp folder. Run on any OS. |
| `JobTracker.App/` | The WinUI 3 app: XAML pages bound to the view models, desktop services, packaging manifest. Builds on Windows only. |
| `JobTracker.App.Check/` | A type-check of the app's C# and XAML for machines without Windows (see below). Ships nothing. |
| `Core/` | Git-ignored build output: generated C# bindings and the native core (`scripts/build-core.*`). |
| `scripts/` | `build-core.ps1` / `build-core.sh`, `check-app.sh`, `snapshots.ps1`, `make-icons.py`. |

The split exists because the WinUI XAML compiler only runs on Windows. Everything with logic lives in
`JobTracker.ViewModels`, where it is tested on any machine; the XAML layer stays thin.

## Build and run (Windows)

Needs: the Rust toolchain (`rustup`), the .NET 10 SDK, Windows 10 19041 or later. Visual Studio is optional.

```powershell
apps\windows\scripts\build-core.ps1                 # Rust core + C# bindings; re-run after changes under core\
dotnet test apps\windows\JobTracker.ViewModels.Tests
dotnet build apps\windows\JobTracker.App -c Release -p:Platform=x64 -p:WindowsPackageType=None
apps\windows\JobTracker.App\bin\x64\Release\net10.0-windows10.0.26100.0\win-x64\JobTracker.exe
```

`-p:WindowsPackageType=None` gives a plain folder with `JobTracker.exe`; without it the build targets the MSIX
package (see Packaging).

## Work on it from macOS or Linux

```bash
apps/windows/scripts/build-core.sh                  # core for this machine + C# bindings
dotnet test apps/windows/JobTracker.ViewModels.Tests
apps/windows/scripts/check-app.sh                   # XAML checks + compile of the app's C# against WinUI
```

`check-app.sh` catches: malformed XAML, unknown element types and properties, x:Bind paths and event handlers
that do not exist, resource keys defined nowhere, and every C# error in the app project. It cannot check markup
values, layout, or anything at run time: the `windows` GitHub Actions workflow builds the real app, runs the
tests, starts the app once per page and uploads a PNG of each (artifact `windows-app-output`).

## Launch options

For scripts, CI and agents. Each has an environment variable of the same meaning.

| Option | Environment | |
| --- | --- | --- |
| `--data-dir <path>` | `JOBTRACKER_DATA_DIR` | Data folder. Default `%LOCALAPPDATA%\JobTracker`, or the one chosen in Settings. |
| `--section <key>` | `JOBTRACKER_SECTION` | Page to open: `positions`, `apply`, `applications`, `companies`, `scans`, `skills`, `profile`, `connect`, `guide`, `settings`. |
| `--document <id>` | `JOBTRACKER_DOCUMENT` | Also open the editor of this document. |
| `--snapshot <png>` | `JOBTRACKER_SNAPSHOT` | Write a PNG of the window after `--snapshot-delay` seconds (default 3). |
| `--quit` | `JOBTRACKER_SNAPSHOT_QUIT=1` | Quit after the snapshot. |
| `--no-server` | `JOBTRACKER_NO_SERVER=1` | Do not start the local server. |

The Get started page (`Pages/Guide/`, also F1) is the in-app version of `INSTALL.md`, and an empty data folder opens on
it. Keep its texts in step with `INSTALL.md` and the macOS `Views/Guide/`; `GuideChecklist` has the same rules as the
macOS one, minus the "move the app" step.

The app is single-instance per data folder: a second launch brings the first window forward.
Log: `%LOCALAPPDATA%\JobTracker\logs\jobtracker.log`.

## Conventions

**Namespaces.** `JobTracker` (shared: `ICoreClient`, `AppError`, `IShell`, formatting), `JobTracker.ViewModels`
(shell), `JobTracker.ViewModels.<Page>` (one per page), `JobTracker.UI` (app), `JobTracker.UI.Controls`,
`JobTracker.UI.Pages`. Never create a namespace or type named `Core`: the generated bindings have a class `Core`
in `JobTrackerCore`.

**View models** (`JobTracker.ViewModels/<Page>/`)
- Take `ICoreClient` and, when they open pickers, dialogs, URLs or other pages, `IShell`. Nothing from WinUI.
- CommunityToolkit.Mvvm: `[ObservableProperty] public partial T Name { get; set; }`, `[RelayCommand]`.
- Core calls are `await core.XxxAsync(...)`; they throw `AppError`. Show a failure inline when the page has a
  place for it, otherwise `core.Report(error)` (the window's banner). Never swallow one.
- No `ConfigureAwait(false)`: continuations must return to the UI thread.
- After a change that moves the sidebar counters, `await core.RefreshStatsAsync()`.
- No `required` members on types a page can bind to: WinUI's generated type information constructs them with
  `new T()`, and that only fails in the Windows build. Give properties defaults instead.
- Core records have camelCase properties (`row.companyName`); wrap rows the UI edits or decorates in a view-model
  class instead of binding to records with logic in XAML.
- Tests (`JobTracker.ViewModels.Tests/<Page>/`): `FakeCoreClient` + `Fixtures` for behaviour, `TempData` for a
  real core in a temp folder.

**Pages** (`JobTracker.App/Pages/<Page>/`)
- `{x:Bind}` only (compiled, checked), `Mode=OneWay` where the value changes. `x:DataType` on every `DataTemplate`.
- The page creates its view model in the constructor from `App.Current.Core` and `App.Current.Shell`, and loads
  in `OnNavigatedTo`. Code-behind holds only what needs UI types.
- Event handlers are named `Element_Event` (the checker relies on it).
- Spacing, radii, text styles and tone colours come from `Styles/Tokens.xaml`; no literal colours. Use WinUI
  theme brushes so light, dark and high contrast work.
- Shared controls: `StatusBadge`, `EmptyState`, `LoadingOverlay`, `CodeBlock` (`Controls/`); binding helpers in `Fmt`.
- Forms are `ContentDialog`s shown with `App.Current.Shell.ShowDialogAsync(dialog)` (one dialog at a time).
- Every interactive element without visible text gets `AutomationProperties.Name` and a tooltip.

## Packaging

Two ways to ship, both self-contained (.NET and the Windows App SDK are inside) and both with the LaTeX engine,
the plugin and the browser extension when `scripts\fetch-tectonic.ps1` ran first:

| | Installer (`scripts\installer.ps1`) | MSIX (`scripts\package.ps1`) |
| --- | --- | --- |
| Output | `JobTracker-Setup-<version>-x64.exe` (Inno Setup) | `JobTracker_<version>_x64.msix` |
| Certificate | none needed | required: Windows refuses an MSIX it cannot verify |
| Installs to | `%LOCALAPPDATA%\Programs\JobTracker`, per user, no administrator rights | the system's package store |
| First run | SmartScreen warns once ("More info", "Run anyway") until the file is signed | no warning with a trusted certificate |
| Updates | run a newer setup over it | `.appinstaller` feed (`-UpdateUrl`) |
| Tested by | `scripts\test-installer.ps1` | `scripts\test-package.ps1` |

The installer is the one to hand out without a certificate. Uninstall is in Settings, Installed apps. The Rust
core links the C runtime statically (`.cargo/config.toml`) and `scripts\vc-runtime.ps1` copies any Visual C++
runtime DLL another binary still loads, so a clean Windows 10 or 11 needs nothing else (WebView2 comes with
Windows 11 and with Edge on Windows 10).

The MSIX package is self-contained (.NET and the Windows App SDK are inside it). User data stays in the real
`%LOCALAPPDATA%\JobTracker` (file-system write virtualization is off in `Package.appxmanifest`), so the agent and
other tools see the same folder, and uninstalling the app does not delete it.
