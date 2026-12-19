//! Shared logic ported from `services.py` plus the query parts of `views.py` (stats, applications) and the
//! export_* management commands (selection of what to score, extract or prepare).

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use chrono::NaiveDate;
use regex::Regex;
use rusqlite::types::Value;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use types::domain::{DocumentKind, Id, PositionStatus, Source};
use types::mcp::{
    CoverLetterExample, LastScan, MatchInfo, StatusOutput, TailorContext, TailorPosition, TailoredCvInfo, UpsertCounts,
};
use types::scrape::Job;
use types::urls::{normalize_url, APPLY_SUFFIXES};
use types::Result;

use crate::positions::{self, PositionItem, Where};
use crate::sql::{self, fmt_dt, now, SqlResult};
use crate::{comments, companies, documents, profile, scans, Db};

// ------------------------------------------------------------------------------------- upsert_jobs

/// `services.upsert_jobs`. Positions are matched per company by normalised URL (by exact title among URL-less
/// positions when the job has no URL). Matches get `last_seen_at` now, are reopened, have empty fields filled,
/// a longer description replaces the stored one and `posted_at` is refreshed when given. Others are created
/// with `source`. With `complete`, open scan/extension positions with a URL that were not in `jobs` are closed.
/// Filtered-out jobs count as missing. `found` counts every job, `kept` = found - filtered (jobs without a title
/// are skipped but still counted as kept, like the Python).
///
/// A job matching a deleted position is skipped when it comes from a scan (`skipped_deleted`), and restores the
/// position otherwise: a captured page was chosen by the user. A live match always wins over a deleted one.
pub fn upsert_jobs(
    db: &Db,
    company_id: Id,
    jobs: &[Job],
    source: Source,
    complete: bool,
    apply_filters: bool,
) -> Result<UpsertCounts> {
    let c = db.conn();
    companies::get_c(&c, company_id)?;
    let filters = profile::filters_of(&profile::get_c(&c)?);
    let now_s = fmt_dt(now());
    let tx = c.unchecked_transaction().db()?;

    // Existing positions, newest first like Django's default ordering: first match wins. Deleted ones last.
    let existing = {
        let mut stmt = tx
            .prepare(&format!(
                "SELECT {}, p.deleted_at IS NOT NULL FROM position p /* incl. deleted */ WHERE p.company_id = ?1
                 ORDER BY p.deleted_at IS NOT NULL, p.first_seen_at DESC, p.id DESC",
                positions::COLS
            ))
            .db()?;
        let rows = stmt
            .query_map([company_id], |r| {
                Ok((positions::from_row(r)?, r.get::<_, bool>(positions::N_COLS)?))
            })
            .db()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().db()?
    };
    let mut deleted: HashSet<Id> = HashSet::new();
    let mut by_url: HashMap<String, Id> = HashMap::new();
    let mut by_title: HashMap<String, Id> = HashMap::new();
    let mut rows: HashMap<Id, types::domain::Position> = HashMap::new();
    for (p, is_deleted) in existing {
        if is_deleted {
            deleted.insert(p.id);
        }
        if p.url.is_empty() {
            by_title.entry(p.title.clone()).or_insert(p.id);
        } else {
            by_url.entry(normalize_url(&p.url)).or_insert(p.id);
        }
        rows.insert(p.id, p);
    }

    let mut seen: HashSet<String> = HashSet::new();
    let (mut new, mut updated, mut filtered, mut skipped_deleted) = (0u32, 0u32, 0u32, 0u32);
    for j in jobs {
        let title = j.title.trim();
        let url = j.url.trim();
        if title.is_empty() {
            continue;
        }
        if apply_filters && !filters.passes(title, &j.location) {
            filtered += 1;
            continue;
        }
        let norm = normalize_url(url);
        seen.insert(norm.clone());
        let found = if url.is_empty() {
            by_title.get(title).copied()
        } else {
            by_url.get(&norm).copied()
        };
        if let Some(id) = found.filter(|id| deleted.contains(id)) {
            if source == Source::Scan {
                skipped_deleted += 1;
                continue;
            }
            deleted.remove(&id);
        }
        match found.and_then(|id| rows.get_mut(&id)) {
            Some(pos) => {
                pos.is_open = true;
                pos.closed_at = None;
                for (field, value) in [
                    (&mut pos.location, &j.location),
                    (&mut pos.description, &j.description),
                    (&mut pos.external_id, &j.external_id),
                    (&mut pos.salary, &j.salary),
                ] {
                    if !value.is_empty() && field.is_empty() {
                        field.clone_from(value);
                    }
                }
                if j.posted_at.is_some() {
                    pos.posted_at = j.posted_at;
                }
                if j.description.chars().count() > pos.description.chars().count() {
                    pos.description.clone_from(&j.description);
                }
                tx.execute(
                    "UPDATE position SET last_seen_at = ?1, deleted_at = NULL, is_open = 1, closed_at = NULL, location = ?2,
                        description = ?3, external_id = ?4, salary = ?5, posted_at = ?6, updated_at = ?1
                     WHERE id = ?7",
                    params![
                        now_s,
                        pos.location,
                        pos.description,
                        pos.external_id,
                        pos.salary,
                        sql::dt_value(pos.posted_at),
                        pos.id
                    ],
                )
                .db()?;
                updated += 1;
            }
            None => {
                tx.execute(
                    "INSERT INTO position (company_id, title, url, location, description, external_id, salary,
                        source, status, posted_at, first_seen_at, last_seen_at, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'new', ?9, ?10, ?10, ?10, ?10)",
                    params![
                        company_id,
                        title,
                        url,
                        j.location,
                        j.description,
                        j.external_id,
                        j.salary,
                        source.as_str(),
                        sql::dt_value(j.posted_at),
                        now_s
                    ],
                )
                .db()?;
                let id = tx.last_insert_rowid();
                let pos = positions::get_c(&tx, id)?;
                if url.is_empty() {
                    by_title.entry(title.to_string()).or_insert(id);
                } else {
                    by_url.entry(norm).or_insert(id);
                }
                rows.insert(id, pos);
                new += 1;
            }
        }
    }

    let mut closed = 0u32;
    if complete {
        for pos in rows.values() {
            let closable = pos.is_open
                && !deleted.contains(&pos.id)
                && matches!(pos.source, Source::Scan | Source::Extension)
                && !pos.url.is_empty()
                && !seen.contains(&normalize_url(&pos.url));
            if closable {
                tx.execute(
                    "UPDATE position SET is_open = 0, closed_at = ?1 WHERE id = ?2",
                    params![now_s, pos.id],
                )
                .db()?;
                closed += 1;
            }
        }
    }
    tx.commit().db()?;
    let found = u32::try_from(jobs.len()).unwrap_or(u32::MAX);
    Ok(UpsertCounts {
        found,
        kept: found - filtered,
        filtered_out: filtered,
        new,
        updated,
        closed,
        skipped_deleted,
    })
}

