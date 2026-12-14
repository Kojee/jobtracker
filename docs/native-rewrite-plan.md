# Native rewrite plan (parallel execution)

Goal: turn the job tracker into a paid, local-first desktop product for macOS and Windows that engineers connect
to their own coding agent. The app owns the data, the scrapers, the LaTeX pipeline and a local MCP server; the
user's agent (Claude Code, Claude Desktop, Cursor, Codex, ...) supplies the intelligence through MCP tools and
prompts. No hosted inference, no accounts, no server to run.

Execution model: Fable orchestrates, Opus 5.5 subagents implement. Work is cut into packages that own disjoint
files and build against contracts fixed up front, so a whole wave can run at once in separate git worktrees.
Fable merges each wave, runs the integration checks, and fixes the contract layer before the next wave starts.

## Status (2026-11-03)

- Wave 0, 1 and 2 are merged into `main`: 210 tests, clippy clean. Nine wave 1 and five wave 2 packages ran as
  parallel Opus agents in worktrees; every report's contract gaps were folded back into `types`.
- Verified end to end on the imported production data: `jobtracker serve` → 23 MCP tools and 6 prompts over
  streamable HTTP with bearer auth; a headless Claude Code session (`claude -p --mcp-config`) called `status`
  and `find_positions` correctly; extension routes (`autofill`, `positions/ready`, document PDF) answer as the
  Django app did.
- Decisions taken on the way: rusqlite (sync) instead of sqlx; Tectonic CLI sidecar with pre-filled cache instead
  of the crate; HTTP client is rustls + HTTP/1.1; C# namespace `JobTrackerCore`.
- Open: Deel (Klarna, Domyn) 403s by TLS fingerprint (see Risks); `plugin/skills` not yet exercised through the
  installed plugin in an interactive session; `check-fixtures` reports 6 expected mismatches where the full
  pipeline takes a different path than the Python recording (documented in the CLI report).
- Wave 3 packages 15 to 21 merged: the macOS app (SwiftUI, XcodeGen project, Rust core via UniFFI XCFramework)
  with all eight sections and the CodeMirror/PDFKit document editor; 90+ app tests. Launched on the imported
  production data and every screen inspected. Still open from the view packages: `ApplicationRow` has no
  document flags, Positions has no column-header sorting, the editor window is not restored on relaunch, the
  Deel 403, and `PreviewCore` is thin for documents/revisions.
- Next: package 22 (macOS packaging: Developer ID signing, notarization, Sparkle, Tectonic sidecar with
  pre-filled cache, first-run import). Needs Marco's Developer ID and an update feed URL.

## Decisions

| Area | Decision | Why |
|---|---|---|
| Core | One Rust library (`core/`) holding the data model, scrapers, filters, priority, documents, LaTeX, local HTTP API and MCP server | Business logic exists once. Tectonic is a Rust crate, so compilation becomes a library call. Official MCP Rust SDK (`rmcp`). Storage is rusqlite (sync), not sqlx: the core is synchronous and called from FFI. |
| macOS UI | Swift + SwiftUI, core linked via UniFFI | Native look, PDFKit, Swift Charts, Keychain, Sparkle. |
| Windows UI | C# + WinUI 3, core via `uniffi-bindgen-cs` | Native look, WebView2 for editor and PDF, MSIX packaging. |
| Agent integration | MCP server inside the app process, streamable HTTP on localhost, exposing tools + prompts; plus a Claude Code plugin bundling the skills and the server config | Agents connect to a URL; nothing extra to install. Prompts make `/match` etc. available to any MCP client; the plugin gives Claude Code users subagent fan-out and one-command install. |
| Browser rendering | Drop Playwright. Plain HTTP in the core; the Chrome extension covers pages that need a real browser | 9 of 134 companies use it today, 4 of those fail anyway; the remaining ones are two ATS adapters (Deel, Gem). |
| Code editor | CodeMirror inside WKWebView / WebView2 | No good native LaTeX editor on either platform; the current editor already is CodeMirror. |
| Database | SQLite, same schema as today with Django tables renamed and `auth_*`/`django_*` dropped | Current data migrates with a one-off importer. |

## Repository layout

