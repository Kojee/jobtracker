//! SQLite storage. Package 1 (wave 1) fills this crate: one module per table with typed queries, plus
//! `services` (upsert_jobs, priority ordering, mark_company_ok/unscrapable, find_position_by_url,
//! get_base_cv, get_or_create_position_document, tailor_context, application_fields).
//!
//! Contract fixed in wave 0:
//! - `Db::open(path)` runs migrations from `migrations/` (embedded) and enables foreign keys + WAL.
//! - `Db` is `Send + Sync` and cheap to clone (a connection pool or a mutex-wrapped connection).
//! - Every query returns `types::Result`.
//! - Date-times are stored as RFC 3339 UTC text, dates as `YYYY-MM-DD`.

use std::path::Path;
use std::sync::Arc;

use parking_lot::{ReentrantMutex, ReentrantMutexGuard};

use rusqlite::Connection;
use types::{Error, Result};

pub mod answers;
pub mod captures;
pub mod changes;
pub mod comments;
pub mod companies;
pub mod documents;
pub mod positions;
pub mod profile;
pub mod runs;
pub mod scans;
pub mod services;
pub mod settings;
pub mod skills;
pub mod sql;
pub mod time;

pub use sql::{fmt_date, fmt_dt, parse_date, parse_dt};

pub const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_initial", include_str!("../migrations/0001_initial.sql")),
    ("0002_soft_delete", include_str!("../migrations/0002_soft_delete.sql")),
    ("0003_change_log", include_str!("../migrations/0003_change_log.sql")),
    ("0004_pass_reason", include_str!("../migrations/0004_pass_reason.sql")),
    ("0005_runs", include_str!("../migrations/0005_runs.sql")),
];

#[derive(Clone)]
pub struct Db {
    conn: Arc<ReentrantMutex<Connection>>,
}

impl Db {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).map_err(storage)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory().map_err(storage)?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(storage)?;
        let db = Db {
            conn: Arc::new(ReentrantMutex::new(conn)),
        };
        db.migrate()?;
        changes::install_triggers(&db.conn())?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migration (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL);",
        )
        .map_err(storage)?;
        for (name, sql) in MIGRATIONS {
            let done: bool = conn
                .query_row("SELECT COUNT(*) FROM schema_migration WHERE name = ?1", [name], |r| {
                    r.get::<_, i64>(0)
                })
                .map_err(storage)?
                > 0;
            if done {
                continue;
            }
            conn.execute_batch(&format!(
                "BEGIN; {sql} INSERT INTO schema_migration (name, applied_at) VALUES ('{name}', '{}'); COMMIT;",
                chrono::Utc::now().to_rfc3339()
            ))
            .map_err(storage)?;
        }
        Ok(())
    }

    /// Run a closure with the connection. Queries in this crate are built on this.
    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let conn = self.conn();
        f(&conn).map_err(storage)
    }

    /// The locked connection. The lock is re-entrant: a thread holding it (inside `atomic` or
    /// `changes::record`) can call any other `Db` function, so several of them commit as one.
    pub(crate) fn conn(&self) -> ReentrantMutexGuard<'_, Connection> {
        self.conn.lock()
    }

    /// A number that changes whenever the data does: writes through this `Db` (the app, its server, agents) and
    /// commits by other processes (the `jobtracker` CLI). The apps poll it to refresh what they show. Reads leave it
    /// alone; a write that is rolled back may still move it.
    pub fn change_counter(&self) -> Result<u64> {
        let c = self.conn();
        let others: i64 = c.query_row("PRAGMA data_version", [], |r| r.get(0)).map_err(storage)?;
        Ok(c.total_changes().wrapping_add(others.unsigned_abs() << 40))
    }

    /// Run `f` as one transaction: everything it writes through this `Db` commits together or not at all. Other
    /// threads wait until it returns. Nests (savepoints).
    pub fn atomic<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let c = self.conn();
        sql::atomic(&c, |_| f())
    }
}

pub fn storage(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::QueryReturnedNoRows => Error::NotFound("row".into()),
        other => Error::Storage(other.to_string()),
    }
}

#[cfg(test)]
mod change_log_tests;

#[cfg(test)]
mod soft_delete_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_change_counter_moves_on_writes_from_any_connection() {
        let path = std::env::temp_dir().join(format!("jobtracker-counter-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let start = db.change_counter().unwrap();
        assert_eq!(crate::companies::list(&db).unwrap().len(), 0);
        assert_eq!(db.change_counter().unwrap(), start, "a read moved it");

        let new = crate::companies::NewCompany {
            name: "Acme".into(),
            ..Default::default()
        };
        crate::companies::create(&db, &new).unwrap();
        let after_write = db.change_counter().unwrap();
        assert_ne!(after_write, start);

        // Another process (the CLI) commits.
        let other = Connection::open(&path).unwrap();
        other.execute("UPDATE company SET notes = 'cli'", []).unwrap();
        drop(other);
        assert_ne!(db.change_counter().unwrap(), after_write);
        drop(db);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[test]
    fn migrations_apply_and_are_idempotent() {
        let db = Db::open_in_memory().unwrap();
        db.migrate().unwrap();
        let tables: Vec<String> = db
            .with(|c| {
                let mut s = c.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")?;
                let rows = s.query_map([], |r| r.get(0))?;
                rows.collect()
            })
            .unwrap();
        for t in [
            "company",
            "position",
            "profile",
            "document",
            "document_revision",
            "skill",
            "position_skill",
            "setting",
        ] {
            assert!(tables.contains(&t.to_string()), "missing table {t}");
        }
    }
}
