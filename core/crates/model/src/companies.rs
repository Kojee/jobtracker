//! `company` table. Ported from `Company` and `CompanyViewSet` (with the open/new position counts).

use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use types::domain::{Company, Id, ScrapeStatus};
use types::{Error, Result};

use crate::sql::{self, not_found, now_text, text, SqlResult};
use crate::Db;

pub(crate) const COLS: &str = "company.id, company.name, company.careers_url, company.website, \
    company.scrape_status, company.scrape_note, company.adapter, company.last_scanned_at, \
    company.last_checked_manually_at, company.notes, company.created_at";

pub(crate) fn from_row(r: &Row) -> rusqlite::Result<Company> {
    Ok(Company {
        id: r.get(0)?,
        name: r.get(1)?,
        careers_url: r.get(2)?,
        website: r.get(3)?,
        scrape_status: sql::enum_col(r, 4, ScrapeStatus::parse)?,
        scrape_note: r.get(5)?,
        adapter: r.get(6)?,
        last_scanned_at: sql::opt_dt(r, 7)?,
        last_checked_manually_at: sql::opt_dt(r, 8)?,
        notes: r.get(9)?,
        created_at: sql::dt(r, 10)?,
    })
}

/// A company with the counts the Companies page shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanyItem {
    #[serde(flatten)]
    pub company: Company,
    pub open_positions: u32,
    pub new_positions: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewCompany {
    pub name: String,
    #[serde(default)]
    pub careers_url: String,
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub notes: String,
}

/// Only the given fields change. A new `careers_url` resets `scrape_status` to untested unless the same patch
/// sets a status explicitly.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CompanyPatch {
    pub name: Option<String>,
    pub careers_url: Option<String>,
    pub website: Option<String>,
    pub scrape_status: Option<ScrapeStatus>,
    pub scrape_note: Option<String>,
    pub notes: Option<String>,
}

pub(crate) fn get_c(c: &Connection, id: Id) -> Result<Company> {
    c.query_row(
        &format!("SELECT {COLS} FROM live_company AS company WHERE id = ?1"),
        [id],
        from_row,
    )
    .optional()
    .db()?
    .ok_or_else(|| not_found("company", id))
}

pub fn get(db: &Db, id: Id) -> Result<Company> {
    get_c(&db.conn(), id)
}

/// Every company ordered by name, with open and new position counts.
pub fn list(db: &Db) -> Result<Vec<CompanyItem>> {
    let c = db.conn();
    let sql = format!(
        "SELECT {COLS},
            (SELECT COUNT(*) FROM live_position p WHERE p.company_id = company.id AND p.is_open = 1),
            (SELECT COUNT(*) FROM live_position p WHERE p.company_id = company.id AND p.is_open = 1 AND p.status = 'new')
         FROM live_company AS company ORDER BY company.name"
    );
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt
        .query_map([], |r| {
            Ok(CompanyItem {
                company: from_row(r)?,
                open_positions: r.get(11)?,
                new_positions: r.get(12)?,
            })
        })
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

/// Companies `/scan` fetches. `ids` given: those with a careers URL. Otherwise every company with a careers
/// URL that is untested or ok, plus unscrapable ones when `include_unscrapable` (paused ones never).
pub fn list_scannable(db: &Db, ids: &[Id], include_unscrapable: bool) -> Result<Vec<Company>> {
    let c = db.conn();
    let mut sql = format!("SELECT {COLS} FROM live_company AS company WHERE careers_url != ''");
    let mut params: Vec<Value> = Vec::new();
    if !ids.is_empty() {
        sql.push_str(&format!(" AND id IN ({})", sql::placeholders(1, ids.len())));
        params.extend(ids.iter().map(|i| Value::Integer(*i)));
    } else if include_unscrapable {
        sql.push_str(" AND scrape_status != 'paused'");
    } else {
        sql.push_str(" AND scrape_status IN ('untested', 'ok')");
    }
    sql.push_str(" ORDER BY name");
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

pub(crate) fn create_c(c: &Connection, new: &NewCompany) -> Result<Company> {
    let name = new.name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("company name is required".into()));
    }
    if let Some(id) = deleted_id_by_name(c, name)? {
        return restore_as(c, id, new);
    }
    c.execute(
        "INSERT INTO company (name, careers_url, website, notes, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, new.careers_url.trim(), new.website.trim(), new.notes, now_text()],
    )
    .db()?;
    get_c(c, c.last_insert_rowid())
}

/// The deleted company to restore for `name`, unless a live one has that name.
fn deleted_id_by_name(c: &Connection, name: &str) -> Result<Option<Id>> {
    c.query_row(
        "SELECT id FROM company /* incl. deleted */
         WHERE deleted_at IS NOT NULL AND name = ?1 COLLATE NOCASE
            AND NOT EXISTS (SELECT 1 FROM live_company l WHERE l.name = ?1 COLLATE NOCASE)
         ORDER BY name != ?1, id LIMIT 1",
        [name],
        |r| r.get(0),
    )
    .optional()
    .db()
}

