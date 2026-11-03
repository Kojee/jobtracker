//! The SQL this crate needs, kept in one place so it can be swapped for package 1's typed queries in
//! `model` later. Columns per `core/crates/model/migrations/0001_initial.sql`.

use chrono::{DateTime, Utc};
use rusqlite::types::Type;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::Value;
use types::domain::{Document, DocumentKind, DocumentRevision, DocumentStatus, Id, LatexError};

const DOCUMENT_COLS: &str = "id, kind, position_id, is_base, based_on_id, source, status, compile_log, errors, \
                             page_count, compiled_at, created_at, updated_at";
const REVISION_COLS: &str = "id, document_id, source, note, sent, pdf_path, created_at";

pub fn now() -> String {
    Utc::now().to_rfc3339()
}

fn conversion(idx: usize, msg: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, msg.into())
}

fn parse_dt(idx: usize, s: &str) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .or_else(|_| DateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f%:z"))
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| conversion(idx, format!("bad datetime {s:?}: {e}")))
}

fn dt(row: &Row, idx: usize) -> rusqlite::Result<DateTime<Utc>> {
    let s: String = row.get(idx)?;
    parse_dt(idx, &s)
}

fn opt_dt(row: &Row, idx: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    row.get::<_, Option<String>>(idx)?
        .filter(|s| !s.is_empty())
        .map(|s| parse_dt(idx, &s))
        .transpose()
}

fn document_from_row(row: &Row) -> rusqlite::Result<Document> {
    let kind: String = row.get(1)?;
    let status: String = row.get(6)?;
    let errors: String = row.get(8)?;
    Ok(Document {
        id: row.get(0)?,
        kind: DocumentKind::parse(&kind).ok_or_else(|| conversion(1, format!("bad document kind {kind:?}")))?,
        position_id: row.get(2)?,
        is_base: row.get(3)?,
        based_on_id: row.get(4)?,
        source: row.get(5)?,
        status: DocumentStatus::parse(&status)
            .ok_or_else(|| conversion(6, format!("bad document status {status:?}")))?,
        compile_log: row.get(7)?,
        errors: if errors.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&errors).map_err(|e| conversion(8, format!("bad errors json: {e}")))?
        },
        page_count: row.get(9)?,
        compiled_at: opt_dt(row, 10)?,
        created_at: dt(row, 11)?,
        updated_at: dt(row, 12)?,
    })
}

fn revision_from_row(row: &Row) -> rusqlite::Result<DocumentRevision> {
    Ok(DocumentRevision {
        id: row.get(0)?,
        document_id: row.get(1)?,
        source: row.get(2)?,
        note: row.get(3)?,
        sent: row.get(4)?,
        pdf_path: row.get(5)?,
        created_at: dt(row, 6)?,
    })
}

pub fn get_document(c: &Connection, id: Id) -> rusqlite::Result<Option<Document>> {
    c.query_row(
        &format!("SELECT {DOCUMENT_COLS} FROM document WHERE id = ?1"),
        [id],
        document_from_row,
    )
    .optional()
}

pub fn find_base_cv(c: &Connection) -> rusqlite::Result<Option<Document>> {
    c.query_row(
        &format!("SELECT {DOCUMENT_COLS} FROM document WHERE kind = 'cv' AND is_base = 1 ORDER BY id LIMIT 1"),
        [],
        document_from_row,
    )
    .optional()
}

pub fn find_position_document(
    c: &Connection,
    position_id: Id,
    kind: DocumentKind,
) -> rusqlite::Result<Option<Document>> {
    c.query_row(
        &format!("SELECT {DOCUMENT_COLS} FROM document WHERE position_id = ?1 AND kind = ?2 ORDER BY id LIMIT 1"),
        params![position_id, kind.as_str()],
        document_from_row,
    )
    .optional()
}

pub fn insert_document(
    c: &Connection,
    kind: DocumentKind,
    position_id: Option<Id>,
    is_base: bool,
    based_on_id: Option<Id>,
) -> rusqlite::Result<Id> {
    let ts = now();
    c.execute(
        "INSERT INTO document (kind, position_id, is_base, based_on_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![kind.as_str(), position_id, is_base, based_on_id, ts],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn update_source(c: &Connection, id: Id, source: &str) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE document SET source = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, source, now()],
    )?;
    Ok(())
}

