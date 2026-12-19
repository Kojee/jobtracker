//! Background runs: scans and description fetches started by `start_scan` / `start_fetch_details` and followed
//! with `get_run`. A run is a `scan_run` row (kind, status, progress) plus one `run_result` per finished item.
//!
//! The worker that executes a run refreshes `heartbeat_at` every few seconds. A run still `running` whose heartbeat
//! is older than [`STALE_AFTER_SECS`] belongs to an app that stopped: every read marks it `interrupted` first.

use chrono::{DateTime, Duration, Utc};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;
use types::domain::{Id, RunKind, RunStatus};
use types::{Error, Result};

use crate::sql::{self, fmt_dt, not_found, now, now_text, SqlResult};
use crate::Db;

/// A running run whose heartbeat is older than this is `interrupted`.
pub const STALE_AFTER_SECS: i64 = 90;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    pub id: Id,
    pub kind: RunKind,
    pub status: RunStatus,
    /// What the run was started with.
    pub params: Value,
    /// Items to process (companies, positions), and how many are done (failed ones included).
    pub total: i64,
    pub done: i64,
    pub failed: i64,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub heartbeat_at: Option<DateTime<Utc>>,
    pub cancel_requested: bool,
    pub error: String,
    /// Totals written when the run ends (a scan's `ScanSummary`); `{}` before.
    pub summary: Value,
}

/// One finished item. `seq` grows with every result of every run: `get_run` pages with it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunResult {
    pub seq: Id,
    pub failed: bool,
    pub data: Value,
}

const COLS: &str = "id, kind, status, params, total, done, failed, started_at, finished_at, heartbeat_at, \
    cancel_requested, error, summary";

fn from_row(r: &Row) -> rusqlite::Result<Run> {
    Ok(Run {
        id: r.get(0)?,
        kind: sql::enum_col(r, 1, RunKind::parse)?,
        status: sql::enum_col(r, 2, RunStatus::parse)?,
        params: sql::json(r, 3)?,
        total: r.get(4)?,
        done: r.get(5)?,
        failed: r.get(6)?,
        started_at: sql::dt(r, 7)?,
        finished_at: sql::opt_dt(r, 8)?,
        heartbeat_at: sql::opt_dt(r, 9)?,
        cancel_requested: r.get(10)?,
        error: r.get(11)?,
        summary: sql::json(r, 12)?,
    })
}

/// Mark runs whose worker stopped (stale or missing heartbeat) as interrupted.
fn mark_stale(c: &Connection) -> Result<()> {
    let cutoff = fmt_dt(now() - Duration::seconds(STALE_AFTER_SECS));
    c.execute(
        "UPDATE scan_run SET status = 'interrupted', finished_at = ?1,
             error = 'the app stopped while it ran'
         WHERE status = 'running' AND (heartbeat_at IS NULL OR heartbeat_at < ?2)",
        params![now_text(), cutoff],
    )
    .db()?;
    Ok(())
}

fn get_c(c: &Connection, id: Id) -> Result<Run> {
    c.query_row(&format!("SELECT {COLS} FROM scan_run WHERE id = ?1"), [id], from_row)
        .optional()
        .db()?
        .ok_or_else(|| not_found("run", id))
}

pub fn get(db: &Db, id: Id) -> Result<Run> {
    let c = db.conn();
    mark_stale(&c)?;
    get_c(&c, id)
}

/// Start a run of `kind` over `total` items, unless one of that kind is already running: then that one comes back
/// with `true`. One run per kind at a time, whatever its parameters.
pub fn start(db: &Db, kind: RunKind, params: &Value, total: usize) -> Result<(Run, bool)> {
    let c = db.conn();
    sql::atomic(&c, |c| {
        mark_stale(c)?;
        let running: Option<Id> = c
            .query_row(
                "SELECT id FROM scan_run WHERE kind = ?1 AND status = 'running' ORDER BY id DESC LIMIT 1",
                [kind.as_str()],
                |r| r.get(0),
            )
            .optional()
            .db()?;
        if let Some(id) = running {
            return Ok((get_c(c, id)?, true));
        }
        let at = now_text();
        c.execute(
            "INSERT INTO scan_run (started_at, summary, kind, status, params, total, heartbeat_at)
             VALUES (?1, '{}', ?2, 'running', ?3, ?4, ?1)",
            params![
                at,
                kind.as_str(),
                sql::to_json(params)?,
                i64::try_from(total).unwrap_or(i64::MAX)
            ],
        )
        .db()?;
        Ok((get_c(c, c.last_insert_rowid())?, false))
    })
}

