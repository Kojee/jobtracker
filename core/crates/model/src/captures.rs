//! `capture` table: pages sent by the Chrome extension, waiting for `/scan`. Newest first.

use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use types::domain::{Capture, CaptureStatus, Id};
use types::{Error, Result};

use crate::sql::{self, not_found, now_text, text, SqlResult};
use crate::Db;

const COLS: &str = "ca.id, ca.url, ca.title, ca.html_path, ca.text_path, ca.company_id, ca.status, ca.note, \
    ca.created_at, co.name";

/// A capture with its company's name once processed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureItem {
    #[serde(flatten)]
    pub capture: Capture,
    pub company_name: Option<String>,
}

fn from_row(r: &Row) -> rusqlite::Result<CaptureItem> {
    Ok(CaptureItem {
        capture: Capture {
            id: r.get(0)?,
            url: r.get(1)?,
            title: r.get(2)?,
            html_path: r.get(3)?,
            text_path: r.get(4)?,
            company_id: r.get(5)?,
            status: sql::enum_col(r, 6, CaptureStatus::parse)?,
            note: r.get(7)?,
            created_at: sql::dt(r, 8)?,
        },
        company_name: r.get(9)?,
    })
}

const FROM: &str = "FROM capture ca LEFT JOIN live_company co ON co.id = ca.company_id";

fn get_c(c: &Connection, id: Id) -> Result<CaptureItem> {
    c.query_row(&format!("SELECT {COLS} {FROM} WHERE ca.id = ?1"), [id], from_row)
        .optional()
        .db()?
        .ok_or_else(|| not_found("capture", id))
}

pub fn get(db: &Db, id: Id) -> Result<CaptureItem> {
    get_c(&db.conn(), id)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewCapture {
    pub url: String,
    pub title: String,
    pub html_path: String,
    pub text_path: String,
}

pub fn create(db: &Db, new: &NewCapture) -> Result<Capture> {
    if new.url.trim().is_empty() {
        return Err(Error::Invalid("capture url is required".into()));
    }
    let c = db.conn();
    c.execute(
        "INSERT INTO capture (url, title, html_path, text_path, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            new.url,
            sql::truncate_chars(&new.title, 500),
            new.html_path,
            new.text_path,
            now_text()
        ],
    )
    .db()?;
    Ok(get_c(&c, c.last_insert_rowid())?.capture)
}

/// Newest first; all statuses when `status` is None.
pub fn list(db: &Db, status: Option<CaptureStatus>) -> Result<Vec<CaptureItem>> {
    let c = db.conn();
    let mut sql = format!("SELECT {COLS} {FROM}");
    let mut params: Vec<Value> = Vec::new();
    if let Some(s) = status {
        sql.push_str(" WHERE ca.status = ?1");
        params.push(text(s.as_str()));
    }
    sql.push_str(" ORDER BY ca.created_at DESC, ca.id DESC");
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CapturePatch {
    pub status: Option<CaptureStatus>,
    /// `Some(None)` detaches the company.
    pub company_id: Option<Option<Id>>,
    pub note: Option<String>,
}

pub fn update(db: &Db, id: Id, patch: &CapturePatch) -> Result<CaptureItem> {
    let mut sets: Vec<(&str, Value)> = Vec::new();
    if let Some(s) = patch.status {
        sets.push(("status", text(s.as_str())));
    }
    if let Some(company) = patch.company_id {
        sets.push(("company_id", company.map(Value::Integer).unwrap_or(Value::Null)));
    }
    if let Some(n) = &patch.note {
        sets.push(("note", text(n.as_str())));
    }
    let c = db.conn();
    get_c(&c, id)?;
    sql::update_row(&c, "capture", id, sets)?;
    get_c(&c, id)
}

pub fn delete(db: &Db, id: Id) -> Result<()> {
    if db.conn().execute("DELETE FROM capture WHERE id = ?1", [id]).db()? == 0 {
        return Err(not_found("capture", id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companies::{self, NewCompany};

    #[test]
    fn captures_lifecycle() {
        let db = Db::open_in_memory().unwrap();
        let a = create(
            &db,
            &NewCapture {
                url: "https://acme.test/jobs/1".into(),
                title: "Backend".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let b = create(
            &db,
            &NewCapture {
                url: "https://b.test/x".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(a.status, CaptureStatus::Pending);
        assert_eq!(list(&db, Some(CaptureStatus::Pending)).unwrap().len(), 2);
        let co = companies::create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let done = update(
            &db,
            a.id,
            &CapturePatch {
                status: Some(CaptureStatus::Processed),
                company_id: Some(Some(co.id)),
                note: Some("1 job".into()),
            },
        )
        .unwrap();
        assert_eq!(done.company_name.as_deref(), Some("Acme"));
        let pending = list(&db, Some(CaptureStatus::Pending)).unwrap();
        assert_eq!(pending.iter().map(|c| c.capture.id).collect::<Vec<_>>(), [b.id]);
        delete(&db, b.id).unwrap();
        assert_eq!(list(&db, None).unwrap().len(), 1);
        assert!(create(&db, &NewCapture::default()).is_err());
    }
}
