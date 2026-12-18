//! Import the Django app's data folder. Package 7 (wave 1).
//!
//! Source layout (old repo `data/`): `db.sqlite3` with `tracker_*` tables, `snapshots/<yyyymmdd>/*.{html,txt}`,
//! `documents/<id>/` (current.pdf, rev_<id>.pdf, build/), `uploads/cv/<file>`.
//! Target: the same ids in the new tables (so paths and foreign keys stay valid), files copied under the
//! new data dir with `html_path` / `text_path` / `pdf_path` rewritten to the new locations (`cv_file` stays
//! relative to `uploads/`). Idempotent with `replace = true`; refuses to run on a non-empty target otherwise.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use anyhow::{anyhow, bail, Context};
use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Map, Value};

/// Folders of the data dir that hold files referenced by the database.
const FILE_TREES: &[&str] = &["snapshots", "documents", "uploads"];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Copied as is (text, integers, booleans, dates `YYYY-MM-DD`).
    Plain,
    /// Django naive UTC datetime → RFC 3339 UTC.
    DateTime,
    /// JSON text, validated.
    Json,
    /// Absolute path under the old data dir → absolute path under the new one.
    Path,
}

use Kind::{DateTime as Dt, Json, Path as P, Plain};

struct Table {
    source: &'static str,
    target: &'static str,
    columns: &'static [(&'static str, Kind)],
}

/// Parents before children. Columns map one to one (same names in both schemas).
const TABLES: &[Table] = &[
    Table {
        source: "tracker_company",
        target: "company",
        columns: &[
            ("id", Plain),
            ("name", Plain),
            ("careers_url", Plain),
            ("website", Plain),
            ("scrape_status", Plain),
            ("scrape_note", Plain),
            ("adapter", Plain),
            ("last_scanned_at", Dt),
            ("last_checked_manually_at", Dt),
            ("notes", Plain),
            ("created_at", Dt),
        ],
    },
    Table {
        source: "tracker_scanrun",
        target: "scan_run",
        columns: &[
            ("id", Plain),
            ("started_at", Dt),
            ("finished_at", Dt),
            ("summary", Json),
        ],
    },
    Table {
        source: "tracker_position",
        target: "position",
        columns: &[
            ("id", Plain),
            ("company_id", Plain),
            ("title", Plain),
            ("url", Plain),
            ("location", Plain),
            ("description", Plain),
            ("salary", Plain),
            ("external_id", Plain),
            ("source", Plain),
            ("status", Plain),
            ("applied_at", Plain),
            ("interviewed_at", Plain),
            ("rejected_at", Plain),
            ("next_action", Plain),
            ("contact", Plain),
            ("notes", Plain),
            ("is_open", Plain),
            ("first_seen_at", Dt),
            ("last_seen_at", Dt),
            ("closed_at", Dt),
            ("match_score", Plain),
            ("match_rationale", Plain),
            ("match_profile_version", Plain),
            ("matched_at", Dt),
            ("skills_extracted_at", Dt),
            ("posted_at", Dt),
            ("prepared_at", Dt),
            ("prep_note", Plain),
            ("prep_answers", Json),
            ("created_at", Dt),
            ("updated_at", Dt),
        ],
    },
    Table {
        source: "tracker_comment",
        target: "comment",
        columns: &[
            ("id", Plain),
            ("position_id", Plain),
            ("text", Plain),
            ("created_at", Dt),
        ],
    },
    Table {
        source: "tracker_snapshot",
        target: "snapshot",
        columns: &[
            ("id", Plain),
            ("run_id", Plain),
            ("company_id", Plain),
            ("adapter", Plain),
            ("status", Plain),
            ("html_path", P),
            ("text_path", P),
            ("error", Plain),
            ("jobs_found", Plain),
            ("jobs_kept", Plain),
            ("jobs_new", Plain),
            ("created_at", Dt),
        ],
    },
    Table {
        source: "tracker_capture",
        target: "capture",
        columns: &[
            ("id", Plain),
            ("url", Plain),
            ("title", Plain),
            ("html_path", P),
            ("text_path", P),
            ("company_id", Plain),
            ("status", Plain),
            ("note", Plain),
            ("created_at", Dt),
        ],
    },
    Table {
        source: "tracker_document",
        target: "document",
        columns: &[
            ("id", Plain),
            ("kind", Plain),
            ("position_id", Plain),
            ("is_base", Plain),
            ("based_on_id", Plain),
            ("source", Plain),
            ("status", Plain),
            ("compile_log", Plain),
            ("errors", Json),
            ("page_count", Plain),
            ("compiled_at", Dt),
            ("created_at", Dt),
            ("updated_at", Dt),
        ],
    },
    Table {
        source: "tracker_documentrevision",
        target: "document_revision",
        columns: &[
            ("id", Plain),
            ("document_id", Plain),
            ("source", Plain),
            ("note", Plain),
            ("sent", Plain),
            ("pdf_path", P),
            ("created_at", Dt),
        ],
    },
    Table {
        source: "tracker_skill",
        target: "skill",
        columns: &[
            ("id", Plain),
            ("name", Plain),
            ("category", Plain),
            ("aliases", Json),
            ("level", Plain),
            ("level_set_by_user", Plain),
            ("created_at", Dt),
        ],
    },
    Table {
        source: "tracker_positionskill",
        target: "position_skill",
        columns: &[
            ("id", Plain),
            ("position_id", Plain),
            ("skill_id", Plain),
            ("required", Plain),
        ],
    },
    Table {
        source: "tracker_profile",
        target: "profile",
        columns: &[
            ("id", Plain),
            ("cv_file", Plain),
            ("cv_text", Plain),
            ("cv_uploaded_at", Dt),
            ("data", Json),
            ("preferences", Plain),
            ("projects", Plain),
            ("filter_locations", Json),
            ("filter_keywords", Json),
            ("filter_exclude_keywords", Json),
            ("filter_exclude_locations", Json),
            ("application_fields", Json),
            ("version", Plain),
            ("profile_extracted_at", Dt),
            ("updated_at", Dt),
        ],
    },
    Table {
        source: "tracker_answer",
        target: "answer",
        columns: &[
            ("id", Plain),
            ("question", Plain),
            ("answer", Plain),
            ("created_at", Dt),
            ("updated_at", Dt),
        ],
    },
];

