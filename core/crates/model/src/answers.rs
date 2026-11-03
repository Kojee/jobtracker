//! `answer` table: saved answers to common application-form questions, ordered by question.

use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use types::domain::{Answer, Id};
use types::{Error, Result};

use crate::sql::{self, not_found, now_text, text, SqlResult};
use crate::Db;

const COLS: &str = "id, question, answer, created_at, updated_at";

fn from_row(r: &Row) -> rusqlite::Result<Answer> {
    Ok(Answer {
        id: r.get(0)?,
        question: r.get(1)?,
        answer: r.get(2)?,
        created_at: sql::dt(r, 3)?,
        updated_at: sql::dt(r, 4)?,
    })
}

fn get_c(c: &Connection, id: Id) -> Result<Answer> {
    c.query_row(&format!("SELECT {COLS} FROM answer WHERE id = ?1"), [id], from_row)
        .optional()
        .db()?
        .ok_or_else(|| not_found("answer", id))
}

pub fn get(db: &Db, id: Id) -> Result<Answer> {
    get_c(&db.conn(), id)
}

pub(crate) fn list_c(c: &Connection) -> Result<Vec<Answer>> {
    let mut stmt = c
        .prepare(&format!("SELECT {COLS} FROM answer ORDER BY question, id"))
        .db()?;
    let rows = stmt.query_map([], from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

pub fn list(db: &Db) -> Result<Vec<Answer>> {
    list_c(&db.conn())
}

pub fn create(db: &Db, question: &str, answer: &str) -> Result<Answer> {
    if question.trim().is_empty() || answer.trim().is_empty() {
        return Err(Error::Invalid("question and answer are required".into()));
    }
    let c = db.conn();
    let now = now_text();
    c.execute(
        "INSERT INTO answer (question, answer, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![question, answer, now],
    )
    .db()?;
    get_c(&c, c.last_insert_rowid())
}

pub fn update(db: &Db, id: Id, question: Option<&str>, answer: Option<&str>) -> Result<Answer> {
    let c = db.conn();
    get_c(&c, id)?;
    let mut sets: Vec<(&str, Value)> = Vec::new();
    if let Some(q) = question {
        sets.push(("question", text(q)));
    }
    if let Some(a) = answer {
        sets.push(("answer", text(a)));
    }
    if !sets.is_empty() {
        sets.push(("updated_at", text(now_text())));
    }
    sql::update_row(&c, "answer", id, sets)?;
    get_c(&c, id)
}

pub fn delete(db: &Db, id: Id) -> Result<()> {
    if db.conn().execute("DELETE FROM answer WHERE id = ?1", [id]).db()? == 0 {
        return Err(not_found("answer", id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // AutofillTests.test_answers_crud
    #[test]
    fn answers_crud() {
        let db = Db::open_in_memory().unwrap();
        let a = create(&db, "Salary?", "70k").unwrap();
        create(&db, "Notice period?", "One month").unwrap();
        assert_eq!(update(&db, a.id, None, Some("75k")).unwrap().answer, "75k");
        let questions: Vec<String> = list(&db).unwrap().into_iter().map(|a| a.question).collect();
        assert_eq!(questions, ["Notice period?", "Salary?"]);
        delete(&db, a.id).unwrap();
        assert!(matches!(get(&db, a.id), Err(Error::NotFound(_))));
        assert!(create(&db, "", "x").is_err());
    }
}