```
jobtracker/
  core/                      Rust workspace
    crates/types/            CONTRACT: domain structs, Job/FetchResult, JSON shapes for every MCP tool, error type
    crates/model/            SQLite (rusqlite), migrations, queries, services
    crates/scrape/           http client, html→text, filters, fetch_html, pagination
    crates/adapters/         one module per ATS/site adapter + detect_adapter registry
    crates/docs/             documents, revisions, tectonic compile, cover-letter template
    crates/mcp/              rmcp tools and prompts, grouped in scan / match / docs modules
    crates/server/           axum: extension REST, PDF serving, MCP mount, bearer token
    crates/ffi/              CONTRACT: uniffi API consumed by both UIs
    crates/cli/              jobtracker-cli: headless scans/exports, import-django
    fixtures/                recorded HTTP responses per adapter
  apps/macos/                Xcode project (SwiftUI)
  apps/windows/              WinUI 3 solution
  extension/                 Chrome extension (moved as is, port and token configurable)
  plugin/                    Claude Code plugin: skills/*.md + .mcp.json
  importer/                  (inside cli) Django SQLite + data/ → new schema
  docs/
```

## Mapping of the current code

| Today | New home |
|---|---|
| `models.py` (Company, Position, Comment, Profile, Answer, ScanRun, Snapshot, Capture, Document, DocumentRevision, Skill, PositionSkill) | `crates/types` structs, `crates/model` migrations and queries, same columns |
| `services.py` | `crates/model::services` |
| `scrapers/adapters.py` (17 adapters, detect_adapter, pagination, embedded-ATS detection) | `crates/adapters` (one file per adapter) and `crates/scrape` (generic html, pagination); new `deel` and `gem` |
| `scrapers/http.py`, `text.py`, `filters.py` | `crates/scrape` |
| `latex.py` | `crates/docs` using the `tectonic` crate in-process |
| Management commands | `crates/mcp` tools and `crates/cli` subcommands over the same functions |
| DRF views / `urls.py` | UIs call the core through FFI. HTTP API shrinks to the extension's needs |
| `.claude/skills/*/SKILL.md` | `plugin/skills/*`, also registered as MCP prompts |
| Vue views | one SwiftUI view / WinUI page each |
| `tests.py` | Rust tests per crate; adapter tests run against `fixtures/` |
| `data/` | App Support on macOS, `%LOCALAPPDATA%` on Windows. No `exchange/`: MCP returns content inline |

## MCP surface

Tools return JSON exactly as the management commands print it today, so the prompts port almost verbatim.

Scan: `scan_companies(ids?, include_unscrapable?)`, `get_snapshot_text(id, offset?, limit?)`,
`apply_scan(id, jobs | empty | illegible_reason, complete?)`, `update_company(id, careers_url?, ...)`,
`list_captures()`, `get_capture_text(id)`, `apply_capture(id, company, careers_url?, jobs)`, `skip_capture(id, note)`,
`fetch_details(limit?, refetch_thin?)`, `status()`.

Match / skills / profile: `export_matches(position?, all?)`, `apply_matches(scores)`, `export_skills()`,
`apply_skills(extractions)`, `export_profile()`, `apply_profile(profile)`.

Documents: `export_tailor(position)`, `apply_tailor(position, tex, note)`, `compile_latex(tex)`,
`export_prep(limit?, min_score?, positions?)`, `apply_prep(position, cv_tex?, cover_letter, answers, note)`.

Prompts: `scan`, `match`, `skills`, `profile`, `tailor`, `prep`.

Auth: a random bearer token generated on first run, shown in the app's "Connect your agent" screen, required by
both the MCP endpoint and the extension API.

## Rules for every work package

- Runs in its own worktree on Opus 5.5. Owns only the files listed; touches nothing else. Needs a change to a
  contract crate (`types`, `ffi`, migrations)? Stop and report instead of editing it.
