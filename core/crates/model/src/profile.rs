//! `profile` table (single row, id 1). Ported from `Profile`, `ProfileView.patch`, `upload_cv`,
//! `sync_profile_from_base` and `apply_profile`.

use chrono::{DateTime, Utc};
use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use types::domain::Profile;
use types::filters::ScanFilters;
use types::mcp::ApplyProfileOutput;
use types::{Error, Result};

use crate::sql::{self, dt_value, now_text, text, SqlResult};
use crate::Db;

const COLS: &str = "id, cv_file, cv_text, cv_uploaded_at, data, preferences, projects, filter_locations, \
    filter_keywords, filter_exclude_keywords, filter_exclude_locations, application_fields, version, \
    profile_extracted_at, updated_at";

fn from_row(r: &Row) -> rusqlite::Result<Profile> {
    Ok(Profile {
        id: r.get(0)?,
        cv_file: r.get(1)?,
        cv_text: r.get(2)?,
        cv_uploaded_at: sql::opt_dt(r, 3)?,
        data: sql::json(r, 4)?,
        preferences: r.get(5)?,
        projects: r.get(6)?,
        filter_locations: sql::json(r, 7)?,
        filter_keywords: sql::json(r, 8)?,
        filter_exclude_keywords: sql::json(r, 9)?,
        filter_exclude_locations: sql::json(r, 10)?,
        application_fields: sql::json(r, 11)?,
        version: r.get(12)?,
        profile_extracted_at: sql::opt_dt(r, 13)?,
        updated_at: sql::dt(r, 14)?,
    })
}

/// The profile, created (empty, version 0) when missing.
pub(crate) fn get_c(c: &Connection) -> Result<Profile> {
    let found = c
        .query_row(&format!("SELECT {COLS} FROM profile WHERE id = 1"), [], from_row)
        .optional()
        .db()?;
    if let Some(p) = found {
        return Ok(p);
    }
    c.execute(
        "INSERT OR IGNORE INTO profile (id, updated_at) VALUES (1, ?1)",
        [now_text()],
    )
    .db()?;
    c.query_row(&format!("SELECT {COLS} FROM profile WHERE id = 1"), [], from_row)
        .db()
}

pub fn get(db: &Db) -> Result<Profile> {
    get_c(&db.conn())
}

/// Profile fields the UI edits. `version` bumps when `data`, `preferences` or `projects` actually change.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfilePatch {
    pub data: Option<Json>,
    pub preferences: Option<String>,
    pub projects: Option<String>,
    pub filter_locations: Option<Vec<String>>,
    pub filter_keywords: Option<Vec<String>>,
    pub filter_exclude_keywords: Option<Vec<String>>,
    pub filter_exclude_locations: Option<Vec<String>>,
    /// Object of string values (first_name, email, linkedin, ...).
    pub application_fields: Option<Json>,
}

pub fn update(db: &Db, patch: &ProfilePatch) -> Result<Profile> {
    let c = db.conn();
    let current = get_c(&c)?;
    let mut sets: Vec<(&str, Value)> = Vec::new();
    let mut bump = false;
    if let Some(data) = &patch.data {
        if !data.is_object() {
            return Err(Error::Invalid("profile data must be a JSON object".into()));
        }
        bump |= *data != current.data;
        sets.push(("data", text(sql::to_json(data)?)));
    }
    if let Some(p) = &patch.preferences {
        bump |= *p != current.preferences;
        sets.push(("preferences", text(p.as_str())));
    }
    if let Some(p) = &patch.projects {
        bump |= *p != current.projects;
        sets.push(("projects", text(p.as_str())));
    }
    for (col, v) in [
        ("filter_locations", &patch.filter_locations),
        ("filter_keywords", &patch.filter_keywords),
        ("filter_exclude_keywords", &patch.filter_exclude_keywords),
        ("filter_exclude_locations", &patch.filter_exclude_locations),
    ] {
        if let Some(list) = v {
            sets.push((col, text(sql::to_json(list)?)));
        }
    }
    if let Some(fields) = &patch.application_fields {
        if !fields.is_object() {
            return Err(Error::Invalid("application_fields must be a JSON object".into()));
        }
        sets.push(("application_fields", text(sql::to_json(fields)?)));
    }
    if bump {
        sets.push(("version", Value::Integer(i64::from(current.version) + 1)));
    }
    if !sets.is_empty() {
        sets.push(("updated_at", text(now_text())));
    }
    sql::update_row(&c, "profile", 1, sets)?;
    get_c(&c)
}