/// Store one finished item and count it. Returns its `seq`.
pub fn record(db: &Db, id: Id, failed: bool, data: &Value) -> Result<Id> {
    let c = db.conn();
    sql::atomic(&c, |c| {
        let at = now_text();
        c.execute(
            "INSERT INTO run_result (run_id, failed, data, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, failed, sql::to_json(data)?, at],
        )
        .db()?;
        let seq = c.last_insert_rowid();
        c.execute(
            "UPDATE scan_run SET done = done + 1, failed = failed + ?1, heartbeat_at = ?2 WHERE id = ?3",
            params![i64::from(failed), at, id],
        )
        .db()?;
        Ok(seq)
    })
}

/// The worker is alive.
pub fn heartbeat(db: &Db, id: Id) -> Result<()> {
    db.conn()
        .execute(
            "UPDATE scan_run SET heartbeat_at = ?1 WHERE id = ?2 AND status = 'running'",
            params![now_text(), id],
        )
        .db()?;
    Ok(())
}

/// End a run. Only a running run changes: one already ended (interrupted meanwhile) keeps its status.
pub fn finish(db: &Db, id: Id, status: RunStatus, error: &str, summary: &Value) -> Result<Run> {
    if status == RunStatus::Running {
        return Err(Error::Invalid("a run cannot finish as running".into()));
    }
    let c = db.conn();
    c.execute(
        "UPDATE scan_run SET status = ?1, error = ?2, summary = ?3, finished_at = ?4, heartbeat_at = ?4
         WHERE id = ?5 AND status = 'running'",
        params![status.as_str(), error, sql::to_json(summary)?, now_text(), id],
    )
    .db()?;
    get_c(&c, id)
}

/// Ask the worker to stop after the items in flight. A run that already ended comes back unchanged.
pub fn request_cancel(db: &Db, id: Id) -> Result<Run> {
    let c = db.conn();
    mark_stale(&c)?;
    let run = get_c(&c, id)?;
    if run.status == RunStatus::Running {
        c.execute("UPDATE scan_run SET cancel_requested = 1 WHERE id = ?1", [id])
            .db()?;
    }
    get_c(&c, id)
}

