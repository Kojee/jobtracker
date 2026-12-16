//! Column conversions shared by every table module: RFC 3339 date-times, `YYYY-MM-DD` dates, JSON columns
//! and the string enums of `types::domain`.

use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat, Utc};
use rusqlite::types::{FromSqlError, Type, Value};
use rusqlite::{Connection, Row};
use serde::de::DeserializeOwned;
use serde::Serialize;
use types::{Error, Result};

/// The one text form date-times are written in: `2026-11-03T10:00:00.123456Z`. Fixed width, so text order is
/// time order.
pub fn fmt_dt(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Micros, true)
}

pub fn fmt_date(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Parse a stored date-time. Accepts RFC 3339 (what this crate writes) and the `YYYY-MM-DD HH:MM:SS[.f][+HH:MM]`
/// forms Django and rusqlite write, naive values being UTC.
pub fn parse_dt(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    for fmt in ["%Y-%m-%d %H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M:%S%.f%:z"] {
        if let Ok(dt) = DateTime::parse_from_str(s, fmt) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt.and_utc());
        }
    }
    None
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok()
}

fn conversion(idx: usize, msg: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, Box::new(FromSqlError::Other(msg.into())))
}

pub fn dt(row: &Row, idx: usize) -> rusqlite::Result<DateTime<Utc>> {
    let s: String = row.get(idx)?;
    parse_dt(&s).ok_or_else(|| conversion(idx, format!("bad date-time {s:?}")))
}

pub fn opt_dt(row: &Row, idx: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    match row.get::<_, Option<String>>(idx)? {
        None => Ok(None),
        Some(s) if s.trim().is_empty() => Ok(None),
        Some(s) => parse_dt(&s)
            .map(Some)
            .ok_or_else(|| conversion(idx, format!("bad date-time {s:?}"))),
    }
}

pub fn opt_date(row: &Row, idx: usize) -> rusqlite::Result<Option<NaiveDate>> {
    match row.get::<_, Option<String>>(idx)? {
        None => Ok(None),
        Some(s) if s.trim().is_empty() => Ok(None),
        Some(s) => parse_date(&s)
            .map(Some)
            .ok_or_else(|| conversion(idx, format!("bad date {s:?}"))),
    }
}

pub fn json<T: DeserializeOwned>(row: &Row, idx: usize) -> rusqlite::Result<T> {
    let s: String = row.get(idx)?;
    serde_json::from_str(&s).map_err(|e| conversion(idx, format!("bad json: {e}")))
}

pub fn enum_col<T>(row: &Row, idx: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let s: String = row.get(idx)?;
    parse(&s).ok_or_else(|| conversion(idx, format!("unexpected value {s:?}")))
}

pub fn to_json<T: Serialize + ?Sized>(v: &T) -> Result<String> {
    Ok(serde_json::to_string(v)?)
}

pub fn now() -> DateTime<Utc> {
    Utc::now()
}

pub fn now_text() -> String {
    fmt_dt(now())
}

pub fn text(s: impl Into<String>) -> Value {
    Value::Text(s.into())
}

pub fn opt_text(s: Option<String>) -> Value {
    s.map(Value::Text).unwrap_or(Value::Null)
}

pub fn dt_value(d: Option<DateTime<Utc>>) -> Value {
    opt_text(d.map(fmt_dt))
}

pub fn date_value(d: Option<NaiveDate>) -> Value {
    opt_text(d.map(fmt_date))
}

/// Map a rusqlite error to `types::Error`: constraint violations are the caller's fault, missing rows are
/// `NotFound`, the rest is storage.
pub fn db_err(e: rusqlite::Error) -> Error {
    match &e {
        rusqlite::Error::SqliteFailure(f, msg) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            Error::Invalid(msg.clone().unwrap_or_else(|| e.to_string()))
        }
        _ => crate::storage(e),
    }
}

pub trait SqlResult<T> {
    fn db(self) -> Result<T>;
}

impl<T> SqlResult<T> for rusqlite::Result<T> {
    fn db(self) -> Result<T> {
        self.map_err(db_err)
    }
}

/// `UPDATE <table> SET col = ?, ... WHERE id = ?` from a list of changes. No-op when `sets` is empty.
pub fn update_row(c: &Connection, table: &str, id: i64, sets: Vec<(&str, Value)>) -> Result<usize> {
    if sets.is_empty() {
        return Ok(0);
    }
    let cols: Vec<String> = sets
        .iter()
        .enumerate()
        .map(|(i, (col, _))| format!("{col} = ?{}", i + 1))
        .collect();
    let sql = format!("UPDATE {table} SET {} WHERE id = ?{}", cols.join(", "), sets.len() + 1);
    let mut params: Vec<Value> = sets.into_iter().map(|(_, v)| v).collect();
    params.push(Value::Integer(id));
    c.execute(&sql, rusqlite::params_from_iter(params)).db()
}

/// Run `f` inside a savepoint: committed when it returns `Ok` (outside any transaction it is one), rolled back
/// when it returns `Err`. Unlike `Connection::unchecked_transaction`, it nests.
pub fn atomic<T>(c: &Connection, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
    c.execute_batch("SAVEPOINT atomic").db()?;
    match f(c) {
        Ok(v) => {
            c.execute_batch("RELEASE atomic").db()?;
            Ok(v)
        }
        Err(e) => {
            // The rollback cannot fail in a way worth reporting over `e`.
            let _ = c.execute_batch("ROLLBACK TO atomic; RELEASE atomic");
            Err(e)
        }
    }
}

/// Escape `%`, `_` and `\` for a `LIKE ... ESCAPE '\'` pattern.
pub fn like_contains(word: &str) -> String {
    let mut out = String::with_capacity(word.len() + 2);
    out.push('%');
    for ch in word.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

/// `?N, ?N+1, ...` placeholders for an `IN (...)` list, numbered from `start`.
pub fn placeholders(start: usize, n: usize) -> String {
    (0..n).map(|i| format!("?{}", start + i)).collect::<Vec<_>>().join(", ")
}

pub fn not_found(what: &str, id: i64) -> Error {
    Error::NotFound(format!("{what} {id}"))
}

/// First `n` characters (not bytes), like Python's `s[:n]`.
pub fn truncate_chars(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_stored_date_form() {
        let want = parse_dt("2026-10-20T08:00:00Z").unwrap();
        assert_eq!(parse_dt("2026-10-20 08:00:00"), Some(want));
        assert_eq!(parse_dt("2026-10-20 08:00:00.000000+00:00"), Some(want));
        assert_eq!(parse_dt(&fmt_dt(want)), Some(want));
        assert_eq!(parse_date("2026-10-01"), NaiveDate::from_ymd_opt(2026, 10, 1));
        assert!(parse_dt("nope").is_none());
    }

    #[test]
    fn truncates_on_char_boundaries_and_escapes_like() {
        assert_eq!(truncate_chars("àèìòù", 2), "àè");
        assert_eq!(truncate_chars("ab", 5), "ab");
        assert_eq!(like_contains("50%_a"), "%50\\%\\_a%");
    }
}