type Rows = Vec<Vec<SqlValue>>;

pub fn run(core: &mcp::Core, django_data_dir: &Path, replace: bool) -> anyhow::Result<Value> {
    let started = Instant::now();
    let src_dir = django_data_dir
        .canonicalize()
        .with_context(|| format!("Django data dir {} not found", django_data_dir.display()))?;
    let dst_dir = core
        .data_dir
        .canonicalize()
        .with_context(|| format!("data dir {} not found", core.data_dir.display()))?;
    if dst_dir.starts_with(&src_dir) || src_dir.starts_with(&dst_dir) {
        bail!(
            "the target data dir {} must not overlap the Django data dir {}",
            dst_dir.display(),
            src_dir.display()
        );
    }
    let db_path = src_dir.join("db.sqlite3");
    if !db_path.is_file() {
        bail!("{} not found", db_path.display());
    }
    let src = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("opening {}", db_path.display()))?;

    // Refuse a non-empty target unless --replace.
    let existing: i64 = core.db.with(|c| {
        c.query_row(
            "SELECT (SELECT COUNT(*) FROM company /* incl. deleted */)
                + (SELECT COUNT(*) FROM position /* incl. deleted */)",
            [],
            |r| r.get(0),
        )
    })?;
    if existing > 0 && !replace {
        bail!(
            "the target database already holds {existing} companies/positions; \
             pass --replace to wipe it and import again"
        );
    }

    let mut warnings: Vec<String> = Vec::new();

    // Read and convert every source row before touching the target, so a bad row aborts with nothing changed.
    let mut converted: Vec<(&Table, Rows)> = Vec::new();
    let mut referenced: Vec<(String, PathBuf)> = Vec::new(); // (old path, new path)
    for table in TABLES {
        let rows = read_table(&src, table, &src_dir, &dst_dir, &mut referenced, &mut warnings)?;
        converted.push((table, rows));
    }
    let cv_file: Option<String> = src
        .query_row("SELECT cv_file FROM tracker_profile ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
        .ok();

    // Database: one transaction, foreign keys checked once at the end.
    let counts = core.db.with(|c| write_all(c, &converted, replace))?;

    // Files: wipe (with --replace) and copy the trees.
    if replace {
        for tree in FILE_TREES {
            let p = dst_dir.join(tree);
            if p.exists() {
                fs::remove_dir_all(&p).with_context(|| format!("removing {}", p.display()))?;
            }
        }
    }
    let mut files_copied = 0usize;
    for tree in FILE_TREES {
        let from = src_dir.join(tree);
        if from.is_dir() {
            files_copied += copy_tree(&from, &dst_dir.join(tree), &mut warnings)?;
        } else {
            warnings.push(format!("source folder {} does not exist", from.display()));
        }
    }

    // Referenced files the tree copy did not bring over (stored outside the data dir, or gone).
    let mut files_missing: Vec<String> = Vec::new();
    referenced.sort();
    referenced.dedup();
    for (old, new) in &referenced {
        if new.is_file() {
            continue;
        }
        let old_path = Path::new(old);
        if old_path.is_file() {
            if let Some(parent) = new.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(old_path, new).with_context(|| format!("copying {old}"))?;
            files_copied += 1;
        } else {
            files_missing.push(old.clone());
        }
    }
    // The CV upload (relative to uploads/).
    if let Some(cv) = cv_file.filter(|s| !s.is_empty()) {
        if !dst_dir.join("uploads").join(&cv).is_file() {
            files_missing.push(src_dir.join("uploads").join(&cv).display().to_string());
        }
    }
    if !files_missing.is_empty() {
        warnings.push(format!(
            "{} files referenced by the database are missing",
            files_missing.len()
        ));
    }

    let mut tables = Map::new();
    for (table, rows) in &converted {
        let imported = counts
            .iter()
            .find(|(t, _)| *t == table.target)
            .map(|(_, n)| *n)
            .unwrap_or(0);
        tables.insert(
            table.target.to_string(),
            json!({ "source": rows.len(), "imported": imported }),
        );
    }
    Ok(json!({
        "source": src_dir.display().to_string(),
        "target": dst_dir.display().to_string(),
        "replaced": replace && existing > 0,
        "tables": tables,
        "files_copied": files_copied,
        "files_missing": files_missing,
        "warnings": warnings,
        "duration_ms": started.elapsed().as_millis() as u64,
    }))
}