/// Undelete a company because it was added again: its positions return, except those deleted one by one. The
/// fields given in `new` replace the old ones.
fn restore_as(c: &Connection, id: Id, new: &NewCompany) -> Result<Company> {
    sql::atomic(c, |tx| restore_as_c(tx, id, new))
}

fn restore_as_c(tx: &Connection, id: Id, new: &NewCompany) -> Result<Company> {
    tx.execute("UPDATE company SET deleted_at = NULL WHERE id = ?1", [id])
        .db()?;
    let given = |s: &str| (!s.trim().is_empty()).then(|| s.to_string());
    let patch = CompanyPatch {
        careers_url: given(&new.careers_url),
        website: given(&new.website),
        notes: given(&new.notes),
        ..Default::default()
    };
    update_c(tx, id, &patch)
}

/// Add a company. One deleted earlier under the same name (ignoring case) is restored instead.
pub fn create(db: &Db, new: &NewCompany) -> Result<Company> {
    create_c(&db.conn(), new)
}

/// Case-insensitive lookup by name, creating the company when missing (`captures apply`). Returns
/// (company, created).
pub fn get_or_create_by_name(db: &Db, name: &str, careers_url: &str) -> Result<(Company, bool)> {
    get_or_create(
        db,
        &NewCompany {
            name: name.to_string(),
            careers_url: careers_url.to_string(),
            ..Default::default()
        },
    )
}

/// Case-insensitive lookup by `new.name`, creating the company from `new` when missing. An existing company is
/// returned unchanged; a deleted one is restored and counts as created. Returns (company, created).
pub fn get_or_create(db: &Db, new: &NewCompany) -> Result<(Company, bool)> {
    let c = db.conn();
    let name = new.name.trim();
    let found = c
        .query_row(
            &format!("SELECT {COLS} FROM live_company AS company WHERE name = ?1 COLLATE NOCASE ORDER BY id LIMIT 1"),
            [name],
            from_row,
        )
        .optional()
        .db()?;
    if let Some(company) = found {
        return Ok((company, false));
    }
    Ok((create_c(&c, new)?, true))
}

pub fn update(db: &Db, id: Id, patch: &CompanyPatch) -> Result<Company> {
    update_c(&db.conn(), id, patch)
}

fn update_c(c: &Connection, id: Id, patch: &CompanyPatch) -> Result<Company> {
    let current = get_c(c, id)?;
    let mut sets: Vec<(&str, Value)> = Vec::new();
    if let Some(name) = &patch.name {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("company name is required".into()));
        }
        if name != current.name && deleted_id_by_name(c, name)?.is_some() {
            return Err(Error::Invalid(format!(
                "a deleted company is called {name}; add a company with that name to restore it"
            )));
        }
        sets.push(("name", text(name)));
    }
    if let Some(url) = &patch.careers_url {
        let url = url.trim();
        if url != current.careers_url && patch.scrape_status.is_none() {
            sets.push(("scrape_status", text(ScrapeStatus::Untested.as_str())));
        }
        sets.push(("careers_url", text(url)));
    }
    if let Some(website) = &patch.website {
        sets.push(("website", text(website.trim())));
    }
    if let Some(status) = patch.scrape_status {
        sets.push(("scrape_status", text(status.as_str())));
    }
    if let Some(note) = &patch.scrape_note {
        sets.push(("scrape_note", text(note.as_str())));
    }
    if let Some(notes) = &patch.notes {
        sets.push(("notes", text(notes.as_str())));
    }
    sql::update_row(c, "company", id, sets)?;
    get_c(c, id)
}

/// Hide a company and everything under it. Nothing is removed: adding the company again brings it back.
pub fn delete(db: &Db, id: Id) -> Result<()> {
    let n = db
        .conn()
        .execute(
            "UPDATE company SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![now_text(), id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("company", id));
    }
    Ok(())
}

pub(crate) fn mark_ok_c(c: &Connection, id: Id, adapter: &str) -> Result<Company> {
    let n = c
        .execute(
            "UPDATE company SET scrape_status = 'ok', adapter = ?1, last_scanned_at = ?2, scrape_note = ''
             WHERE id = ?3 AND deleted_at IS NULL",
            params![adapter, now_text(), id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("company", id));
    }
    get_c(c, id)
}

/// `services.mark_company_ok`: scannable with this adapter, scanned now, note cleared.
pub fn mark_company_ok(db: &Db, id: Id, adapter: &str) -> Result<Company> {
    mark_ok_c(&db.conn(), id, adapter)
}