pub struct CompileUpdate<'a> {
    pub status: DocumentStatus,
    pub compile_log: &'a str,
    pub errors: &'a [LatexError],
    pub page_count: Option<i32>,
}

pub fn update_compile(c: &Connection, id: Id, u: &CompileUpdate) -> rusqlite::Result<()> {
    let errors = serde_json::to_string(u.errors).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let ts = now();
    c.execute(
        "UPDATE document SET status = ?2, compile_log = ?3, errors = ?4, page_count = ?5, compiled_at = ?6,
         updated_at = ?6 WHERE id = ?1",
        params![id, u.status.as_str(), u.compile_log, errors, u.page_count, ts],
    )?;
    Ok(())
}

pub fn has_revisions(c: &Connection, document_id: Id) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM document_revision WHERE document_id = ?1)",
        [document_id],
        |r| r.get(0),
    )
}

pub fn insert_revision(c: &Connection, document_id: Id, source: &str, note: &str, sent: bool) -> rusqlite::Result<Id> {
    c.execute(
        "INSERT INTO document_revision (document_id, source, note, sent, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![document_id, source, note, sent, now()],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn set_revision_pdf(c: &Connection, revision_id: Id, pdf_path: &str) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE document_revision SET pdf_path = ?2 WHERE id = ?1",
        params![revision_id, pdf_path],
    )?;
    Ok(())
}

pub fn get_revision(c: &Connection, id: Id) -> rusqlite::Result<Option<DocumentRevision>> {
    c.query_row(
        &format!("SELECT {REVISION_COLS} FROM document_revision WHERE id = ?1"),
        [id],
        revision_from_row,
    )
    .optional()
}

/// Newest first, like the Django `ordering = ["-created_at", "-id"]`.
pub fn list_revisions(c: &Connection, document_id: Id) -> rusqlite::Result<Vec<DocumentRevision>> {
    let mut s = c.prepare(&format!(
        "SELECT {REVISION_COLS} FROM document_revision WHERE document_id = ?1 ORDER BY created_at DESC, id DESC"
    ))?;
    let rows = s.query_map([document_id], revision_from_row)?;
    rows.collect()
}

/// The profile columns documents care about.
pub struct ProfileDocFields {
    pub cv_file: String,
    pub cv_text: String,
    pub data: Value,
}

/// Single profile row (id 1); defaults when it does not exist yet (Django `Profile.get()` would create it).
pub fn profile_fields(c: &Connection) -> rusqlite::Result<ProfileDocFields> {
    let row = c
        .query_row("SELECT cv_file, cv_text, data FROM profile WHERE id = 1", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .optional()?;
    let Some((cv_file, cv_text, data)) = row else {
        return Ok(ProfileDocFields {
            cv_file: String::new(),
            cv_text: String::new(),
            data: Value::Object(Default::default()),
        });
    };
    // Unparseable profile data only loses the cover-letter name; do not fail the compile over it.
    let data = serde_json::from_str(&data).unwrap_or(Value::Object(Default::default()));
    Ok(ProfileDocFields { cv_file, cv_text, data })
}

/// Set `cv_text` and bump `cv_uploaded_at` (so `/profile` notices), creating the row if needed.
pub fn set_profile_cv_text(c: &Connection, cv_text: &str) -> rusqlite::Result<()> {
    let ts = now();
    c.execute("INSERT OR IGNORE INTO profile (id, updated_at) VALUES (1, ?1)", [&ts])?;
    c.execute(
        "UPDATE profile SET cv_text = ?1, cv_uploaded_at = ?2, updated_at = ?2 WHERE id = 1",
        params![cv_text, ts],
    )?;
    Ok(())
}

/// (company name, position title) for the cover letter header.
pub fn position_header(c: &Connection, position_id: Id) -> rusqlite::Result<Option<(String, String)>> {
    c.query_row(
        "SELECT company.name, position.title FROM position JOIN company ON company.id = position.company_id
         WHERE position.id = ?1",
        [position_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn position_exists(c: &Connection, position_id: Id) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM position WHERE id = ?1)",
        [position_id],
        |r| r.get(0),
    )
}
