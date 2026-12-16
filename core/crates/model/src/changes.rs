//! Change log: what a tool call changed, so it can be undone.
//!
//! `record` runs a write as one transaction and logs every row it inserts, updates or deletes in the `LOGGED` tables
//! as one change set: SQLite triggers copy the rows into `change_entry` while `change_active` names the set. Because
//! the triggers see every write, nothing the operation does (a restore, a sent revision) can be missed. `undo`
//! reverts a set as a new set, so an undo can itself be undone.

use chrono::{DateTime, Utc};
use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use types::domain::Id;
use types::{Error, Result};

use crate::sql::{self, not_found, now_text, SqlResult};
use crate::Db;

/// Tables whose writes are logged.
pub const LOGGED: &[&str] = &[
    "company",
    "position",
    "comment",
    "answer",
    "profile",
    "document_revision",
];
/// Undoing their creation deletes them softly (see `0002_soft_delete.sql`).
const SOFT: &[&str] = &["company", "position"];
/// Changes with every write: never logged, never a conflict, set to now by an undo.
const TOUCHED: &str = "updated_at";

/// Who made a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    /// A tool call over MCP.
    Agent,
    /// The desktop app.
    App,
    /// The browser extension.
    Extension,
}

impl Actor {
    pub fn as_str(self) -> &'static str {
        match self {
            Actor::Agent => "agent",
            Actor::App => "app",
            Actor::Extension => "extension",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "agent" => Actor::Agent,
            "app" => Actor::App,
            "extension" => Actor::Extension,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeSet {
    pub id: Id,
    pub at: DateTime<Utc>,
    pub actor: String,
    pub tool: String,
    pub summary: String,
    /// The change this one undid.
    pub undoes: Option<Id>,
    pub undone_at: Option<DateTime<Utc>>,
    /// Rows written.
    pub rows: u32,
}

/// One row written by a change. `before` and `after` are the whole row for `create` (after) and `delete`
/// (before), the changed columns for `update`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeEntry {
    pub kind: String,
    pub entity_id: Id,
    pub op: String,
    pub before: Option<Json>,
    pub after: Option<Json>,
}

// ------------------------------------------------------------------------------------------- triggers

fn columns(c: &Connection, table: &str) -> Result<Vec<String>> {
    let mut stmt = c.prepare(&format!("PRAGMA table_info({table})")).db()?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1)).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

/// `json_object('id', <row>.id, ...)` over every column.
fn json_object(row: &str, cols: &[String]) -> String {
    let pairs: Vec<String> = cols.iter().map(|col| format!("'{col}', {row}.{col}")).collect();
    format!("json_object({})", pairs.join(", "))
}

/// (Re)create the logging triggers from the tables' current columns. Run on every open, so a migration that
/// adds a column needs nothing else.
pub(crate) fn install_triggers(c: &Connection) -> Result<()> {
    sql::atomic(c, |c| {
        for table in LOGGED {
            let cols = columns(c, table)?;
            let (old, new) = (json_object("OLD", &cols), json_object("NEW", &cols));
            let when = "WHEN EXISTS (SELECT 1 FROM change_active)";
            let insert = "INSERT INTO change_entry (change_set_id, kind, entity_id, op, before, after)";
            c.execute_batch(&format!(
                "DROP TRIGGER IF EXISTS change_log_{table}_insert;
                 DROP TRIGGER IF EXISTS change_log_{table}_update;
                 DROP TRIGGER IF EXISTS change_log_{table}_delete;
                 CREATE TRIGGER change_log_{table}_insert AFTER INSERT ON {table} {when} BEGIN
                     {insert} SELECT set_id, '{table}', NEW.id, 'create', NULL, {new} FROM change_active;
                 END;
                 CREATE TRIGGER change_log_{table}_update AFTER UPDATE ON {table} {when} BEGIN
                     {insert} SELECT set_id, '{table}', NEW.id, 'update', {old}, {new} FROM change_active;
                 END;
                 CREATE TRIGGER change_log_{table}_delete AFTER DELETE ON {table} {when} BEGIN
                     {insert} SELECT set_id, '{table}', OLD.id, 'delete', {old}, NULL FROM change_active;
                 END;"
            ))
            .db()?;
        }
        Ok(())
    })
}

