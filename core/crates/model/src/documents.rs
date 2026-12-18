//! `document` and `document_revision` metadata. No compiling here: `docs` owns Tectonic and the files.

use chrono::{DateTime, Utc};
use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use types::domain::{Document, DocumentKind, DocumentRevision, DocumentStatus, Id, LatexError};
use types::Result;

use crate::sql::{self, dt_value, not_found, now_text, text, SqlResult};
use crate::Db;

const COLS: &str = "id, kind, position_id, is_base, based_on_id, source, status, compile_log, errors, page_count, \
    compiled_at, created_at, updated_at";

fn from_row(r: &Row) -> rusqlite::Result<Document> {
    Ok(Document {
        id: r.get(0)?,
        kind: sql::enum_col(r, 1, DocumentKind::parse)?,
        position_id: r.get(2)?,
        is_base: r.get(3)?,
        based_on_id: r.get(4)?,
        source: r.get(5)?,
        status: sql::enum_col(r, 6, DocumentStatus::parse)?,
        compile_log: r.get(7)?,
        errors: sql::json(r, 8)?,
        page_count: r.get(9)?,
        compiled_at: sql::opt_dt(r, 10)?,
        created_at: sql::dt(r, 11)?,
        updated_at: sql::dt(r, 12)?,
    })
}

fn get_c(c: &Connection, id: Id) -> Result<Document> {
    c.query_row(&format!("SELECT {COLS} FROM document WHERE id = ?1"), [id], from_row)
        .optional()
        .db()?
        .ok_or_else(|| not_found("document", id))
}

pub fn get(db: &Db, id: Id) -> Result<Document> {
    get_c(&db.conn(), id)
}

pub(crate) fn base_cv_c(c: &Connection) -> Result<Option<Document>> {
    c.query_row(
        &format!("SELECT {COLS} FROM document WHERE kind = 'cv' AND is_base = 1 ORDER BY id LIMIT 1"),
        [],
        from_row,
    )
    .optional()
    .db()
}

/// The profile's base CV, if one exists (never creates: that is `docs::Documents::get_base_cv`).
pub fn base_cv(db: &Db) -> Result<Option<Document>> {
    base_cv_c(&db.conn())
}

pub(crate) fn for_position_kind_c(c: &Connection, position_id: Id, kind: DocumentKind) -> Result<Option<Document>> {
    c.query_row(
        &format!("SELECT {COLS} FROM document WHERE position_id = ?1 AND kind = ?2"),
        params![position_id, kind.as_str()],
        from_row,
    )
    .optional()
    .db()
}

/// The position's tailored CV or cover letter.
pub fn for_position_kind(db: &Db, position_id: Id, kind: DocumentKind) -> Result<Option<Document>> {
    for_position_kind_c(&db.conn(), position_id, kind)
}

pub fn for_position(db: &Db, position_id: Id) -> Result<Vec<Document>> {
    let c = db.conn();
    let mut stmt = c
        .prepare(&format!(
            "SELECT {COLS} FROM document WHERE position_id = ?1 ORDER BY kind, id"
        ))
        .db()?;
    let rows = stmt.query_map([position_id], from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewDocument {
    pub kind: DocumentKind,
    pub position_id: Option<Id>,
    pub is_base: bool,
    pub based_on_id: Option<Id>,
    pub source: String,
}

/// Fails with `Invalid` when the position already has a document of this kind.
pub fn create(db: &Db, new: &NewDocument) -> Result<Document> {
    let c = db.conn();
    let now = now_text();
    c.execute(
        "INSERT INTO document (kind, position_id, is_base, based_on_id, source, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            new.kind.as_str(),
            new.position_id,
            new.is_base,
            new.based_on_id,
            new.source,
            now
        ],
    )
    .db()?;
    get_c(&c, c.last_insert_rowid())
}

pub fn update_source(db: &Db, id: Id, source: &str) -> Result<Document> {
    let c = db.conn();
    let sets = vec![("source", text(source)), ("updated_at", text(now_text()))];
    if sql::update_row(&c, "document", id, sets)? == 0 {
        return Err(not_found("document", id));
    }
    get_c(&c, id)
}

/// Outcome of a compile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompileResult {
    pub status: DocumentStatus,
    pub compile_log: String,
    pub errors: Vec<LatexError>,
    pub page_count: Option<i32>,
    pub compiled_at: Option<DateTime<Utc>>,
}

