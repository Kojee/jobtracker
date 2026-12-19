//! `scan_run` and `snapshot` tables. Ported from `ScanRun`, `Snapshot` and their use in `fetch_listings` /
//! `apply_scan`.

use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use types::domain::{Id, ScanRun, ScanSummary, Snapshot, SnapshotStatus};
use types::Result;

use crate::sql::{self, not_found, now_text, text, SqlResult};
use crate::Db;

// ------------------------------------------------------------------------------------------ runs

const RUN_COLS: &str = "id, started_at, finished_at, summary";

fn run_from_row(r: &Row) -> rusqlite::Result<ScanRun> {
    // Runs that never finished store `{}`: fill the missing counters with zeros.
    let summary: serde_json::Value = sql::json(r, 3)?;
    let summary = ScanSummary {
        companies: count(&summary, "companies"),
        auto: count(&summary, "auto"),
        needs_review: count(&summary, "needs_review"),
        errors: count(&summary, "errors"),
        new_positions_auto: count(&summary, "new_positions_auto"),
    };
    Ok(ScanRun {
        id: r.get(0)?,
        started_at: sql::dt(r, 1)?,
        finished_at: sql::opt_dt(r, 2)?,
        summary,
    })
}

fn count(v: &serde_json::Value, key: &str) -> u32 {
    v.get(key)
        .and_then(|n| n.as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

fn get_run_c(c: &Connection, id: Id) -> Result<ScanRun> {
    c.query_row(
        &format!("SELECT {RUN_COLS} FROM scan_run WHERE id = ?1"),
        [id],
        run_from_row,
    )
    .optional()
    .db()?
    .ok_or_else(|| not_found("scan run", id))
}

pub fn get_run(db: &Db, id: Id) -> Result<ScanRun> {
    get_run_c(&db.conn(), id)
}

pub fn create_run(db: &Db) -> Result<ScanRun> {
    let c = db.conn();
    c.execute(
        "INSERT INTO scan_run (started_at, summary, status, heartbeat_at) VALUES (?1, '{}', 'running', ?1)",
        [now_text()],
    )
    .db()?;
    get_run_c(&c, c.last_insert_rowid())
}

pub fn finish_run(db: &Db, id: Id, summary: &ScanSummary) -> Result<ScanRun> {
    let c = db.conn();
    let n = c
        .execute(
            "UPDATE scan_run SET finished_at = ?1, summary = ?2, status = 'finished' WHERE id = ?3",
            params![now_text(), sql::to_json(summary)?, id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("scan run", id));
    }
    get_run_c(&c, id)
}

/// Newest first.
pub fn list_runs(db: &Db, limit: usize) -> Result<Vec<ScanRun>> {
    let c = db.conn();
    let mut stmt = c
        .prepare(&format!(
            "SELECT {RUN_COLS} FROM scan_run WHERE kind = 'scan' ORDER BY started_at DESC, id DESC LIMIT ?1"
        ))
        .db()?;
    let rows = stmt
        .query_map([i64::try_from(limit).unwrap_or(i64::MAX)], run_from_row)
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

pub(crate) fn last_run_c(c: &Connection) -> Result<Option<ScanRun>> {
    c.query_row(
        &format!("SELECT {RUN_COLS} FROM scan_run WHERE kind = 'scan' ORDER BY started_at DESC, id DESC LIMIT 1"),
        [],
        run_from_row,
    )
    .optional()
    .db()
}

pub fn last_run(db: &Db) -> Result<Option<ScanRun>> {
    last_run_c(&db.conn())
}

/// Snapshots of run `run_id` still waiting for apply_scan.
pub fn pending_review_ids(db: &Db, run_id: Id) -> Result<Vec<Id>> {
    let c = db.conn();
    let mut stmt = c
        .prepare("SELECT id FROM snapshot WHERE run_id = ?1 AND status = 'needs_review' ORDER BY id")
        .db()?;
    let rows = stmt.query_map([run_id], |r| r.get(0)).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

// ------------------------------------------------------------------------------------- snapshots

const SNAP_COLS: &str = "s.id, s.run_id, s.company_id, s.adapter, s.status, s.html_path, s.text_path, s.error, \
    s.jobs_found, s.jobs_kept, s.jobs_new, s.created_at";

fn snap_from_row(r: &Row) -> rusqlite::Result<Snapshot> {
    Ok(Snapshot {
        id: r.get(0)?,
        run_id: r.get(1)?,
        company_id: r.get(2)?,
        adapter: r.get(3)?,
        status: sql::enum_col(r, 4, SnapshotStatus::parse)?,
        html_path: r.get(5)?,
        text_path: r.get(6)?,
        error: r.get(7)?,
        jobs_found: r.get(8)?,
        jobs_kept: r.get(9)?,
        jobs_new: r.get(10)?,
        created_at: sql::dt(r, 11)?,
    })
}

/// A snapshot with its company's name and careers URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotItem {
    #[serde(flatten)]
    pub snapshot: Snapshot,
    pub company_name: String,
    pub company_url: String,
}

fn item_from_row(r: &Row) -> rusqlite::Result<SnapshotItem> {
    Ok(SnapshotItem {
        snapshot: snap_from_row(r)?,
        company_name: r.get(12)?,
        company_url: r.get(13)?,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewSnapshot {
    pub run_id: Id,
    pub company_id: Id,
    pub adapter: String,
    pub status: SnapshotStatus,
    pub html_path: String,
    pub text_path: String,
    pub error: String,
    pub jobs_found: i32,
    pub jobs_kept: i32,
    pub jobs_new: i32,
}

impl NewSnapshot {
    pub fn new(run_id: Id, company_id: Id, status: SnapshotStatus) -> Self {
        NewSnapshot {
            run_id,
            company_id,
            adapter: String::new(),
            status,
            html_path: String::new(),
            text_path: String::new(),
            error: String::new(),
            jobs_found: 0,
            jobs_kept: 0,
            jobs_new: 0,
        }
    }
}

/// Changes after the agent read a snapshot (`apply_scan`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SnapshotPatch {
    pub status: Option<SnapshotStatus>,
    pub error: Option<String>,
    pub jobs_found: Option<i32>,
    pub jobs_kept: Option<i32>,
    pub jobs_new: Option<i32>,
}

fn get_snapshot_c(c: &Connection, id: Id) -> Result<SnapshotItem> {
    c.query_row(
        &format!(
            "SELECT {SNAP_COLS}, co.name, co.careers_url FROM snapshot s JOIN live_company co ON co.id = s.company_id
             WHERE s.id = ?1"
        ),
        [id],
        item_from_row,
    )
    .optional()
    .db()?
    .ok_or_else(|| not_found("snapshot", id))
}

pub fn get_snapshot(db: &Db, id: Id) -> Result<SnapshotItem> {
    get_snapshot_c(&db.conn(), id)
}

pub fn create_snapshot(db: &Db, new: &NewSnapshot) -> Result<Snapshot> {
    let c = db.conn();
    c.execute(
        "INSERT INTO snapshot (run_id, company_id, adapter, status, html_path, text_path, error, jobs_found,
            jobs_kept, jobs_new, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            new.run_id,
            new.company_id,
            new.adapter,
            new.status.as_str(),
            new.html_path,
            new.text_path,
            new.error,
            new.jobs_found,
            new.jobs_kept,
            new.jobs_new,
            now_text()
        ],
    )
    .db()?;
    Ok(get_snapshot_c(&c, c.last_insert_rowid())?.snapshot)
}

pub fn update_snapshot(db: &Db, id: Id, patch: &SnapshotPatch) -> Result<Snapshot> {
    let mut sets: Vec<(&str, Value)> = Vec::new();
    if let Some(s) = patch.status {
        sets.push(("status", text(s.as_str())));
    }
    if let Some(e) = &patch.error {
        sets.push(("error", text(e.as_str())));
    }
    for (col, v) in [
        ("jobs_found", patch.jobs_found),
        ("jobs_kept", patch.jobs_kept),
        ("jobs_new", patch.jobs_new),
    ] {
        if let Some(n) = v {
            sets.push((col, Value::Integer(n.into())));
        }
    }
    let c = db.conn();
    sql::update_row(&c, "snapshot", id, sets)?;
    Ok(get_snapshot_c(&c, id)?.snapshot)
}

/// Before refetching a company: its unreviewed snapshots become `superseded`. Returns how many.
pub fn supersede_needs_review(db: &Db, company_id: Id) -> Result<usize> {
    db.conn()
        .execute(
            "UPDATE snapshot SET status = 'superseded' WHERE company_id = ?1 AND status = 'needs_review'",
            [company_id],
        )
        .db()
}

/// Newest first, optionally restricted to one run and/or one status.
pub fn list_snapshots(db: &Db, run_id: Option<Id>, status: Option<SnapshotStatus>) -> Result<Vec<SnapshotItem>> {
    let c = db.conn();
    let mut sql = format!(
        "SELECT {SNAP_COLS}, co.name, co.careers_url FROM snapshot s JOIN live_company co ON co.id = s.company_id"
    );
    let mut clauses = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(r) = run_id {
        params.push(Value::Integer(r));
        clauses.push(format!("s.run_id = ?{}", params.len()));
    }
    if let Some(s) = status {
        params.push(text(s.as_str()));
        clauses.push(format!("s.status = ?{}", params.len()));
    }
    if !clauses.is_empty() {
        sql.push_str(&format!(" WHERE {}", clauses.join(" AND ")));
    }
    sql.push_str(" ORDER BY s.created_at DESC, s.id DESC");
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), item_from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companies::{self, NewCompany};

    #[test]
    fn runs_and_snapshots() {
        let db = Db::open_in_memory().unwrap();
        assert!(last_run(&db).unwrap().is_none());
        let co = companies::create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                careers_url: "https://acme.test/jobs".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let run = create_run(&db).unwrap();
        assert_eq!(run.summary, ScanSummary::default());
        let old = create_snapshot(
            &db,
            &NewSnapshot {
                adapter: "html".into(),
                text_path: "/tmp/a.txt".into(),
                ..NewSnapshot::new(run.id, co.id, SnapshotStatus::NeedsReview)
            },
        )
        .unwrap();
        assert_eq!(supersede_needs_review(&db, co.id).unwrap(), 1);
        let fresh = create_snapshot(&db, &NewSnapshot::new(run.id, co.id, SnapshotStatus::NeedsReview)).unwrap();
        let review = list_snapshots(&db, None, Some(SnapshotStatus::NeedsReview)).unwrap();
        assert_eq!(review.iter().map(|s| s.snapshot.id).collect::<Vec<_>>(), [fresh.id]);
        assert_eq!(review[0].company_name, "Acme");
        assert_eq!(
            get_snapshot(&db, old.id).unwrap().snapshot.status,
            SnapshotStatus::Superseded
        );
        let done = update_snapshot(
            &db,
            fresh.id,
            &SnapshotPatch {
                status: Some(SnapshotStatus::Legible),
                jobs_found: Some(3),
                jobs_kept: Some(2),
                jobs_new: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (done.status, done.jobs_found, done.jobs_new),
            (SnapshotStatus::Legible, 3, 1)
        );
        assert_eq!(list_snapshots(&db, Some(run.id), None).unwrap().len(), 2);
        let summary = ScanSummary {
            companies: 1,
            needs_review: 1,
            ..Default::default()
        };
        let finished = finish_run(&db, run.id, &summary).unwrap();
        assert!(finished.finished_at.is_some());
        assert_eq!(finished.summary, summary);
        let second = create_run(&db).unwrap();
        assert_eq!(last_run(&db).unwrap().map(|r| r.id), Some(second.id));
        assert_eq!(list_runs(&db, 10).unwrap().len(), 2);
    }
}
