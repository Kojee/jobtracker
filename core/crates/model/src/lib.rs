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
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use types::{Error, Result};

pub const MIGRATIONS: &[(&str, &str)] = &[("0001_initial", include_str!("../migrations/0001_initial.sql"))];

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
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
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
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
        let conn = self.conn.lock().unwrap();
        f(&conn).map_err(storage)
    }
}

pub fn storage(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::QueryReturnedNoRows => Error::NotFound("row".into()),
        other => Error::Storage(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
