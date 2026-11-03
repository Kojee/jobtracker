//! `comment` table. Newest first, like `Comment.Meta.ordering`.

use rusqlite::{params, Connection, OptionalExtension, Row};
use types::domain::{Comment, Id};
use types::{Error, Result};

use crate::sql::{self, not_found, now_text, SqlResult};
use crate::Db;

const COLS: &str = "id, position_id, text, created_at";

fn from_row(r: &Row) -> rusqlite::Result<Comment> {
    Ok(Comment {
        id: r.get(0)?,
        position_id: r.get(1)?,
        text: r.get(2)?,
        created_at: sql::dt(r, 3)?,
    })
}

fn get_c(c: &Connection, id: Id) -> Result<Comment> {
    c.query_row(&format!("SELECT {COLS} FROM comment WHERE id = ?1"), [id], from_row)
        .optional()
        .db()?
        .ok_or_else(|| not_found("comment", id))
}

pub fn get(db: &Db, id: Id) -> Result<Comment> {
    get_c(&db.conn(), id)
}

pub(crate) fn list_c(c: &Connection, position_id: Id) -> Result<Vec<Comment>> {
    let mut stmt = c
        .prepare(&format!(
            "SELECT {COLS} FROM comment WHERE position_id = ?1 ORDER BY created_at DESC, id DESC"
        ))
        .db()?;
    let rows = stmt.query_map([position_id], from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

pub fn list(db: &Db, position_id: Id) -> Result<Vec<Comment>> {
    list_c(&db.conn(), position_id)
}

pub fn create(db: &Db, position_id: Id, text: &str) -> Result<Comment> {
    if text.trim().is_empty() {
        return Err(Error::Invalid("comment text is required".into()));
    }
    let c = db.conn();
    c.execute(
        "INSERT INTO comment (position_id, text, created_at) VALUES (?1, ?2, ?3)",
        params![position_id, text, now_text()],
    )
    .db()?;
    get_c(&c, c.last_insert_rowid())
}

pub fn update(db: &Db, id: Id, text: &str) -> Result<Comment> {
    let c = db.conn();
    if c.execute("UPDATE comment SET text = ?1 WHERE id = ?2", params![text, id])
        .db()?
        == 0
    {
        return Err(not_found("comment", id));
    }
    get_c(&c, id)
}

pub fn delete(db: &Db, id: Id) -> Result<()> {
    if db.conn().execute("DELETE FROM comment WHERE id = ?1", [id]).db()? == 0 {
        return Err(not_found("comment", id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companies::{self, NewCompany};
    use crate::positions::{self, NewPosition};

    #[test]
    fn comments_crud() {
        let db = Db::open_in_memory().unwrap();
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
        let a = create(&db, p.id, "first").unwrap();
        let b = create(&db, p.id, "second").unwrap();
        assert_eq!(
            list(&db, p.id).unwrap().iter().map(|c| c.id).collect::<Vec<_>>(),
            [b.id, a.id]
        );
        assert_eq!(update(&db, a.id, "edited").unwrap().text, "edited");
        delete(&db, a.id).unwrap();
        assert_eq!(list(&db, p.id).unwrap().len(), 1);
        assert!(create(&db, p.id, " ").is_err());
        assert!(matches!(create(&db, 999, "x"), Err(Error::Invalid(_))));
    }
}