// --------------------------------------------------------------------------------------------- record

/// Run `f` as one transaction and log what it writes as one change set by `actor` through `tool`. `f` returns its
/// value and a one-line summary of the change. Returns the change id, `None` when `f` changed nothing (or ran
/// inside another `record`, whose set gets its rows). When `f` fails nothing it wrote is kept.
///
/// `f` may call any `Db` function: the connection lock is re-entrant, and other threads wait until `f` returns.
pub fn record<T>(
    db: &Db,
    actor: Actor,
    tool: &str,
    f: impl FnOnce() -> Result<(T, String)>,
) -> Result<(T, Option<Id>)> {
    record_as(db, actor, tool, None, f)
}

fn record_as<T>(
    db: &Db,
    actor: Actor,
    tool: &str,
    undoes: Option<Id>,
    f: impl FnOnce() -> Result<(T, String)>,
) -> Result<(T, Option<Id>)> {
    let c = db.conn();
    sql::atomic(&c, |c| {
        let nested: bool = c
            .query_row("SELECT EXISTS (SELECT 1 FROM change_active)", [], |r| r.get(0))
            .db()?;
        if nested {
            return Ok((f()?.0, None));
        }
        c.execute(
            "INSERT INTO change_set (at, actor, tool, undoes) VALUES (?1, ?2, ?3, ?4)",
            params![now_text(), actor.as_str(), tool, undoes],
        )
        .db()?;
        let id = c.last_insert_rowid();
        c.execute("INSERT INTO change_active (set_id) VALUES (?1)", [id]).db()?;
        let (value, summary) = f()?;
        c.execute("DELETE FROM change_active", []).db()?;
        if compact(c, id)? == 0 {
            c.execute("DELETE FROM change_set WHERE id = ?1", [id]).db()?;
            return Ok((value, None));
        }
        c.execute("UPDATE change_set SET summary = ?1 WHERE id = ?2", params![summary, id])
            .db()?;
        Ok((value, Some(id)))
    })
}

fn parse_obj(s: Option<String>) -> Result<Map<String, Json>> {
    match s.map(|s| serde_json::from_str::<Json>(&s)).transpose()? {
        Some(Json::Object(m)) => Ok(m),
        None => Ok(Map::new()),
        Some(other) => Err(Error::Storage(format!("change entry is not a JSON object: {other}"))),
    }
}

/// Reduce update entries to the columns that changed (dropping those that changed nothing). Returns how many
/// entries remain.
fn compact(c: &Connection, set: Id) -> Result<usize> {
    let updates = {
        let mut stmt = c
            .prepare("SELECT id, before, after FROM change_entry WHERE change_set_id = ?1 AND op = 'update'")
            .db()?;
        let rows = stmt
            .query_map([set], |r| Ok((r.get::<_, Id>(0)?, r.get(1)?, r.get(2)?)))
            .db()?;
        rows.collect::<rusqlite::Result<Vec<(Id, Option<String>, Option<String>)>>>()
            .db()?
    };
    for (id, before, after) in updates {
        let (before, after) = (parse_obj(before)?, parse_obj(after)?);
        let changed: Vec<&String> = after
            .keys()
            .filter(|k| k.as_str() != TOUCHED && before.get(*k) != after.get(*k))
            .collect();
        if changed.is_empty() {
            c.execute("DELETE FROM change_entry WHERE id = ?1", [id]).db()?;
            continue;
        }
        let pick = |m: &Map<String, Json>| -> Json {
            Json::Object(changed.iter().map(|k| ((*k).clone(), m[k.as_str()].clone())).collect())
        };
        c.execute(
            "UPDATE change_entry SET before = ?1, after = ?2 WHERE id = ?3",
            params![pick(&before).to_string(), pick(&after).to_string(), id],
        )
        .db()?;
    }
    c.query_row(
        "SELECT COUNT(*) FROM change_entry WHERE change_set_id = ?1",
        [set],
        |r| r.get(0),
    )
    .db()
}