fn read_table(
    src: &Connection,
    table: &Table,
    src_dir: &Path,
    dst_dir: &Path,
    referenced: &mut Vec<(String, PathBuf)>,
    warnings: &mut Vec<String>,
) -> anyhow::Result<Rows> {
    let cols: Vec<String> = table.columns.iter().map(|(c, _)| format!("\"{c}\"")).collect();
    let sql = format!("SELECT {} FROM \"{}\" ORDER BY id", cols.join(", "), table.source);
    let mut stmt = src.prepare(&sql).with_context(|| format!("reading {}", table.source))?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let mut values = Vec::with_capacity(table.columns.len());
        for (i, (col, kind)) in table.columns.iter().enumerate() {
            let v: SqlValue = row.get(i)?;
            let ctx = || format!("{}.{} (id {id})", table.source, col);
            let v = match (kind, v) {
                (_, SqlValue::Null) => SqlValue::Null,
                (Plain, v) => v,
                (Dt, SqlValue::Text(s)) => SqlValue::Text(convert_datetime(&s).with_context(ctx)?),
                (Json, SqlValue::Text(s)) => {
                    serde_json::from_str::<Value>(&s).with_context(|| format!("{}: invalid JSON", ctx()))?;
                    SqlValue::Text(s)
                }
                (P, SqlValue::Text(s)) if s.is_empty() => SqlValue::Text(s),
                (P, SqlValue::Text(s)) => match rewrite_path(&s, src_dir, dst_dir) {
                    Some(new) => {
                        let new_s = new.display().to_string();
                        referenced.push((s, new));
                        SqlValue::Text(new_s)
                    }
                    None => {
                        warnings.push(format!("{}: path {s} is outside the data dir, kept as is", ctx()));
                        SqlValue::Text(s)
                    }
                },
                (_, other) => return Err(anyhow!("{}: unexpected value {other:?}", ctx())),
            };
            values.push(v);
        }
        out.push(values);
    }
    Ok(out)
}

/// Django stores aware datetimes as naive UTC text `YYYY-MM-DD HH:MM:SS[.ffffff]` (sometimes with an offset).
/// Output: RFC 3339 UTC with microseconds and `Z` (fixed width, so text order is time order, and lossless).
pub(crate) fn convert_datetime(s: &str) -> anyhow::Result<String> {
    let s = s.trim();
    let dt: DateTime<Utc> = if let Ok(n) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f") {
        n.and_utc()
    } else if let Ok(n) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        n.and_utc()
    } else if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        d.with_timezone(&Utc)
    } else if let Ok(d) = DateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f%:z") {
        d.with_timezone(&Utc)
    } else if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        d.and_hms_opt(0, 0, 0).ok_or_else(|| anyhow!("bad date {s}"))?.and_utc()
    } else {
        bail!("unrecognised datetime {s:?}");
    };
    Ok(dt.to_rfc3339_opts(SecondsFormat::Micros, true))
}