// ------------------------------------------------------------------------------------------- stats

fn count(c: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<u32> {
    c.query_row(sql, params, |r| r.get(0)).db()
}

/// `GET /api/stats/` and the `status` tool.
pub fn stats(db: &Db) -> Result<StatusOutput> {
    let c = db.conn();
    let p = profile::get_c(&c)?;
    let n = |sql: &str| count(&c, sql, []);
    let by_status = {
        let mut stmt = c
            .prepare("SELECT status, COUNT(*) FROM live_position GROUP BY status ORDER BY status")
            .db()?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .db()?;
        let mut m = Map::new();
        for row in rows {
            let (status, n) = row.db()?;
            m.insert(status, Json::from(n));
        }
        m
    };
    Ok(StatusOutput {
        companies: n("SELECT COUNT(*) FROM live_company")?,
        companies_unscrapable: n("SELECT COUNT(*) FROM live_company WHERE scrape_status = 'unscrapable'")?,
        companies_untested: n(
            "SELECT COUNT(*) FROM live_company WHERE scrape_status = 'untested' AND careers_url != ''",
        )?,
        companies_missing_url: n("SELECT COUNT(*) FROM live_company WHERE careers_url = ''")?,
        positions_open: n("SELECT COUNT(*) FROM live_position WHERE is_open = 1")?,
        positions_new: n("SELECT COUNT(*) FROM live_position WHERE is_open = 1 AND status = 'new'")?,
        positions_unscored: n("SELECT COUNT(*) FROM live_position WHERE is_open = 1 AND match_score IS NULL")?,
        positions_skills_pending: n("SELECT COUNT(*) FROM live_position
             WHERE is_open = 1 AND skills_extracted_at IS NULL AND description != ''")?,
        positions_ready: n("SELECT COUNT(*) FROM live_position
             WHERE is_open = 1 AND prepared_at IS NOT NULL AND status IN ('new', 'looking')")?,
        positions_ready_closed: n("SELECT COUNT(*) FROM live_position
             WHERE is_open = 0 AND prepared_at IS NOT NULL AND status IN ('new', 'looking')")?,
        positions_stale_score: count(
            &c,
            "SELECT COUNT(*) FROM live_position WHERE is_open = 1 AND match_score IS NOT NULL
                AND (match_profile_version IS NULL OR match_profile_version != ?1)",
            [p.version],
        )?,
        captures_pending: n("SELECT COUNT(*) FROM capture WHERE status = 'pending'")?,
        snapshots_needing_review: n("SELECT COUNT(*) FROM snapshot
             WHERE status = 'needs_review' AND company_id IN (SELECT id FROM live_company)")?,
        profile_needs_extraction: p.needs_extraction(),
        by_status,
        last_scan: scans::last_run_c(&c)?.map(|r| LastScan {
            id: r.id,
            started_at: r.started_at,
            finished_at: r.finished_at,
        }),
    })
}

// ------------------------------------------------------------------------------------ applications

/// One row of the Applications page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationRow {
    pub id: Id,
    pub title: String,
    pub company_name: String,
    pub status: PositionStatus,
    pub applied_at: Option<NaiveDate>,
    pub interviewed_at: Option<NaiveDate>,
    pub rejected_at: Option<NaiveDate>,
}

/// Positions with an application, interview or rejection date; oldest application first, undated last.
pub fn applications(db: &Db) -> Result<Vec<ApplicationRow>> {
    let c = db.conn();
    let mut stmt = c
        .prepare(
            "SELECT p.id, p.title, c.name, p.status, p.applied_at, p.interviewed_at, p.rejected_at
             FROM live_position p JOIN live_company c ON c.id = p.company_id
             WHERE p.applied_at IS NOT NULL OR p.interviewed_at IS NOT NULL OR p.rejected_at IS NOT NULL
             ORDER BY p.applied_at IS NULL, p.applied_at, p.id",
        )
        .db()?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ApplicationRow {
                id: r.get(0)?,
                title: r.get(1)?,
                company_name: r.get(2)?,
                status: sql::enum_col(r, 3, PositionStatus::parse)?,
                applied_at: sql::opt_date(r, 4)?,
                interviewed_at: sql::opt_date(r, 5)?,
                rejected_at: sql::opt_date(r, 6)?,
            })
        })
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

// ---------------------------------------------------------------------------- find_position_by_url

/// The position whose posting the given page (posting or its application form) belongs to. Tries the
/// normalised URL (with `/apply`-style suffixes stripped) among positions on the same host, then Greenhouse's
/// `?gh_jid=`, then an external id of 6+ characters inside the path (prepared or new/looking positions only).
/// Prepared positions win, then the newest.
pub fn find_position_by_url(db: &Db, url: &str) -> Result<Option<PositionItem>> {
    if url.is_empty() {
        return Ok(None);
    }
    let c = db.conn();
    let norm = normalize_url(url);
    let mut candidates: HashSet<String> = HashSet::from([norm.clone()]);
    for suffix in APPLY_SUFFIXES {
        if let Some(stripped) = norm.strip_suffix(suffix) {
            candidates.insert(stripped.to_string());
        }
    }
    let order = "p.prepared_at DESC, p.first_seen_at DESC, p.id DESC";

    let mut w = Where::default();
    w.raw("p.url != ''");
    w.bind(
        "p.url LIKE {} ESCAPE '\\'",
        sql::text(sql::like_contains(&netloc(&norm))),
    );
    let (where_sql, params) = w.finish();
    for item in positions::query_items(&c, &where_sql, params, order, None, None)? {
        if candidates.contains(&normalize_url(&item.position.url)) {
            return Ok(Some(item));
        }
    }

    let parsed = url::Url::parse(url).ok();
    let gh = parsed.as_ref().and_then(|u| {
        u.query_pairs()
            .find(|(k, v)| k == "gh_jid" && !v.is_empty())
            .map(|(_, v)| v.into_owned())
    });
    if let Some(gh) = gh {
        let found = positions::query_items(&c, "p.external_id = ?2", vec![sql::text(gh)], order, Some(1), None)?;
        if let Some(item) = found.into_iter().next() {
            return Ok(Some(item));
        }
    }

    let path = match &parsed {
        Some(u) => u.path().to_string(),
        None => url.split(['?', '#']).next().unwrap_or("").to_string(),
    };
    let items = positions::query_items(
        &c,
        "p.external_id != '' AND (p.prepared_at IS NOT NULL OR p.status IN ('new', 'looking'))",
        vec![],
        order,
        None,
        None,
    )?;
    Ok(items.into_iter().find(|item| {
        let ext = &item.position.external_id;
        ext.chars().count() >= 6 && path.contains(ext.as_str())
    }))
}

/// `urlsplit(url).netloc`: host plus port (and userinfo), empty when not a URL.
fn netloc(norm: &str) -> String {
    let Ok(u) = url::Url::parse(norm) else {
        return String::new();
    };
    let mut out = String::new();
    if !u.username().is_empty() {
        out.push_str(u.username());
        if let Some(p) = u.password() {
            out.push(':');
            out.push_str(p);
        }
        out.push('@');
    }
    out.push_str(u.host_str().unwrap_or(""));
    if let Some(port) = u.port() {
        out.push_str(&format!(":{port}"));
    }
    out
}

// ------------------------------------------------------------------------- contact and autofill

fn email_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[\w.+-]+@[\w-]+\.[\w.]+").unwrap_or_else(|e| panic!("static regex: {e}")))
}

fn str_field(data: &Json, key: &str) -> String {
    data.get(key).and_then(Json::as_str).unwrap_or("").to_string()
}

fn candidate_contact_c(c: &Connection) -> Result<(String, String)> {
    let data = profile::get_c(c)?.data;
    let name = str_field(&data, "name");
    let mut email = str_field(&data, "email");
    if email.is_empty() {
        let source = documents::base_cv_c(c)?.map(|d| d.source).unwrap_or_default();
        email = email_re()
            .find(&source)
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
    }
    let location = str_field(&data, "location");
    let contact = [email, location]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    Ok((name, contact))
}

/// Name and contact line ("email | location") for cover letters: from the structured profile, the email
/// falling back to the first address in the base CV source.
pub fn candidate_contact(db: &Db) -> Result<(String, String)> {
    candidate_contact_c(&db.conn())
}

/// Keys of `Profile.application_fields` the extension fills, in order.
pub const APPLICATION_FIELDS: &[&str] = &[
    "first_name",
    "last_name",
    "email",
    "phone",
    "city",
    "country",
    "linkedin",
    "github",
    "website",
    "current_company",
    "current_title",
];

/// The profile's application details (every key of `APPLICATION_FIELDS` plus `full_name`), name and email
/// filled from the structured profile / base CV when blank.
pub fn application_fields(db: &Db) -> Result<Map<String, Json>> {
    let c = db.conn();
    let stored = profile::get_c(&c)?.application_fields;
    let mut fields: HashMap<&str, String> = APPLICATION_FIELDS
        .iter()
        .map(|k| {
            let v = match stored.get(*k) {
                Some(Json::String(s)) => s.clone(),
                Some(Json::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            (*k, v)
        })
        .collect();
    let (name, contact) = candidate_contact_c(&c)?;
    let blank = |f: &HashMap<&str, String>, k: &str| f.get(k).is_none_or(|v| v.is_empty());
    if !name.is_empty() && blank(&fields, "first_name") && blank(&fields, "last_name") {
        let (first, last) = name.split_once(' ').unwrap_or((name.as_str(), ""));
        fields.insert("first_name", first.to_string());
        fields.insert("last_name", last.to_string());
    }
    if blank(&fields, "email") {
        let email = email_re().find(&contact).map(|m| m.as_str().to_string());
        fields.insert("email", email.unwrap_or_default());
    }
    let get = |k: &str| fields.get(k).cloned().unwrap_or_default();
    let full_name = [get("first_name"), get("last_name")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = Map::new();
    for k in APPLICATION_FIELDS {
        out.insert(k.to_string(), Json::String(get(k)));
    }
    out.insert("full_name".into(), Json::String(full_name));
    Ok(out)
}

// ------------------------------------------------------------------------------- /tailor and /prep

/// `context.json` of `/tailor` and `/prep`.
pub fn tailor_context(db: &Db, position_id: Id) -> Result<TailorContext> {
    let c = db.conn();
    let item = positions::get_item_c(&c, position_id)?;
    let pos = &item.position;
    let p = profile::get_c(&c)?;
    let tailored = documents::for_position_kind_c(&c, position_id, DocumentKind::Cv)?;
    let tailored_cv = match &tailored {
        Some(doc) => {
            let (revisions, sent) = documents::revision_counts_c(&c, doc.id)?;
            TailoredCvInfo {
                exists: true,
                document_id: Some(doc.id),
                revisions,
                sent: sent > 0,
            }
        }
        None => TailoredCvInfo {
            exists: false,
            document_id: None,
            revisions: 0,
            sent: false,
        },
    };
    Ok(TailorContext {
        position: TailorPosition {
            id: pos.id,
            company: item.company_name.clone(),
            title: pos.title.clone(),
            location: pos.location.clone(),
            salary: pos.salary.clone(),
            url: pos.url.clone(),
            status: pos.status.as_str().to_string(),
            description: sql::truncate_chars(&pos.description, 20000),
        },
        match_info: MatchInfo {
            score: pos.match_score,
            rationale: pos.match_rationale.clone(),
        },
        comments: comments::list_c(&c, position_id)?.into_iter().map(|c| c.text).collect(),
        profile: p.data,
        preferences: p.preferences,
        projects: p.projects,
        tailored_cv,
    })
}

/// Up to `limit` earlier cover letters longer than 300 characters (trimmed), sent ones first, then most recently
/// updated: style examples for `/prep`.
pub fn style_examples(db: &Db, limit: usize) -> Result<Vec<CoverLetterExample>> {
    let c = db.conn();
    Ok(documents::cover_letters_for_examples(&c)?
        .into_iter()
        .filter(|(d, ..)| d.source.trim().chars().count() > 300)
        .take(limit)
        .map(|(d, company, title, sent)| CoverLetterExample {
            company,
            title,
            sent,
            text: d.source,
        })
        .collect())
}

/// `export_prep` default selection: open, not prepared, score >= `min_score`, new/looking, with a description;
/// best priority first.
pub fn select_prep_positions(db: &Db, limit: usize, min_score: i32) -> Result<Vec<PositionItem>> {
    positions::query_items(
        &db.conn(),
        "p.is_open = 1 AND p.prepared_at IS NULL AND p.match_score >= ?2 AND p.status IN ('new', 'looking')
         AND p.description != ''",
        vec![Value::Integer(min_score.into())],
        "priority DESC, p.match_score DESC, p.id",
        Some(limit),
        None,
    )
}

/// `export_prep --position`: these positions whatever their state, best priority first. Unknown ids are skipped.
pub fn prep_positions_by_ids(db: &Db, ids: &[Id]) -> Result<Vec<PositionItem>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut w = Where::default();
    w.ids("p.id", ids);
    let (where_sql, params) = w.finish();
    positions::query_items(
        &db.conn(),
        &where_sql,
        params,
        "priority DESC, p.match_score DESC, p.id",
        None,
        None,
    )
}

/// A CV already went out with an application for this position.
pub fn cv_sent(db: &Db, position_id: Id) -> Result<bool> {
    db.conn()
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM document d JOIN document_revision r ON r.document_id = d.id
                WHERE d.position_id = ?1 AND d.kind = 'cv' AND r.sent = 1)",
            [position_id],
            |r| r.get(0),
        )
        .db()
}

/// A batch of positions plus how many more match the selection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    pub positions: Vec<PositionItem>,
    pub remaining_after_this_batch: usize,
}