// ----------------------------------------------------------------------------------------------- read

const SET_COLS: &str = "s.id, s.at, s.actor, s.tool, s.summary, s.undoes, s.undone_at, \
    (SELECT COUNT(*) FROM change_entry e WHERE e.change_set_id = s.id)";

fn set_from_row(r: &Row) -> rusqlite::Result<ChangeSet> {
    Ok(ChangeSet {
        id: r.get(0)?,
        at: sql::dt(r, 1)?,
        actor: r.get(2)?,
        tool: r.get(3)?,
        summary: r.get(4)?,
        undoes: r.get(5)?,
        undone_at: sql::opt_dt(r, 6)?,
        rows: r.get(7)?,
    })
}

pub fn get(db: &Db, id: Id) -> Result<ChangeSet> {
    db.conn()
        .query_row(
            &format!("SELECT {SET_COLS} FROM change_set s WHERE s.id = ?1"),
            [id],
            set_from_row,
        )
        .optional()
        .db()?
        .ok_or_else(|| not_found("change", id))
}

/// Newest first, optionally only one actor's.
pub fn list(db: &Db, limit: usize, actor: Option<Actor>) -> Result<Vec<ChangeSet>> {
    let c = db.conn();
    let mut stmt = c
        .prepare(&format!(
            "SELECT {SET_COLS} FROM change_set s WHERE ?1 IS NULL OR s.actor = ?1 ORDER BY s.id DESC LIMIT ?2"
        ))
        .db()?;
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = stmt
        .query_map(params![actor.map(Actor::as_str), limit], set_from_row)
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

/// The rows a change wrote, in the order it wrote them.
pub fn entries(db: &Db, id: Id) -> Result<Vec<ChangeEntry>> {
    let c = db.conn();
    let mut stmt = c
        .prepare("SELECT kind, entity_id, op, before, after FROM change_entry WHERE change_set_id = ?1 ORDER BY id")
        .db()?;
    let rows = stmt
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .db()?;
    let mut out = Vec::new();
    for row in rows {
        let (kind, entity_id, op, before, after): (String, Id, String, Option<String>, Option<String>) = row.db()?;
        let json = |s: Option<String>| s.map(|s| serde_json::from_str(&s)).transpose();
        out.push(ChangeEntry {
            kind,
            entity_id,
            op,
            before: json(before)?,
            after: json(after)?,
        });
    }
    Ok(out)
}

// ----------------------------------------------------------------------------------------------- undo

/// Revert change `id` as a new change by `actor`. All or nothing: when a row it wrote has changed since, nothing
/// is reverted and the error names the fields. Returns the change undone and the new change's id.
pub fn undo(db: &Db, actor: Actor, id: Id) -> Result<(ChangeSet, Option<Id>)> {
    let target = get(db, id)?;
    if target.undone_at.is_some() {
        let by: Option<Id> = db
            .conn()
            .query_row(
                "SELECT id FROM change_set WHERE undoes = ?1 ORDER BY id DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()
            .db()?;
        let redo = by.map(|b| format!("; undo change {b} to redo it")).unwrap_or_default();
        return Err(Error::Invalid(format!("change {id} was already undone{redo}")));
    }
    let entries = entries(db, id)?;
    let ((), new_id) = record_as(db, actor, "undo_change", Some(id), || {
        let c = db.conn();
        let mut conflicts = Vec::new();
        for e in entries.iter().rev() {
            revert(&c, e, &mut conflicts)?;
        }
        if !conflicts.is_empty() {
            return Err(Error::Invalid(format!(
                "change {id} cannot be undone, so nothing was changed: {}",
                conflicts.join("; ")
            )));
        }
        let now = now_text();
        c.execute("UPDATE change_set SET undone_at = ?1 WHERE id = ?2", params![now, id])
            .db()?;
        if let Some(previous) = target.undoes {
            // Undoing an undo redoes the original: it is no longer undone.
            c.execute("UPDATE change_set SET undone_at = NULL WHERE id = ?1", [previous])
                .db()?;
        }
        Ok(((), format!("Undid change {id}: {}", target.summary)))
    })?;
    Ok((get(db, id)?, new_id))
}

fn row_json(c: &Connection, table: &str, id: Id) -> Result<Option<Map<String, Json>>> {
    let cols = columns(c, table)?;
    let s: Option<String> = c
        .query_row(
            &format!("SELECT {} FROM {table} WHERE id = ?1", json_object(table, &cols)),
            [id],
            |r| r.get(0),
        )
        .optional()
        .db()?;
    s.map(|s| parse_obj(Some(s))).transpose()
}

fn sql_value(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Integer((*b).into()),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Value::Integer(i),
            None => Value::Real(n.as_f64().unwrap_or_default()),
        },
        Json::String(s) => Value::Text(s.clone()),
        other => Value::Text(other.to_string()),
    }
}