/// `apply_profile`: replace the structured profile, bump the version, stamp the extraction.
pub fn apply_extracted(db: &Db, data: Json) -> Result<ApplyProfileOutput> {
    let Json::Object(map) = &data else {
        return Err(Error::Invalid("profile must be a JSON object".into()));
    };
    let keys: Vec<String> = map.keys().cloned().collect();
    let c = db.conn();
    let current = get_c(&c)?;
    let version = current.version + 1;
    let now = now_text();
    c.execute(
        "UPDATE profile SET data = ?1, version = ?2, profile_extracted_at = ?3, updated_at = ?3 WHERE id = 1",
        params![sql::to_json(&data)?, version, now],
    )
    .db()?;
    Ok(ApplyProfileOutput {
        profile_version: version,
        keys,
        change_id: None,
    })
}

/// `upload_cv`: store the uploaded file name (relative to the uploads dir) and its extracted text.
pub fn set_cv(db: &Db, cv_file: &str, cv_text: &str) -> Result<Profile> {
    set_cv_at(db, cv_file, cv_text, Utc::now())
}

pub fn set_cv_at(db: &Db, cv_file: &str, cv_text: &str, uploaded_at: DateTime<Utc>) -> Result<Profile> {
    let c = db.conn();
    get_c(&c)?;
    c.execute(
        "UPDATE profile SET cv_file = ?1, cv_text = ?2, cv_uploaded_at = ?3, updated_at = ?4 WHERE id = 1",
        params![cv_file, cv_text, dt_value(Some(uploaded_at)), now_text()],
    )
    .db()?;
    get_c(&c)
}

/// `sync_profile_from_base`: keep `cv_text` in step with the base CV so `/profile` notices edits. Returns
/// whether it changed.
pub fn sync_cv_text(db: &Db, source: &str) -> Result<bool> {
    let c = db.conn();
    let p = get_c(&c)?;
    if p.cv_text == source {
        return Ok(false);
    }
    let now = now_text();
    c.execute(
        "UPDATE profile SET cv_text = ?1, cv_uploaded_at = ?2, updated_at = ?2 WHERE id = 1",
        params![source, now],
    )
    .db()?;
    Ok(true)
}

pub(crate) fn filters_of(p: &Profile) -> ScanFilters {
    ScanFilters {
        keywords: p.filter_keywords.clone(),
        locations: p.filter_locations.clone(),
        exclude_locations: p.filter_exclude_locations.clone(),
        exclude_keywords: p.filter_exclude_keywords.clone(),
    }
}

/// The scan filters stored on the profile.
pub fn scan_filters(db: &Db) -> Result<ScanFilters> {
    Ok(filters_of(&get(db)?))
}

/// The structured profile is empty (`not profile.data` in Python).
pub fn data_is_empty(data: &Json) -> bool {
    match data {
        Json::Null => true,
        Json::Object(m) => m.is_empty(),
        Json::Array(a) => a.is_empty(),
        Json::String(s) => s.is_empty(),
        Json::Bool(b) => !b,
        Json::Number(n) => n.as_f64() == Some(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn get_creates_the_single_row() {
        let db = Db::open_in_memory().unwrap();
        let p = get(&db).unwrap();
        assert_eq!((p.id, p.version), (1, 0));
        assert_eq!(p.data, json!({}));
        assert!(data_is_empty(&p.data));
        assert_eq!(get(&db).unwrap().id, 1);
    }

    #[test]
    fn version_bumps_only_when_profile_content_changes() {
        let db = Db::open_in_memory().unwrap();
        let p = update(
            &db,
            &ProfilePatch {
                preferences: Some("remote".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p.version, 1);
        let p = update(
            &db,
            &ProfilePatch {
                preferences: Some("remote".into()),
                filter_keywords: Some(vec!["engineer".into()]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p.version, 1, "same preferences, filters only: no bump");
        assert_eq!(scan_filters(&db).unwrap().keywords, ["engineer"]);
        let p = update(
            &db,
            &ProfilePatch {
                projects: Some("- jobtracker".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p.version, 2);
        let out = apply_extracted(&db, json!({"name": "Ada", "skills": []})).unwrap();
        assert_eq!(out.profile_version, 3);
        assert_eq!(out.keys, ["name", "skills"]);
        let p = get(&db).unwrap();
        assert!(p.profile_extracted_at.is_some());
        assert!(apply_extracted(&db, json!([1])).is_err());
    }

    #[test]
    fn needs_extraction_follows_cv_upload() {
        let db = Db::open_in_memory().unwrap();
        assert!(!get(&db).unwrap().needs_extraction());
        let p = set_cv(&db, "cv/cv.tex", "\\documentclass{article}").unwrap();
        assert!(p.needs_extraction());
        apply_extracted(&db, json!({"name": "Ada"})).unwrap();
        assert!(!get(&db).unwrap().needs_extraction());
        assert!(!sync_cv_text(&db, "\\documentclass{article}").unwrap());
        assert!(sync_cv_text(&db, "edited").unwrap());
        let p = get(&db).unwrap();
        assert_eq!(p.cv_text, "edited");
        assert!(p.needs_extraction());
    }
}