fn select(c: &Connection, w: Where, limit: usize) -> Result<Selection> {
    let (where_sql, params) = w.finish();
    let total = positions::count_where(c, &where_sql, params.clone())?;
    let positions = positions::query_items(
        c,
        &where_sql,
        params,
        "p.first_seen_at DESC, p.id DESC",
        Some(limit),
        None,
    )?;
    Ok(Selection {
        remaining_after_this_batch: total.saturating_sub(positions.len()),
        positions,
    })
}

/// `export_matches`: open positions; `position_ids` given: those; else unless `all`: unscored or scored with an
/// older profile version, excluding rejected / not interested. Newest first.
pub fn select_match_positions(db: &Db, all: bool, position_ids: &[Id], limit: usize) -> Result<Selection> {
    let c = db.conn();
    let version = profile::get_c(&c)?.version;
    let mut w = Where::default();
    w.raw("p.is_open = 1");
    if !position_ids.is_empty() {
        w.ids("p.id", position_ids);
    } else if !all {
        w.bind(
            "(p.match_score IS NULL OR p.match_profile_version < {})",
            Value::Integer(version.into()),
        );
        w.raw("p.status NOT IN ('rejected', 'not_interested')");
    }
    select(&c, w, limit)
}

/// `export_matches` `decisions`: positions the user has decided on (passed on, or looking at, applied to or further),
/// most recently changed first, deleted ones excluded. /match calibrates against them.
pub fn match_decisions(db: &Db, limit: usize) -> Result<Vec<PositionItem>> {
    let c = db.conn();
    let mut w = Where::default();
    w.raw("p.status IN ('not_interested', 'looking', 'applied', 'interviewed', 'offer', 'rejected')");
    let (where_sql, params) = w.finish();
    positions::query_items(
        &c,
        &where_sql,
        params,
        "p.updated_at DESC, p.id DESC",
        Some(limit),
        None,
    )
}

/// `export_skills`: positions with a description; `position_ids` given: those; else open ones (unless
/// `include_closed`), not extracted yet (unless `all`), with score >= `min_score` when given. Newest first.
pub fn select_skill_positions(
    db: &Db,
    all: bool,
    include_closed: bool,
    position_ids: &[Id],
    min_score: Option<i32>,
    limit: usize,
) -> Result<Selection> {
    let c = db.conn();
    let mut w = Where::default();
    w.raw("p.description != ''");
    if !position_ids.is_empty() {
        w.ids("p.id", position_ids);
    } else {
        if !include_closed {
            w.raw("p.is_open = 1");
        }
        if !all {
            w.raw("p.skills_extracted_at IS NULL");
        }
        if let Some(min) = min_score {
            w.bind("p.match_score >= {}", Value::Integer(min.into()));
        }
    }
    select(&c, w, limit)
}

#[cfg(test)]
mod tests;