/// `services.mark_company_unscrapable`: blocks future scans until reset.
pub fn mark_company_unscrapable(db: &Db, id: Id, reason: &str) -> Result<Company> {
    let c = db.conn();
    let n = c
        .execute(
            "UPDATE company SET scrape_status = 'unscrapable', scrape_note = ?1, last_scanned_at = ?2
             WHERE id = ?3 AND deleted_at IS NULL",
            params![reason, now_text(), id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("company", id));
    }
    get_c(&c, id)
}

/// Record a scan attempt that did not parse jobs: `adapter` is set for a saved generic page (needs review),
/// `None` for a fetch error.
pub fn mark_scanned(db: &Db, id: Id, adapter: Option<&str>) -> Result<Company> {
    let mut sets = vec![("last_scanned_at", text(now_text()))];
    if let Some(a) = adapter {
        sets.push(("adapter", text(a)));
    }
    let c = db.conn();
    get_c(&c, id)?;
    sql::update_row(&c, "company", id, sets)?;
    get_c(&c, id)
}

/// The user checked an unscrapable company's site by hand today.
pub fn mark_checked_manually(db: &Db, id: Id) -> Result<Company> {
    let c = db.conn();
    get_c(&c, id)?;
    sql::update_row(&c, "company", id, vec![("last_checked_manually_at", text(now_text()))])?;
    get_c(&c, id)
}

/// `reset_scrape`: back to untested, note cleared.
pub fn reset_scrape(db: &Db, id: Id) -> Result<Company> {
    let c = db.conn();
    let sets = vec![
        ("scrape_status", text(ScrapeStatus::Untested.as_str())),
        ("scrape_note", text("")),
    ];
    get_c(&c, id)?;
    sql::update_row(&c, "company", id, sets)?;
    get_c(&c, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acme(db: &Db) -> Company {
        create(
            db,
            &NewCompany {
                name: "Acme".into(),
                careers_url: "https://jobs.ashbyhq.com/acme".into(),
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn new_careers_url_resets_scrape_status() {
        let db = Db::open_in_memory().unwrap();
        let c = acme(&db);
        mark_company_unscrapable(&db, c.id, "blocked").unwrap();
        let same = update(
            &db,
            c.id,
            &CompanyPatch {
                careers_url: Some("https://jobs.ashbyhq.com/acme".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(same.scrape_status, ScrapeStatus::Unscrapable);
        let moved = update(
            &db,
            c.id,
            &CompanyPatch {
                careers_url: Some("https://acme.com/careers".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(moved.scrape_status, ScrapeStatus::Untested);
        assert_eq!(moved.careers_url, "https://acme.com/careers");
    }

    #[test]
    fn mark_ok_and_unscrapable_and_scannable_selection() {
        let db = Db::open_in_memory().unwrap();
        let c = acme(&db);
        let other = create(
            &db,
            &NewCompany {
                name: "Blocked".into(),
                careers_url: "https://b.test".into(),
                ..Default::default()
            },
        )
        .unwrap();
        create(
            &db,
            &NewCompany {
                name: "No URL".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let ok = mark_company_ok(&db, c.id, "ashby").unwrap();
        assert_eq!((ok.scrape_status, ok.adapter.as_str()), (ScrapeStatus::Ok, "ashby"));
        assert!(ok.last_scanned_at.is_some());
        mark_company_unscrapable(&db, other.id, "captcha").unwrap();
        let names = |v: Vec<Company>| v.into_iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(names(list_scannable(&db, &[], false).unwrap()), ["Acme"]);
        assert_eq!(names(list_scannable(&db, &[], true).unwrap()), ["Acme", "Blocked"]);
        assert_eq!(names(list_scannable(&db, &[other.id], false).unwrap()), ["Blocked"]);
        let (found, created) = get_or_create_by_name(&db, "acme", "").unwrap();
        assert_eq!((found.id, created), (c.id, false));
        let (_, created) = get_or_create_by_name(&db, "Newco", "https://n.test").unwrap();
        assert!(created);
        assert_eq!(list(&db).unwrap().len(), 4);
        let checked = mark_checked_manually(&db, other.id).unwrap();
        assert!(checked.last_checked_manually_at.is_some());
        assert_eq!(
            reset_scrape(&db, other.id).unwrap().scrape_status,
            ScrapeStatus::Untested
        );
        delete(&db, other.id).unwrap();
        assert!(matches!(get(&db, other.id), Err(Error::NotFound(_))));
    }

    #[test]
    fn duplicate_names_are_invalid() {
        let db = Db::open_in_memory().unwrap();
        acme(&db);
        let dup = create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                ..Default::default()
            },
        );
        assert!(matches!(dup, Err(Error::Invalid(_))));
    }
}