- Ships with tests that pass in isolation (`cargo test -p <crate>` or the app target's test scheme).
- Reports back: files changed, how to run the tests, anything in the contract that turned out wrong.
- Brief includes: the package section below, the relevant current Python files to port from, the contract crate,
  and the acceptance test.

## Wave 0: contracts (Fable, sequential, 2 to 3 days)

Nothing parallel can start until these exist, so they are done by the orchestrator, small and fast.

- Cargo workspace, crate skeletons, CI (`cargo test --workspace`, clippy, fmt).
- `crates/types`: every domain struct, `Job`, `FetchResult`, the `KeepFn` filter signature, and one serde struct
  per MCP tool input and output, derived from what the Python commands print today.
- `crates/model` migration 0001: the full schema ported from Django.
- `crates/ffi`: the uniffi interface as stubs returning `todo!()`, so the UI packages can compile against it.
- `crates/adapters`: the `Adapter` trait, `detect_adapter` registry with every URL shape, empty modules.
- `fixtures/`: a Python script in the old repo that records each company's HTTP responses through the current
  adapters, producing `fixtures/<adapter>/<company>.{json,html}` plus the expected parsed jobs. Run once.
- A one-page CONTRACTS.md agents must read: crate boundaries, error handling, how tests find fixtures.

## Wave 1: core port and spikes (9 agents in parallel, 1 to 2 weeks wall clock)

| # | Package | Owns | Ports from | Acceptance |
|---|---|---|---|---|
| 1 | Model and services | `crates/model` (except migration 0001) | `models.py`, `services.py` | Tests for upsert/dedup, is_open on complete listings, priority, profile version bump, find_position_by_url |
| 2 | Scrape runtime | `crates/scrape` | `http.py`, `text.py`, `filters.py`, generic parts of `adapters.py` | html→text matches Python output on 5 recorded pages; filter tests from `tests.py`; pagination with `{page}` and `{offset:N}`; embedded-ATS detection |
| 3 | JSON-API adapters | `crates/adapters/{ashby,lever,greenhouse,workable,smartrecruiters,deel,gem}.rs` | `adapters.py` + live Deel/Gem pages | Each parses its fixture to the expected jobs; posted_at filled |
| 4 | Enterprise adapters | `crates/adapters/{workday,oracle_hcm,amazon,eightfold,eightfold_pcsx}.rs` | `adapters.py` | Same, against fixtures |
| 5 | Site adapters | `crates/adapters/{reply,generali,allibo,intervieweb,bendingspoons,sf_unify}.rs` | `adapters.py` | Same, against fixtures |
| 6 | Documents and LaTeX | `crates/docs` | `latex.py`, base CV compat block | Compiles the current base CV in-process to one page; cover letter template renders; revision and sent-snapshot logic tested |
| 7 | Importer | `crates/cli/src/import_django.rs` | current schema + `data/` layout | Imports the production db and document files; row counts match; a sample position and its revisions compare equal |
| 8 | Plugin and extension | `plugin/`, `extension/` | six `SKILL.md`, `popup.js`, `fill.js`, `manifest.json` | Skills rewritten against the tool contract in `types`; extension reads port and token from options; no `localhost:8000` left |
| 9 | FFI spike | `spikes/uniffi-swift`, `spikes/uniffi-cs` | none | A throwaway SwiftUI app and a WinUI app each call one stub FFI function through the real bindings; report build steps and bundle size of Tectonic's package cache after compiling the base CV |

Merge order: 1 and 2 first, then 3 to 5, then 6 and 7. Package 8 and 9 touch nothing shared.

Integration check (Fable): `cargo test --workspace`; import the production db; run every adapter against its
fixture through the registry.

## Wave 2: surface (5 agents in parallel, about 1 week)

| # | Package | Owns | Acceptance |
|---|---|---|---|
| 10 | MCP scan tools | `crates/mcp/src/scan.rs` | scan_companies, snapshot text, apply_scan, captures, fetch_details, status; tool tests with an in-memory db |
| 11 | MCP match/skills/profile tools | `crates/mcp/src/match.rs` | export/apply pairs; output JSON byte-compatible with the Python commands on the imported db |
| 12 | MCP document tools and prompts | `crates/mcp/src/docs_tools.rs`, `crates/mcp/src/prompts.rs` | export_tailor/prep, apply_tailor/prep, compile_latex; prompts embedded from `crates/mcp/prompts` |
| 13 | Server | `crates/server` | axum app with token middleware, extension endpoints, PDF serving, MCP mount point (router assembled by Fable); extension tested against it |
| 14 | CLI and FFI implementation | `crates/cli` (except importer), `crates/ffi` bodies | every CLI subcommand works on the imported db; FFI stubs replaced, bindings regenerate cleanly |

Integration check (Fable): start the server from the CLI, install the plugin, run `/scan`, `/match`, `/skills`,
`/profile`, `/tailor`, `/prep` from Claude Code against the imported database. Compare scan results with the
Python app on the same day. Extension capture and autofill against a real form.

## Wave 3: macOS app (1 agent, then 6 in parallel, 2 to 3 weeks)

First, one short package, since everything depends on it:

| 15 | App shell | `apps/macos` project, navigation, `CoreClient` wrapper around the FFI, design tokens, preview fixtures | Builds, opens on the imported db, shows a positions count |

Then in parallel, one view each, owning only their own folder under `apps/macos/Views/`:

| # | Package | Mirrors |
|---|---|---|
| 16 | Positions list and drawer | `PositionsView.vue`, `PositionDrawer.vue` |
| 17 | Apply queue and Applications chart | `ApplyView.vue`, `ApplicationsView.vue` (Swift Charts) |
| 18 | Profile | `ProfileView.vue`: CV upload, preferences, projects, filters, answers, application fields |
| 19 | Document editor | `DocumentEditor.vue`: CodeMirror in WKWebView, PDFKit preview, revisions with diff and restore |
| 20 | Companies, Scans, Skills | `CompaniesView.vue`, `ScansView.vue`, `SkillsView.vue` |
| 21 | Connect-your-agent and settings | token display, MCP config snippets per client, plugin install command, data folder, server status |

Integration check (Fable): a full day of the routine in the app. Then package 22, packaging: Developer ID
signing, notarization, Sparkle, Tectonic cache handling, first-run import from the Django data folder.

## Wave 4: Windows app (same cut as wave 3, 2 to 3 weeks)

Package 23 shell, then 24 to 29 one view each over the same core, WebView2 for editor and PDF, then package 30
MSIX packaging and signing.

Status (2026-12-13), on branch `wave4/windows`, not merged into `main`:

- Packages 23 to 30 are written: `apps/windows` (WinUI 3, .NET 10, core through `uniffi-bindgen-cs`), all eight
  sections and the CodeMirror/WebView2 document editor, MSIX packaging with the Tectonic sidecar. View models
  are a portable project tested on macOS against the real core (411 tests); `scripts/check-app.sh` type-checks
  the app's C# and XAML names without Windows. See `apps/windows/README.md`.
- Verified on a Windows runner (`.github/workflows/windows.yml`): the core test suite; the app build; all 11
  demo documents compile with the bundled Tectonic; a screenshot of every page on `seed-demo` data, each one
  inspected; the self-signed MSIX installs, starts through its alias, serves `/health`, keeps its data in the
  real `%LOCALAPPDATA%` and leaves it there after uninstall.
- Not verified: anything by hand on a real Windows machine (keyboard, dialogs, drag and drop, high DPI, dark
  theme), the browser extension and an agent against the Windows server, a compile started from the installed
  package, arm64.
- Shipping without a certificate: `scripts/installer.ps1` builds an ordinary per-user `Setup.exe` (Inno Setup,
  not signed, SmartScreen warns once); CI builds it, installs it silently and tests the installed app.
- Open: a real signing certificate (or the Store) and an update feed URL for `package.ps1 -UpdateUrl`; the
  server stops when the window closes (no tray); first-run import from the Django data folder.

## Wave 5: product layer

Licensing (one-time purchase, local key check), website, per-client connection docs, trial mode. Not started until
both apps are in daily use.

## Risks

- **Contract drift.** The main cost of parallel work. Wave 0 must be careful, and any agent that hits a contract
  problem stops rather than works around it.
- **Tectonic first-run download.** Package 9 measures it; decision taken before wave 3.
- **UniFFI for C#** is third-party. Package 9 proves it or the Windows app falls back to the local HTTP API.
- **Workday, Oracle HCM, Eightfold** have the fewest fixtures and change often. Package 4 records extra fixtures.
- **Agents without prompt support.** The plugin covers Claude Code; others get tools and a docs page.
- **Dropped Playwright sites.** Transluce comes back via Gem. Klarna and Domyn have a working Deel adapter, but
  jobs.deel.com sits behind Cloudflare, which 403s the Rust HTTP client by TLS fingerprint (curl and Python
  requests pass; headers, HTTP/1.1 and the platform TLS stack made no difference). Wave 1 finding. Options for
  wave 2: a Chrome-impersonating client (`wreq`/`rquest`, BoringSSL-based, heavy build) behind the same
  `HttpClient` trait, or route such sites through the extension. Ecosia, Hashicorp, Indeed and Nice stay
  unscrapable as today.

## Not in scope

Hosted version, accounts, team features, mobile, non-LaTeX CV formats, any in-app model calls.
