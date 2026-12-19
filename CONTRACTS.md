# Contracts for work packages

Read this before touching the repo. The plan is in `docs/native-rewrite-plan.md`.

## Crate boundaries

```
types ──► model ──► docs ──► mcp ──► server ──► ffi
  │         ▲                 ▲                  ▲
  └──► scrape ──► adapters ───┘        cli ──────┘ (cli depends on everything but ffi)
```

| Crate | Owns | Package |
|---|---|---|
| `types` | Domain structs, enums, `Job`/`FetchResult`/`Adapter`, `HttpClient`, `ScanFilters`, `normalize_url`, every MCP tool input/output, `Error`. **Contract, orchestrator only.** | wave 0 |
| `model` | `Db`, migrations, typed queries, services. `migrations/0001_initial.sql` is contract. | 1 |
| `scrape` | `ReqwestClient`, html→text, generic page fetch, pagination, embedded ATS detection, detail pages. | 2 |
| `adapters` | One module per adapter. `registry.rs` (`detect_adapter`, `adapter_for`, `ADAPTER_NAMES`) is contract. | 3, 4, 5 |
| `docs` | Documents, revisions, Tectonic compile, cover letter template, sent snapshots. | 6 |
| `cli` | `import_django.rs` (package 7); every other subcommand (package 14). | 7, 14 |
| `mcp` | Tools as plain functions over `types::mcp` structs; prompts; rmcp router (orchestrator). | 10, 11, 12 |
| `server` | axum app, bearer token, extension routes, PDF serving, MCP mount. | 13 |
| `ffi` | UniFFI records and the `Core` object. Signatures are contract; bodies are package 14. | 14 |

## Rules

1. **Own only your files.** The package table in the plan lists them. Never edit `types`, `registry.rs`, the
   migration, `ffi/src/lib.rs` signatures or another package's module. If the contract is wrong or missing
   something, stop and report it with the exact change you need; the orchestrator makes it.
2. **Port, do not redesign.** The Python file named in your brief is the specification. Match its behaviour,
   including quirks the tests in `backend/tracker/tests.py` pin down. Improve only what the brief asks for.
3. **Tests pass in isolation**: `cargo test -p jobtracker-<crate>`. Adapter and scrape tests must run offline
   against `core/fixtures/` through `types::fixtures::FixtureClient` (enable feature `test-support` in dev-deps),
   and start with `types::skip_without_fixtures!()`: the fixtures are not in the repository.
4. **No new workspace dependencies without saying so.** Add a crate to your own `Cargo.toml` if you must; list it
   in your report. Prefer what is already in `[workspace.dependencies]`.
5. **Errors**: return `types::Error`, pick the specific variant. Never `panic!`/`unwrap` on data from the network
   or the database. `unimplemented!()` stubs in your crate must all be gone when you finish.
6. **Sync code.** Adapters, scrape, model and docs are synchronous. Only `server` is async (axum); it wraps core
   calls in `spawn_blocking`.
7. **Dates**: `chrono::DateTime<Utc>` in Rust; in SQLite, RFC 3339 with microseconds and a literal `Z`
   (`to_rfc3339_opts(SecondsFormat::Micros, true)` → `2025-10-01T12:34:56.920667Z`), never rusqlite's default
   `ToSql` for `DateTime<Utc>`. Fixed width keeps text order equal to time order. `NaiveDate` as `YYYY-MM-DD`.
   Enum columns store the strings in `types::domain` (the Django values).
8. **JSON shapes** returned by tools must match `types::mcp` exactly; those structs are what the skills read.
9. **Format and lint**: `cargo fmt` and `cargo clippy -p <crate> --all-targets -- -D warnings` clean.
10. **Report** at the end: files changed, how to run your tests, new dependencies, contract problems found,
    anything you could not finish.

## Fixtures

`core/fixtures/<adapter>/<company>/` as documented in `core/crates/types/src/fixtures.rs`. They are copies of real
companies' careers pages, so they stay on the machine that recorded them (`tools/record_fixtures.py`) and are
git-ignored; tests that replay them skip when the folder is missing. `FixtureClient` serves each
recorded request once, matching on method + exact URL (+ payload for POST). If your port builds a URL with
parameters in a different order than Python did, normalise your query building to match the recorded URL rather
than editing the fixture.

## Data directory

`<data_dir>/jobtracker.sqlite3`, `<data_dir>/snapshots/<yyyymmdd>/<slug>-<ts>.{html,txt}`,
`<data_dir>/documents/<document id>/{build/,current.pdf,rev_<revision id>.pdf}`, `<data_dir>/uploads/cv/<file>`.
Paths stored in the database are absolute.

## The Python source to port from

`~/repos/job-app` (read-only for packages). Key files: `backend/tracker/models.py`, `services.py`, `latex.py`,
`views.py`, `scrapers/{adapters,http,text,filters}.py`, `management/commands/*.py`, `tests.py`, and the skills
under `.claude/skills/*/SKILL.md`.