pub fn set_compile_result(db: &Db, id: Id, res: &CompileResult) -> Result<Document> {
    let c = db.conn();
    let sets = vec![
        ("status", text(res.status.as_str())),
        ("compile_log", text(res.compile_log.as_str())),
        ("errors", text(sql::to_json(&res.errors)?)),
        (
            "page_count",
            res.page_count.map(|n| Value::Integer(n.into())).unwrap_or(Value::Null),
        ),
        ("compiled_at", dt_value(res.compiled_at)),
        ("updated_at", text(now_text())),
    ];
    if sql::update_row(&c, "document", id, sets)? == 0 {
        return Err(not_found("document", id));
    }
    get_c(&c, id)
}

pub fn delete(db: &Db, id: Id) -> Result<()> {
    if db.conn().execute("DELETE FROM document WHERE id = ?1", [id]).db()? == 0 {
        return Err(not_found("document", id));
    }
    Ok(())
}

/// Cover letters with a source, ordered sent-first then most recently updated, with company and title.
pub(crate) fn cover_letters_for_examples(c: &Connection) -> Result<Vec<(Document, String, String, bool)>> {
    let cols: String = COLS
        .split(", ")
        .map(|col| format!("d.{col}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT {cols}, co.name, p.title,
            EXISTS (SELECT 1 FROM document_revision r WHERE r.document_id = d.id AND r.sent = 1) AS was_sent
         FROM document d JOIN live_position p ON p.id = d.position_id JOIN live_company co ON co.id = p.company_id
         WHERE d.kind = 'cover_letter' AND d.source != ''
         ORDER BY was_sent DESC, d.updated_at DESC, d.id DESC"
    );
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt
        .query_map([], |r| Ok((from_row(r)?, r.get(13)?, r.get(14)?, r.get(15)?)))
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

// ------------------------------------------------------------------------------------- revisions

const REV_COLS: &str = "id, document_id, source, note, sent, pdf_path, created_at";

fn rev_from_row(r: &Row) -> rusqlite::Result<DocumentRevision> {
    Ok(DocumentRevision {
        id: r.get(0)?,
        document_id: r.get(1)?,
        source: r.get(2)?,
        note: r.get(3)?,
        sent: r.get(4)?,
        pdf_path: r.get(5)?,
        created_at: sql::dt(r, 6)?,
    })
}

fn get_revision_c(c: &Connection, id: Id) -> Result<DocumentRevision> {
    c.query_row(
        &format!("SELECT {REV_COLS} FROM document_revision WHERE id = ?1"),
        [id],
        rev_from_row,
    )
    .optional()
    .db()?
    .ok_or_else(|| not_found("revision", id))
}

pub fn get_revision(db: &Db, id: Id) -> Result<DocumentRevision> {
    get_revision_c(&db.conn(), id)
}

/// New revision. `note` is cut to 300 characters like the Django field.
pub fn add_revision(db: &Db, document_id: Id, source: &str, note: &str, sent: bool) -> Result<DocumentRevision> {
    let c = db.conn();
    c.execute(
        "INSERT INTO document_revision (document_id, source, note, sent, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![document_id, source, sql::truncate_chars(note, 300), sent, now_text()],
    )
    .db()?;
    get_revision_c(&c, c.last_insert_rowid())
}

/// Newest first.
pub fn list_revisions(db: &Db, document_id: Id) -> Result<Vec<DocumentRevision>> {
    let c = db.conn();
    let mut stmt = c
        .prepare(&format!(
            "SELECT {REV_COLS} FROM document_revision WHERE document_id = ?1 ORDER BY created_at DESC, id DESC"
        ))
        .db()?;
    let rows = stmt.query_map([document_id], rev_from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

pub fn latest_revision(db: &Db, document_id: Id) -> Result<Option<DocumentRevision>> {
    db.conn()
        .query_row(
            &format!(
                "SELECT {REV_COLS} FROM document_revision WHERE document_id = ?1
                 ORDER BY created_at DESC, id DESC LIMIT 1"
            ),
            [document_id],
            rev_from_row,
        )
        .optional()
        .db()
}

/// Mark a revision as what was sent, with its own PDF copy.
pub fn mark_sent(db: &Db, revision_id: Id, pdf_path: &str) -> Result<DocumentRevision> {
    let c = db.conn();
    let n = c
        .execute(
            "UPDATE document_revision SET sent = 1, pdf_path = ?1 WHERE id = ?2",
            params![pdf_path, revision_id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("revision", revision_id));
    }
    get_revision_c(&c, revision_id)
}

pub(crate) fn revision_counts_c(c: &Connection, document_id: Id) -> Result<(usize, usize)> {
    let (total, sent): (i64, i64) = c
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(sent), 0) FROM document_revision WHERE document_id = ?1",
            [document_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .db()?;
    Ok((usize::try_from(total).unwrap_or(0), usize::try_from(sent).unwrap_or(0)))
}

/// (revisions, sent revisions) of a document.
pub fn revision_counts(db: &Db, document_id: Id) -> Result<(usize, usize)> {
    revision_counts_c(&db.conn(), document_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companies::{self, NewCompany};
    use crate::positions::{self, NewPosition};
    use types::Error;

    #[test]
    fn documents_revisions_and_unique_kind_per_position() {
        let db = Db::open_in_memory().unwrap();
        assert!(base_cv(&db).unwrap().is_none());
        let base = create(
            &db,
            &NewDocument {
                kind: DocumentKind::Cv,
                position_id: None,
                is_base: true,
                based_on_id: None,
                source: "\\documentclass{article}".into(),
            },
        )
        .unwrap();
        assert_eq!(base_cv(&db).unwrap().map(|d| d.id), Some(base.id));
        let co = companies::create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let p = positions::create(
            &db,
            &NewPosition {
                company_id: co.id,
                title: "Role".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let tailored = NewDocument {
            kind: DocumentKind::Cv,
            position_id: Some(p.id),
            is_base: false,
            based_on_id: Some(base.id),
            source: base.source.clone(),
        };
        let cv = create(&db, &tailored).unwrap();
        assert!(matches!(create(&db, &tailored), Err(Error::Invalid(_))));
        assert_eq!(
            for_position_kind(&db, p.id, DocumentKind::Cv).unwrap().map(|d| d.id),
            Some(cv.id)
        );
        assert!(for_position_kind(&db, p.id, DocumentKind::CoverLetter)
            .unwrap()
            .is_none());
        assert!(positions::get_item(&db, p.id).unwrap().has_tailored_cv);

        let r1 = add_revision(&db, cv.id, "v1", "created from base CV", false).unwrap();
        let r2 = add_revision(&db, cv.id, "v2", &"x".repeat(400), false).unwrap();
        assert_eq!(r2.note.chars().count(), 300);
        assert_eq!(latest_revision(&db, cv.id).unwrap().map(|r| r.id), Some(r2.id));
        assert_eq!(
            list_revisions(&db, cv.id)
                .unwrap()
                .iter()
                .map(|r| r.id)
                .collect::<Vec<_>>(),
            [r2.id, r1.id]
        );
        let sent = mark_sent(&db, r2.id, "/data/documents/2/rev_2.pdf").unwrap();
        assert!(sent.sent);
        assert_eq!(revision_counts(&db, cv.id).unwrap(), (2, 1));

        let updated = update_source(&db, cv.id, "v3").unwrap();
        assert_eq!(updated.source, "v3");
        let compiled = set_compile_result(
            &db,
            cv.id,
            &CompileResult {
                status: DocumentStatus::Error,
                compile_log: "log".into(),
                errors: vec![LatexError {
                    line: Some(3),
                    message: "Undefined control sequence".into(),
                }],
                page_count: None,
                compiled_at: Some(Utc::now()),
            },
        )
        .unwrap();
        assert_eq!(compiled.errors[0].line, Some(3));
        assert_eq!(for_position(&db, p.id).unwrap().len(), 1);
        delete(&db, cv.id).unwrap();
        assert!(matches!(get_revision(&db, r1.id), Err(Error::NotFound(_))));
    }
}