/// Map an absolute path from the old data dir to the same relative location under the new one.
/// Falls back to the last `snapshots/`, `documents/` or `uploads/` component when the old repo moved.
pub(crate) fn rewrite_path(old: &str, src_dir: &Path, dst_dir: &Path) -> Option<PathBuf> {
    let p = Path::new(old);
    let rel: PathBuf = if let Ok(r) = p.strip_prefix(src_dir) {
        r.to_path_buf()
    } else {
        let comps: Vec<Component> = p.components().collect();
        let pos = comps
            .iter()
            .rposition(|c| matches!(c, Component::Normal(n) if FILE_TREES.iter().any(|t| n == t)))?;
        comps[pos..].iter().collect()
    };
    // Never let `..` escape the target dir.
    if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(dst_dir.join(rel))
}

fn copy_tree(from: &Path, to: &Path, warnings: &mut Vec<String>) -> anyhow::Result<usize> {
    fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let mut n = 0;
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let dst = to.join(entry.file_name());
        if ft.is_dir() {
            n += copy_tree(&entry.path(), &dst, warnings)?;
        } else if ft.is_file() {
            fs::copy(entry.path(), &dst).with_context(|| format!("copying {}", entry.path().display()))?;
            n += 1;
        } else {
            warnings.push(format!("skipped {} (not a regular file)", entry.path().display()));
        }
    }
    Ok(n)
}

fn write_all(
    c: &Connection,
    converted: &[(&Table, Rows)],
    replace: bool,
) -> rusqlite::Result<Vec<(&'static str, usize)>> {
    // PRAGMA foreign_keys is a no-op inside a transaction: switch it off first, check explicitly before commit.
    c.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let result = write_tx(c, converted, replace);
    c.execute_batch("PRAGMA foreign_keys = ON;")?;
    result
}

fn write_tx(
    c: &Connection,
    converted: &[(&Table, Rows)],
    replace: bool,
) -> rusqlite::Result<Vec<(&'static str, usize)>> {
    let tx = c.unchecked_transaction()?;
    if replace {
        for (table, _) in converted.iter().rev() {
            tx.execute(&format!("DELETE FROM \"{}\"", table.target), [])?;
        }
        // Reset AUTOINCREMENT counters so a re-import behaves like the first one.
        let has_seq: i64 = tx.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence'",
            [],
            |r| r.get(0),
        )?;
        if has_seq > 0 {
            let names: Vec<String> = converted.iter().map(|(t, _)| format!("'{}'", t.target)).collect();
            tx.execute(
                &format!("DELETE FROM sqlite_sequence WHERE name IN ({})", names.join(", ")),
                [],
            )?;
        }
    }
    let mut counts = Vec::new();
    for (table, rows) in converted {
        let cols: Vec<&str> = table.columns.iter().map(|(c, _)| *c).collect();
        let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "INSERT INTO \"{}\" ({}) VALUES ({})",
            table.target,
            cols.join(", "),
            placeholders.join(", ")
        );
        let mut stmt = tx.prepare(&sql)?;
        let mut n = 0;
        for row in rows {
            n += stmt.execute(rusqlite::params_from_iter(row.iter()))?;
        }
        counts.push((table.target, n));
    }
    let violations: i64 = tx.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
    if violations > 0 {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY),
            Some(format!("{violations} foreign key violations in the imported data")),
        ));
    }
    tx.commit()?;
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datetimes() {
        assert_eq!(
            convert_datetime("2026-10-19 17:43:53.920667").ok().as_deref(),
            Some("2026-10-19T17:43:53.920667Z")
        );
        assert_eq!(
            convert_datetime("2026-10-19 17:43:53").ok().as_deref(),
            Some("2026-10-19T17:43:53.000000Z")
        );
        assert_eq!(
            convert_datetime("2026-10-19 19:43:53+02:00").ok().as_deref(),
            Some("2026-10-19T17:43:53.000000Z")
        );
        assert!(convert_datetime("nope").is_err());
    }

    #[test]
    fn paths() {
        let src = Path::new("/old/data");
        let dst = Path::new("/new");
        assert_eq!(
            rewrite_path("/old/data/snapshots/20261019/a.txt", src, dst),
            Some(PathBuf::from("/new/snapshots/20261019/a.txt"))
        );
        assert_eq!(
            rewrite_path("/moved/repo/data/documents/7/sent-22.pdf", src, dst),
            Some(PathBuf::from("/new/documents/7/sent-22.pdf"))
        );
        assert_eq!(rewrite_path("/elsewhere/x.pdf", src, dst), None);
        assert_eq!(rewrite_path("/old/data/../etc/passwd", src, dst), None);
    }
}