fn short(v: Option<&Json>) -> String {
    match v {
        None | Some(Json::Null) => "empty".into(),
        Some(Json::String(s)) => format!("{:?}", sql::truncate_chars(s, 40)),
        Some(other) => sql::truncate_chars(&other.to_string(), 40),
    }
}

/// Columns of `cur` that differ from `expected` (ignoring `updated_at`), described for an error message.
fn drift(cur: &Map<String, Json>, expected: &Map<String, Json>) -> Vec<String> {
    expected
        .iter()
        .filter(|(k, v)| k.as_str() != TOUCHED && cur.get(*k) != Some(*v))
        .map(|(k, v)| format!("{k} is now {} instead of {}", short(cur.get(k)), short(Some(v))))
        .collect()
}

fn revert(c: &Connection, e: &ChangeEntry, conflicts: &mut Vec<String>) -> Result<()> {
    let table = LOGGED
        .iter()
        .find(|t| **t == e.kind)
        .ok_or_else(|| Error::Storage(format!("change entry for unknown table {}", e.kind)))?;
    let label = format!("{table} {}", e.entity_id);
    let obj = |v: &Option<Json>| match v {
        Some(Json::Object(m)) => Ok(m.clone()),
        _ => Err(Error::Storage(format!("change entry for {label} has no row"))),
    };
    let current = row_json(c, table, e.entity_id)?;
    match e.op.as_str() {
        "create" => match current {
            None => {}
            Some(cur) if SOFT.contains(table) => {
                if cur.get("deleted_at").is_some_and(Json::is_null) {
                    let sets = vec![("deleted_at", Value::Text(now_text()))];
                    sql::update_row(c, table, e.entity_id, sets)?;
                }
            }
            Some(cur) => {
                let changed = drift(&cur, &obj(&e.after)?);
                if changed.is_empty() {
                    c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [e.entity_id])
                        .db()?;
                } else {
                    conflicts.push(format!("{label} was edited since ({})", changed.join(", ")));
                }
            }
        },
        "update" => {
            let Some(cur) = current else {
                conflicts.push(format!("{label} no longer exists"));
                return Ok(());
            };
            let changed = drift(&cur, &obj(&e.after)?);
            if !changed.is_empty() {
                conflicts.push(format!("{label} changed since: {}", changed.join(", ")));
                return Ok(());
            }
            let before = obj(&e.before)?;
            let mut sets: Vec<(&str, Value)> = before.iter().map(|(k, v)| (k.as_str(), sql_value(v))).collect();
            if cur.contains_key(TOUCHED) {
                sets.push((TOUCHED, Value::Text(now_text())));
            }
            sql::update_row(c, table, e.entity_id, sets)?;
        }
        "delete" => {
            if current.is_some() {
                conflicts.push(format!("{label} exists again"));
                return Ok(());
            }
            let row = obj(&e.before)?;
            let cols: Vec<&str> = row.keys().map(String::as_str).collect();
            let values: Vec<Value> = row.values().map(sql_value).collect();
            c.execute(
                &format!(
                    "INSERT INTO {table} ({}) VALUES ({})",
                    cols.join(", "),
                    sql::placeholders(1, cols.len())
                ),
                rusqlite::params_from_iter(values),
            )
            .db()?;
        }
        other => return Err(Error::Storage(format!("change entry with unknown op {other}"))),
    }
    Ok(())
}
