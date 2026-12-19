# MCP full control: driving the whole app from an agent

Status: in progress, 2026-12-16. Phase 1 is specified here; phases 2 and 3 are outlined at the end.
Done: soft delete (#8), change log and undo (#9), tools and annotations (#10), live refresh.

## Goal

Anything a user can do to their data in the app, an agent can do through MCP. Today's 24 tools cover the six
workflows (scan, match, skills, profile, tailor, prep) but not everyday edits: an agent cannot list companies, mark
a position applied, add a comment or save an answer.

## Decisions

1. **Agents delete freely, with undo.** No approval step in the app. Every delete can be reverted.
2. **Deletes of positions are soft**, so a scan does not bring a deleted posting back.
3. **Tools are per resource**, with two exceptions: one `delete_item` and one `undo_change`, so a client has a single
   permission to gate for each. Existing tool names and outputs do not change (additive fields only), because the
   plugin skills depend on them.

## Phase 1

### 1. Soft delete

Migration `0002_soft_delete.sql` adds `deleted_at TEXT` (null = live) to `company` and `position`.

A position is live when its own `deleted_at` is null **and** its company's is null. Deleting a company therefore
writes one row: its positions, comments and documents are hidden, not touched, and restoring the company brings
back exactly what was there, without reviving positions that had been deleted one by one before.

The migration also creates two views, `live_company` and `live_position`, with explicit column lists. Every read
uses them instead of the tables. Raw-table access is allowed only in:

- writes (`INSERT`, `UPDATE`);
- `upsert_jobs`, which must see deleted rows to match them;
- company lookup by name, for the same reason;
- restore, undo and `import_django`'s empty-database check.

Read sites to move are in `model` (`positions`, `companies`, `services`, `skills`, `documents`, `scans`,
`captures`) and `docs/src/db.rs`.
Getting a deleted position or company by id returns `NotFound`, and so does writing to one.

**What happens when a deleted thing turns up again**

| Event | Result |
|---|---|
| Scan finds a deleted posting (`source = scan`) | Skipped: not updated, reopened or recreated. Counted in a new `skipped_deleted` field of `UpsertCounts` |
| Browser capture contains it (`source = extension`) | Restored and updated. The user chose that page deliberately |
| `create_position` with its URL, from the agent or the app | Restored and updated |
| A company is created, or named in a capture, with a deleted company's name | Company restored; a non-empty `careers_url` replaces the old one. Positions deleted one by one stay deleted |

Matching keeps the current rule: normalised URL per company, or exact title when there is no URL. A posting
republished under a new URL counts as a new posting.

`delete_position` stops removing document files, since undo needs them. Nothing is purged in phase 1.

The app's own delete buttons use the same path. Their text changes on both platforms: the macOS position dialog says
"A later scan may find the posting again", and the Windows company dialog says "It cannot be undone".

### 2. Shared operations layer

`core/crates/mcp/src/ops.rs`. `ffi` and `server` already depend on `mcp`, so both call it. Each write takes an `Actor`
(`agent`, `app` or `extension`), runs as one transaction and returns its change id when it was logged.

| Operation | Before |
|---|---|
| Freeze documents as sent when a position becomes `applied` | duplicated in `ffi` and `server` |
| Delete company, position, comment, answer | `ffi` called `model` directly |
| `create_company`, `update_company`, `apply_profile` tools | called `model` directly |
| Create position, update profile, save answer, comments | `ffi` calls `model` directly; moves with the phase 1 tools |

The connection lock is re-entrant (`parking_lot::ReentrantMutex`), so an operation can hold it and call any `model`
or `docs` function: everything it writes, document snapshots included, commits together, and other threads wait.
`Db::atomic` and `sql::atomic` use savepoints, so they nest.

### 3. Change log and undo

Migration `0003_change_log.sql`:

```sql
CREATE TABLE change_set (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    actor TEXT NOT NULL,
    tool TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    undoes INTEGER REFERENCES change_set(id) ON DELETE SET NULL,  -- set on an undo
    undone_at TEXT
);
CREATE TABLE change_entry (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    change_set_id INTEGER NOT NULL REFERENCES change_set(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,        -- the table: company, position, comment, answer, profile, document_revision
    entity_id INTEGER NOT NULL,
    op TEXT NOT NULL,          -- create, update, delete
    before TEXT,               -- JSON: the changed columns for update, the whole row for delete
    after TEXT                 -- JSON: the changed columns for update, the whole row for create
);
CREATE TABLE change_active (set_id INTEGER NOT NULL);
```

Entries are written by triggers, which `model::changes::install_triggers` recreates on every open from the tables'
current columns. They write only while `change_active` holds a set, which is only inside `changes::record`. So every
row an operation touches is logged, including ones it touches indirectly (a restore, a sent revision), and a column
added by a later migration is logged without further work. A soft delete or restore is an update of `deleted_at`.
Before commit, update entries are reduced to the columns that changed (never `updated_at`), and a call that changed
nothing leaves no change set.

One tool call is one change set, written in the same transaction as the change. Updating 12 positions is undone in
one step.

**Logged:** writes by agents (the new tools, plus `create_company`, `update_company` and `apply_profile`), and
deletes made in the app.
**Not logged:** other app edits, the extension, scans, `apply_matches`, `apply_skills`, and the tailor and prep
tools. Scores can be recomputed, and CVs and cover letters already have revisions.

**Undo rules** (entries reverted newest first)

- *Update:* restore the changed columns, but only if each still holds the value this change wrote. `updated_at` is
  ignored in the comparison and set to now.
- *Delete of a company or position* is an update of `deleted_at`, reverted as above.
- *Delete of a comment or answer:* these are hard deletes; reinsert the row with its original id. `AUTOINCREMENT`
  never reuses ids, so the id is free.
- *Create:* delete what was created: softly for companies and positions; for other rows only if unchanged since.
- *Position marked applied:* the sent revisions this change created are its own create entries, so they go too.
  Revisions from any other change are never touched. Their PDF copies stay on disk.
- All or nothing: on any conflict nothing is reverted, and the error lists each row and field.
- An undo is a change set with `undoes` set. Undoing it redoes the original and clears its `undone_at`. Undoing a
  change already undone fails and names the undo to revert instead.

The app's "Add company" now fails with "a company called X already exists" instead of a storage error.

### 4. Tools

13 new tools, 37 in total. Every write returns the resulting record and its `change_id`.

| Tool | Input | Notes |
|---|---|---|
| `list_companies` | `search?`, `scrape_status?` | With open and new position counts |
| `list_positions` | `status?`, `company_id?`, `open_only?`, `prepared_only?`, `min_score?`, `unscored?`, `skill_id?`, `search?`, `sort?`, `limit?` (50), `offset?` | Summary rows and total count, no descriptions |
| `get_position` | `position_id` | Everything in the drawer: description, dates, notes, score rationale, prep answers, comments, skills, document ids and statuses |
| `create_position` | `company_id` or `company`, `title`, `url?`, `location?`, `description?`, `salary?`, `status?`, `applied_at?`, `notes?` | An existing URL returns that position with `created: false` |
| `update_positions` | `position_ids`, `patch` | Same patch for all ids, all or nothing. `title`, `url` and `description` only with a single id |
| `add_comment` | `position_id`, `text` | |
| `update_comment` | `comment_id`, `text` | |
| `list_answers` | none | |
| `save_answer` | `answer_id?`, `question`, `answer` | Creates when there is no id |
| `update_profile` | `preferences?`, `projects?`, the four `filter_*` lists, `application_fields?` | Lists are replaced. `application_fields` is merged by key |
| `delete_item` | `kind`, `id` | `company`, `position`, `comment`, `answer`. For a company, returns how many positions were hidden and how many of those had applications |
| `list_changes` | `limit?` (20), `actor?` | Newest first |
| `undo_change` | `change_id` | |

Changes to existing tools:

- `update_company` gains `checked_today: bool`, the app's "mark checked" button.
- `export_profile` also returns `filter_exclude_keywords` and `filter_exclude_locations`. It returns
  `application_fields` (contact details) only with `include_application_fields: true`, so `/profile` does not load
  them by default.

Conventions:

- An omitted field is left alone. An empty string clears a text field or date, as in the FFI.
- `create_position` with `status: applied` must set `applied_at` to today when it is not given. `positions::create`
  does not do this now; only `update` does.
- `delete_item`'s description says to prefer `status: not_interested` for postings the user simply does not want,
  because that keeps them visible in the app.

**Annotations.** `mcp::Tool` gains read-only and destructive flags, and `mcp_handler.rs` passes them on as rmcp
`ToolAnnotations`. Reads are read-only; `delete_item` is destructive. These are hints that clients may use when
deciding to ask the user. They enforce nothing. The change log is the actual protection against a careless agent or
a malicious job posting.

### 5. Live refresh in the apps

`Core.change_counter() -> u64` combines SQLite's `total_changes()` with `PRAGMA data_version`. The app and its MCP server
share one connection, so the first moves on every write from either; the second moves when another process (the
`jobtracker` CLI) commits. Reads move neither. Each app checks it every 2 seconds while its window is in front, and on
coming back to it. When it moved, the app refreshes the badges and the shown page, without loading spinners and keeping
the selection.

- Unsaved text is never replaced: a field being typed in keeps its text and every other field updates, the rule the
  drawer and Profile already followed after their own saves. Saving that field later writes the typed text over the
  agent's value; the change log still has the agent's.
- A position deleted while its drawer is open shows "Position not found".

### 6. Tests

- **Parity:** every method exported by `Core` in `ffi` maps to a tool or to an exclusion with a reason. Methods planned
  for phases 2 and 3 are listed as exclusions until then.
- **Live reads:** a test fails if SQL reads `position` or `company` directly outside the list in section 1.
- **Soft delete:** every row of the "turns up again" table; a company deleted and restored with one position already
  deleted; `status` counts ignore deleted rows; a complete scan does not count deleted rows as closed.
- **Undo:** each rule above, including a conflict that changes nothing and the applied case.
- **Migration:** 0002 applied to a database created by 0001 with data in it.
- **Compatibility:** existing MCP tool tests pass unchanged, apart from the additive fields.

### 7. Pull requests

1. Soft delete: migration, views, upsert rules, delete dialog text.
2. `ops.rs`, change log, undo, with `ffi` and `server` moved onto it.
3. Tools, annotations, parity test, server instructions, plugin README.
4. Live refresh on macOS and Windows.

1 to 3 go in order. 4 is independent.

## Later phases

**Phase 2, Activity page.** Show the change log in both apps with an Undo button, so the user can revert an agent's work
without asking an agent.

**Phase 3, remaining resources.**

- Documents: read, save (including the base CV and cover letters), list and restore revisions, delete, upload a CV.
- Skills: set the user's level, rename, merge, delete.
- Captures: delete, list by status. Scan history: list runs and snapshots.
- Background scans: done. `start_scan` and `start_fetch_details` return a run at once; `get_run`, `list_runs` and
  `cancel_run` follow it (`core/crates/mcp/src/runs.rs`).
  Today they outlast the client's timeout while the app keeps working.

## Not exposed

| Operation | Reason |
|---|---|
| Server token, port, start, stop | The agent would cut its own connection |
| Editing or deleting sent revisions | They record what was sent. Undoing the change that created one is the only exception |
| Creating or editing scan runs and snapshots | Scan output; the existing review tools cover it |
| `import_django` | One-time migration, stays in the app and CLI |
