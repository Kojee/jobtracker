//! `setting` table: app-level key/value settings (server port, bearer token, ...).

use rusqlite::{params, OptionalExtension};
use types::Result;

use crate::sql::SqlResult;
use crate::Db;

pub fn get(db: &Db, key: &str) -> Result<Option<String>> {
    db.conn()
        .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .db()
}

pub fn set(db: &Db, key: &str, value: &str) -> Result<()> {
    db.conn()
        .execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .db()?;
    Ok(())
}

/// Returns whether the key existed.
pub fn delete(db: &Db, key: &str) -> Result<bool> {
    Ok(db.conn().execute("DELETE FROM setting WHERE key = ?1", [key]).db()? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_set_overwrite_delete() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(get(&db, "port").unwrap(), None);
        set(&db, "port", "8765").unwrap();
        set(&db, "port", "9000").unwrap();
        assert_eq!(get(&db, "port").unwrap().as_deref(), Some("9000"));
        assert!(delete(&db, "port").unwrap());
        assert!(!delete(&db, "port").unwrap());
    }
}