pub fn cancel_requested(db: &Db, id: Id) -> Result<bool> {
    db.conn()
        .query_row("SELECT cancel_requested FROM scan_run WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()
        .db()?
        .ok_or_else(|| not_found("run", id))
}

/// Newest first, optionally only one kind and/or status.
pub fn list(db: &Db, kind: Option<RunKind>, status: Option<RunStatus>, limit: usize) -> Result<Vec<Run>> {
    let c = db.conn();
    mark_stale(&c)?;
    let mut sql = format!("SELECT {COLS} FROM scan_run WHERE 1 = 1");
    let mut params: Vec<SqlValue> = Vec::new();
    if let Some(k) = kind {
        params.push(sql::text(k.as_str()));
        sql.push_str(&format!(" AND kind = ?{}", params.len()));
    }
    if let Some(s) = status {
        params.push(sql::text(s.as_str()));
        sql.push_str(&format!(" AND status = ?{}", params.len()));
    }
    params.push(SqlValue::Integer(i64::try_from(limit).unwrap_or(i64::MAX)));
    sql.push_str(&format!(" ORDER BY id DESC LIMIT ?{}", params.len()));
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

/// Results of a run with `seq > after`, oldest first, at most `limit`.
pub fn results(db: &Db, id: Id, after: Id, limit: usize) -> Result<Vec<RunResult>> {
    let c = db.conn();
    let mut stmt = c
        .prepare("SELECT id, failed, data FROM run_result WHERE run_id = ?1 AND id > ?2 ORDER BY id LIMIT ?3")
        .db()?;
    let rows = stmt
        .query_map(params![id, after, i64::try_from(limit).unwrap_or(i64::MAX)], |r| {
            Ok(RunResult {
                seq: r.get(0)?,
                failed: r.get(1)?,
                data: sql::json(r, 2)?,
            })
        })
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_run_per_kind_progress_and_finish() {
        let db = Db::open_in_memory().unwrap();
        let (scan, again) = start(&db, RunKind::Scan, &json!({"company_ids": []}), 2).unwrap();
        assert!(!again);
        assert_eq!((scan.status, scan.total, scan.done), (RunStatus::Running, 2, 0));
        // A second scan joins the first; a description fetch is a separate run.
        let (same, again) = start(&db, RunKind::Scan, &json!({}), 5).unwrap();
        assert!(again);
        assert_eq!(same.id, scan.id);
        let (details, again) = start(&db, RunKind::Details, &json!({}), 1).unwrap();
        assert!(!again);
        assert_ne!(details.id, scan.id);

        let a = record(&db, scan.id, false, &json!({"company": "A"})).unwrap();
        let b = record(&db, scan.id, true, &json!({"company": "B"})).unwrap();
        let run = get(&db, scan.id).unwrap();
        assert_eq!((run.done, run.failed), (2, 1));
        assert_eq!(results(&db, scan.id, 0, 10).unwrap().len(), 2);
        let after_a = results(&db, scan.id, a, 10).unwrap();
        assert_eq!(after_a.len(), 1);
        assert_eq!((after_a[0].seq, after_a[0].failed), (b, true));

        let run = finish(&db, scan.id, RunStatus::Finished, "", &json!({"companies": 2})).unwrap();
        assert_eq!(run.status, RunStatus::Finished);
        assert!(run.finished_at.is_some());
        // Ended runs don't change any more.
        let run = finish(&db, scan.id, RunStatus::Failed, "late", &json!({})).unwrap();
        assert_eq!((run.status, run.error.as_str()), (RunStatus::Finished, ""));
        assert!(!request_cancel(&db, scan.id).unwrap().cancel_requested);

        let (next, again) = start(&db, RunKind::Scan, &json!({}), 0).unwrap();
        assert!(!again);
        assert!(next.id > scan.id);
        assert_eq!(list(&db, Some(RunKind::Scan), None, 10).unwrap().len(), 2);
        assert_eq!(list(&db, None, Some(RunStatus::Running), 10).unwrap().len(), 2);
    }

    #[test]
    fn cancel_sets_the_flag_on_running_runs() {
        let db = Db::open_in_memory().unwrap();
        let (run, _) = start(&db, RunKind::Details, &json!({}), 3).unwrap();
        assert!(!cancel_requested(&db, run.id).unwrap());
        assert!(request_cancel(&db, run.id).unwrap().cancel_requested);
        assert!(cancel_requested(&db, run.id).unwrap());
        assert!(matches!(get(&db, 999), Err(Error::NotFound(_))));
    }

    #[test]
    fn a_stale_heartbeat_means_interrupted_and_frees_the_slot() {
        let db = Db::open_in_memory().unwrap();
        let (run, _) = start(&db, RunKind::Scan, &json!({}), 3).unwrap();
        let old = fmt_dt(now() - Duration::seconds(STALE_AFTER_SECS + 5));
        db.conn()
            .execute(
                "UPDATE scan_run SET heartbeat_at = ?1 WHERE id = ?2",
                params![old, run.id],
            )
            .unwrap();
        let run = get(&db, run.id).unwrap();
        assert_eq!(run.status, RunStatus::Interrupted);
        assert!(run.finished_at.is_some());
        let (next, again) = start(&db, RunKind::Scan, &json!({}), 1).unwrap();
        assert!(!again);
        assert_ne!(next.id, run.id);
    }
}
