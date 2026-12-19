//! `position` table. Ported from `Position`, `PositionViewSet` (filters, ordering, status-date stamping, the
//! Apply queue) and the position updates of `apply_matches` / `apply_prep`.

use chrono::{DateTime, Local, NaiveDate, Utc};
use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use types::domain::{Id, Position, PositionStatus, QuestionAnswer, Source, FRESHNESS_BONUS, STALE_PENALTY};
use types::mcp::MatchScore;
use types::urls::normalize_url;
use types::{Error, Result};

use crate::sql::{self, date_value, dt_value, fmt_dt, not_found, now, text, SqlResult};
use crate::Db;

/// Every column, `p.` aliased, in `from_row` order.
pub(crate) const COLS: &str = "p.id, p.company_id, p.title, p.url, p.location, p.description, p.salary, \
    p.external_id, p.source, p.status, p.applied_at, p.interviewed_at, p.rejected_at, p.next_action, p.contact, \
    p.notes, p.is_open, p.first_seen_at, p.last_seen_at, p.closed_at, p.match_score, p.match_rationale, \
    p.match_profile_version, p.matched_at, p.skills_extracted_at, p.posted_at, p.prepared_at, p.prep_note, \
    p.prep_answers, p.created_at, p.updated_at, p.pass_reason";
pub(crate) const N_COLS: usize = 32;

pub(crate) fn from_row(r: &Row) -> rusqlite::Result<Position> {
    Ok(Position {
        id: r.get(0)?,
        company_id: r.get(1)?,
        title: r.get(2)?,
        url: r.get(3)?,
        location: r.get(4)?,
        description: r.get(5)?,
        salary: r.get(6)?,
        external_id: r.get(7)?,
        source: sql::enum_col(r, 8, Source::parse)?,
        status: sql::enum_col(r, 9, PositionStatus::parse)?,
        applied_at: sql::opt_date(r, 10)?,
        interviewed_at: sql::opt_date(r, 11)?,
        rejected_at: sql::opt_date(r, 12)?,
        next_action: r.get(13)?,
        contact: r.get(14)?,
        notes: r.get(15)?,
        is_open: r.get(16)?,
        first_seen_at: sql::dt(r, 17)?,
        last_seen_at: sql::dt(r, 18)?,
        closed_at: sql::opt_dt(r, 19)?,
        match_score: r.get(20)?,
        match_rationale: r.get(21)?,
        match_profile_version: r.get(22)?,
        matched_at: sql::opt_dt(r, 23)?,
        skills_extracted_at: sql::opt_dt(r, 24)?,
        posted_at: sql::opt_dt(r, 25)?,
        prepared_at: sql::opt_dt(r, 26)?,
        prep_note: r.get(27)?,
        prep_answers: sql::json(r, 28)?,
        created_at: sql::dt(r, 29)?,
        updated_at: sql::dt(r, 30)?,
        pass_reason: r.get(31)?,
    })
}

/// `Position::priority_at` in SQL, `?1` being "now" as RFC 3339 text: match score plus the freshness bonus for
/// the exact age (fractional days) since `posted_at` (else `first_seen_at`), like Django's
/// `freshness >= now - timedelta(days=n)`.
pub(crate) fn priority_sql() -> String {
    let age = "(julianday(?1) - julianday(COALESCE(p.posted_at, p.first_seen_at)))";
    let whens: String = FRESHNESS_BONUS
        .iter()
        .map(|(days, points)| format!(" WHEN {age} <= {days} THEN {points}"))
        .collect();
    format!("(COALESCE(p.match_score, 0) + CASE{whens} ELSE {STALE_PENALTY} END)")
}

/// A position with its company name and the derived columns the lists show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionItem {
    #[serde(flatten)]
    pub position: Position,
    pub company_name: String,
    pub priority: i32,
    /// Scored with an older profile version than the current one.
    pub score_stale: bool,
    pub comment_count: u32,
    pub has_tailored_cv: bool,
    pub has_cover_letter: bool,
}

impl PositionItem {
    /// Freshness reference date (posted, else first seen).
    pub fn freshness(&self) -> DateTime<Utc> {
        self.position.freshness()
    }
}

fn item_select() -> String {
    format!(
        "SELECT {COLS}, c.name, {priority} AS priority,
            (p.match_score IS NOT NULL AND (p.match_profile_version IS NULL
                OR p.match_profile_version != COALESCE((SELECT version FROM profile WHERE id = 1), 0))),
            (SELECT COUNT(*) FROM comment cm WHERE cm.position_id = p.id),
            EXISTS (SELECT 1 FROM document d WHERE d.position_id = p.id AND d.kind = 'cv'),
            EXISTS (SELECT 1 FROM document d WHERE d.position_id = p.id AND d.kind = 'cover_letter')
         FROM live_position p JOIN live_company c ON c.id = p.company_id",
        priority = priority_sql()
    )
}

fn item_from_row(r: &Row) -> rusqlite::Result<PositionItem> {
    Ok(PositionItem {
        position: from_row(r)?,
        company_name: r.get(N_COLS)?,
        priority: r.get(N_COLS + 1)?,
        score_stale: r.get(N_COLS + 2)?,
        comment_count: r.get(N_COLS + 3)?,
        has_tailored_cv: r.get(N_COLS + 4)?,
        has_cover_letter: r.get(N_COLS + 5)?,
    })
}

/// Run `item_select() WHERE <where_sql> ORDER BY <order> LIMIT/OFFSET`. `params` continue after `?1` (now).
pub(crate) fn query_items(
    c: &Connection,
    where_sql: &str,
    params: Vec<Value>,
    order: &str,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<PositionItem>> {
    let mut sql = item_select();
    if !where_sql.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(where_sql);
    }
    if !order.is_empty() {
        sql.push_str(" ORDER BY ");
        sql.push_str(order);
    }
    match (limit, offset) {
        (Some(l), o) => sql.push_str(&format!(" LIMIT {l} OFFSET {}", o.unwrap_or(0))),
        (None, Some(o)) => sql.push_str(&format!(" LIMIT -1 OFFSET {o}")),
        (None, None) => {}
    }
    let mut all = vec![text(fmt_dt(now()))];
    all.extend(params);
    let mut stmt = c.prepare(&sql).db()?;
    let rows = stmt.query_map(rusqlite::params_from_iter(all), item_from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

pub(crate) fn count_where(c: &Connection, where_sql: &str, params: Vec<Value>) -> Result<usize> {
    let mut sql = "SELECT COUNT(*) FROM live_position p JOIN live_company c ON c.id = p.company_id".to_string();
    if !where_sql.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(where_sql);
    }
    // Numbering in `where_sql` starts at ?2 (?1 is "now" in item queries). SQLite sizes the parameter list
    // by the highest index, so binding an unused ?1 is fine.
    let mut all = Vec::new();
    if !params.is_empty() {
        all.push(text(fmt_dt(now())));
        all.extend(params);
    }
    let n: i64 = c.query_row(&sql, rusqlite::params_from_iter(all), |r| r.get(0)).db()?;
    Ok(usize::try_from(n).unwrap_or(0))
}

/// Builds a WHERE clause whose parameters are numbered from ?2.
#[derive(Default)]
pub(crate) struct Where {
    clauses: Vec<String>,
    params: Vec<Value>,
}

impl Where {
    pub(crate) fn next(&self) -> usize {
        self.params.len() + 2
    }
    pub(crate) fn raw(&mut self, clause: &str) {
        self.clauses.push(clause.to_string());
    }
    /// `clause` uses `{}` where the placeholder goes.
    pub(crate) fn bind(&mut self, clause: &str, v: Value) {
        let ph = format!("?{}", self.next());
        self.clauses.push(clause.replace("{}", &ph));
        self.params.push(v);
    }
    pub(crate) fn ids(&mut self, col: &str, ids: &[Id]) {
        let ph = sql::placeholders(self.next(), ids.len());
        self.clauses.push(format!("{col} IN ({ph})"));
        self.params.extend(ids.iter().map(|i| Value::Integer(*i)));
    }
    /// Every whitespace-separated word must appear (case-insensitively) in one of `cols`.
    pub(crate) fn words(&mut self, query: &str, cols: &[&str]) {
        for word in query.split_whitespace() {
            let ph = format!("?{}", self.next());
            let any: Vec<String> = cols.iter().map(|c| format!("{c} LIKE {ph} ESCAPE '\\'")).collect();
            self.clauses.push(format!("({})", any.join(" OR ")));
            self.params.push(text(sql::like_contains(word)));
        }
    }
    pub(crate) fn finish(self) -> (String, Vec<Value>) {
        (self.clauses.join(" AND "), self.params)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionSort {
    /// Match score plus freshness bonus, best first.
    #[default]
    Priority,
    /// Match score, highest first, unscored last.
    Score,
    /// Newest first.
    FirstSeen,
    Company,
    Title,
}

impl PositionSort {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "priority" => Self::Priority,
            "score" => Self::Score,
            "first_seen" => Self::FirstSeen,
            "company" => Self::Company,
            "title" => Self::Title,
            _ => return None,
        })
    }

    fn order_by(self) -> &'static str {
        match self {
            Self::Priority => "priority DESC, p.match_score DESC, p.first_seen_at DESC, p.id DESC",
            Self::Score => "p.match_score DESC, p.first_seen_at DESC, p.id DESC",
            Self::FirstSeen => "p.first_seen_at DESC, p.id DESC",
            Self::Company => "c.name COLLATE NOCASE, p.title COLLATE NOCASE, p.id",
            Self::Title => "p.title COLLATE NOCASE, c.name COLLATE NOCASE, p.id",
        }
    }
}

/// Filters of the positions table (`PositionViewSet.get_queryset` plus the UI toggles).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PositionFilter {
    pub status: Option<PositionStatus>,
    pub company_id: Option<Id>,
    pub source: Option<Source>,
    pub open_only: bool,
    /// Prepared by `/prep` (any status).
    pub prepared_only: bool,
    /// Words matched against title, company name and location.
    pub search: Option<String>,
    pub min_score: Option<i32>,
    pub unscored: bool,
    /// Hide applied/interviewed/offer/rejected and anything with an application date. Ignored with `status`.
    pub hide_applied: bool,
    /// Ignored with `status`.
    pub hide_not_interested: bool,
    /// Positions asking for this skill.
    pub skill_id: Option<Id>,
    pub sort: PositionSort,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Statuses a position can only reach after an application was sent.
pub const APPLIED_STATUSES: &[PositionStatus] = &[
    PositionStatus::Applied,
    PositionStatus::Interviewed,
    PositionStatus::Offer,
    PositionStatus::Rejected,
];

fn filter_where(f: &PositionFilter) -> Where {
    let mut w = Where::default();
    if let Some(s) = f.status {
        w.bind("p.status = {}", text(s.as_str()));
    }
    if let Some(id) = f.company_id {
        w.bind("p.company_id = {}", Value::Integer(id));
    }
    if let Some(s) = f.source {
        w.bind("p.source = {}", text(s.as_str()));
    }
    if f.open_only {
        w.raw("p.is_open = 1");
    }
    if f.prepared_only {
        w.raw("p.prepared_at IS NOT NULL");
    }
    if let Some(q) = &f.search {
        w.words(q, &["p.title", "c.name", "p.location"]);
    }
    if let Some(min) = f.min_score {
        w.bind("p.match_score >= {}", Value::Integer(min.into()));
    }
    if f.unscored {
        w.raw("p.match_score IS NULL");
    }
    if f.status.is_none() {
        if f.hide_applied {
            w.raw("p.status NOT IN ('applied', 'interviewed', 'offer', 'rejected') AND p.applied_at IS NULL");
        }
        if f.hide_not_interested {
            w.raw("p.status != 'not_interested'");
        }
    }
    if let Some(id) = f.skill_id {
        w.bind(
            "EXISTS (SELECT 1 FROM position_skill ps WHERE ps.position_id = p.id AND ps.skill_id = {})",
            Value::Integer(id),
        );
    }
    w
}

pub fn list(db: &Db, f: &PositionFilter) -> Result<Vec<PositionItem>> {
    let (where_sql, params) = filter_where(f).finish();
    query_items(&db.conn(), &where_sql, params, f.sort.order_by(), f.limit, f.offset)
}

/// Number of positions matching the filter (ignores sort, limit and offset).
pub fn count(db: &Db, f: &PositionFilter) -> Result<usize> {
    let (where_sql, params) = filter_where(f).finish();
    count_where(&db.conn(), &where_sql, params)
}

/// Apply queue: prepared by `/prep`, still new/looking. Open postings first, best priority first.
pub fn ready_queue(db: &Db) -> Result<Vec<PositionItem>> {
    query_items(
        &db.conn(),
        "p.prepared_at IS NOT NULL AND p.status IN ('new', 'looking')",
        vec![],
        "p.is_open DESC, priority DESC, p.match_score DESC, p.id",
        None,
        None,
    )
}

/// `find_positions` / `export_tailor --search`: words in company name or title, best score first.
pub fn search(db: &Db, query: &str, limit: usize) -> Result<Vec<PositionItem>> {
    let mut w = Where::default();
    w.words(query, &["p.title", "c.name"]);
    let (where_sql, params) = w.finish();
    query_items(
        &db.conn(),
        &where_sql,
        params,
        "p.match_score DESC, p.first_seen_at DESC, p.id DESC",
        Some(limit),
        None,
    )
}

pub(crate) fn get_c(c: &Connection, id: Id) -> Result<Position> {
    c.query_row(
        &format!("SELECT {COLS} FROM live_position p WHERE p.id = ?1"),
        [id],
        from_row,
    )
    .optional()
    .db()?
    .ok_or_else(|| not_found("position", id))
}

pub fn get(db: &Db, id: Id) -> Result<Position> {
    get_c(&db.conn(), id)
}

pub(crate) fn get_item_c(c: &Connection, id: Id) -> Result<PositionItem> {
    query_items(c, "p.id = ?2", vec![Value::Integer(id)], "", None, None)?
        .into_iter()
        .next()
        .ok_or_else(|| not_found("position", id))
}

/// One position with company name, priority and flags.
pub fn get_item(db: &Db, id: Id) -> Result<PositionItem> {
    get_item_c(&db.conn(), id)
}

/// Fields of a new position. Only `company_id` and `title` are required.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewPosition {
    pub company_id: Id,
    pub title: String,
    pub url: String,
    pub location: String,
    pub description: String,
    pub salary: String,
    pub external_id: String,
    /// Default `manual`.
    pub source: Option<Source>,
    /// Default `new`.
    pub status: Option<PositionStatus>,
    pub applied_at: Option<NaiveDate>,
    pub interviewed_at: Option<NaiveDate>,
    pub rejected_at: Option<NaiveDate>,
    pub next_action: String,
    pub contact: String,
    pub notes: String,
    /// Default true.
    pub is_open: Option<bool>,
    pub match_score: Option<i32>,
    pub posted_at: Option<DateTime<Utc>>,
    /// Default now (also `last_seen_at`).
    pub first_seen_at: Option<DateTime<Utc>>,
    pub prep_answers: Vec<QuestionAnswer>,
}

pub(crate) fn create_c(c: &Connection, new: &NewPosition) -> Result<Position> {
    let title = new.title.trim();
    if title.is_empty() {
        return Err(Error::Invalid("position title is required".into()));
    }
    let now_s = fmt_dt(now());
    let seen = new.first_seen_at.map(fmt_dt).unwrap_or_else(|| now_s.clone());
    c.execute(
        "INSERT INTO position (company_id, title, url, location, description, salary, external_id, source, status,
            applied_at, interviewed_at, rejected_at, next_action, contact, notes, is_open, first_seen_at,
            last_seen_at, match_score, posted_at, prep_answers, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?17, ?18, ?19, ?20,
            ?21, ?21)",
        params![
            new.company_id,
            title,
            new.url.trim(),
            new.location,
            new.description,
            new.salary,
            new.external_id,
            new.source.unwrap_or(Source::Manual).as_str(),
            new.status.unwrap_or(PositionStatus::New).as_str(),
            date_value(new.applied_at),
            date_value(new.interviewed_at),
            date_value(new.rejected_at),
            new.next_action,
            new.contact,
            new.notes,
            new.is_open.unwrap_or(true),
            seen,
            new.match_score,
            dt_value(new.posted_at),
            sql::to_json(&new.prep_answers)?,
            now_s,
        ],
    )
    .db()?;
    get_c(c, c.last_insert_rowid())
}

/// Add a position. One of the same company deleted earlier is restored instead when it is the same posting: same
/// normalised URL, or same title when neither has a URL.
pub fn create(db: &Db, new: &NewPosition) -> Result<Position> {
    let c = db.conn();
    match deleted_match(&c, new)? {
        Some(id) => restore_as(&c, id, new),
        None => create_c(&c, new),
    }
}

fn deleted_match(c: &Connection, new: &NewPosition) -> Result<Option<Id>> {
    let mut stmt = c
        .prepare(
            "SELECT id, url, title FROM position /* incl. deleted */
             WHERE company_id = ?1 AND deleted_at IS NOT NULL ORDER BY first_seen_at DESC, id DESC",
        )
        .db()?;
    let rows = stmt
        .query_map([new.company_id], |r| {
            Ok((r.get::<_, Id>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .db()?;
    let (url, title) = (new.url.trim(), new.title.trim());
    let norm = normalize_url(url);
    for row in rows {
        let (id, old_url, old_title) = row.db()?;
        let same = if url.is_empty() {
            old_url.is_empty() && old_title == title
        } else {
            !old_url.is_empty() && normalize_url(&old_url) == norm
        };
        if same {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Undelete a position because it was added again. The fields given in `new` replace the old ones; the rest (status,
/// score, comments, documents) is as it was.
fn restore_as(c: &Connection, id: Id, new: &NewPosition) -> Result<Position> {
    let given = |s: &str| (!s.trim().is_empty()).then(|| s.to_string());
    let patch = PositionPatch {
        title: Some(new.title.clone()),
        url: given(new.url.trim()),
        location: given(&new.location),
        description: given(&new.description),
        salary: given(&new.salary),
        external_id: given(&new.external_id),
        status: new.status,
        applied_at: new.applied_at.map(Some),
        interviewed_at: new.interviewed_at.map(Some),
        rejected_at: new.rejected_at.map(Some),
        next_action: given(&new.next_action),
        contact: given(&new.contact),
        notes: given(&new.notes),
        is_open: Some(new.is_open.unwrap_or(true)),
        ..Default::default()
    };
    sql::atomic(c, |tx| {
        tx.execute("UPDATE position SET deleted_at = NULL WHERE id = ?1", [id])
            .db()?;
        Ok(update_c(tx, id, &patch, Local::now().date_naive())?.position)
    })
}

/// Fields a user (UI, API) may change. `None` leaves a field alone; for nullable dates `Some(None)` clears it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PositionPatch {
    pub company_id: Option<Id>,
    pub title: Option<String>,
    pub url: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    pub salary: Option<String>,
    pub external_id: Option<String>,
    pub source: Option<Source>,
    pub status: Option<PositionStatus>,
    pub applied_at: Option<Option<NaiveDate>>,
    pub interviewed_at: Option<Option<NaiveDate>>,
    pub rejected_at: Option<Option<NaiveDate>>,
    pub next_action: Option<String>,
    pub contact: Option<String>,
    pub notes: Option<String>,
    pub is_open: Option<bool>,
    pub prep_note: Option<String>,
    pub prep_answers: Option<Vec<QuestionAnswer>>,
    /// Why the user passed on it (status not_interested). Trimmed.
    pub pass_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionUpdate {
    pub position: Position,
    /// The status just changed to `applied`: the caller freezes the position's documents as sent
    /// (`docs::Documents::snapshot_sent`), like `PositionViewSet.perform_update`.
    pub became_applied: bool,
}

/// Partial update. When the status changes to applied, interviewed or rejected, the matching `*_at` date is set
/// to today (local date) unless the patch gives one or the position already has one.
pub fn update(db: &Db, id: Id, patch: &PositionPatch) -> Result<PositionUpdate> {
    update_on(db, id, patch, Local::now().date_naive())
}

/// `update` with an explicit "today" (tests).
pub fn update_on(db: &Db, id: Id, patch: &PositionPatch, today: NaiveDate) -> Result<PositionUpdate> {
    update_c(&db.conn(), id, patch, today)
}

fn update_c(c: &Connection, id: Id, patch: &PositionPatch, today: NaiveDate) -> Result<PositionUpdate> {
    let current = get_c(c, id)?;
    let mut applied_at = patch.applied_at;
    let mut interviewed_at = patch.interviewed_at;
    let mut rejected_at = patch.rejected_at;
    let changed_status = patch.status.filter(|s| *s != current.status);
    if let Some(status) = changed_status {
        let slot = match status {
            PositionStatus::Applied => Some((&mut applied_at, current.applied_at)),
            PositionStatus::Interviewed => Some((&mut interviewed_at, current.interviewed_at)),
            PositionStatus::Rejected => Some((&mut rejected_at, current.rejected_at)),
            _ => None,
        };
        if let Some((given, existing)) = slot {
            if given.flatten().is_none() && existing.is_none() {
                *given = Some(Some(today));
            }
        }
    }

    let mut sets: Vec<(&str, Value)> = Vec::new();
    if let Some(company_id) = patch.company_id {
        sets.push(("company_id", Value::Integer(company_id)));
    }
    if let Some(title) = &patch.title {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Invalid("position title is required".into()));
        }
        sets.push(("title", text(title)));
    }
    let strings = [
        ("url", &patch.url),
        ("location", &patch.location),
        ("description", &patch.description),
        ("salary", &patch.salary),
        ("external_id", &patch.external_id),
        ("next_action", &patch.next_action),
        ("contact", &patch.contact),
        ("notes", &patch.notes),
        ("prep_note", &patch.prep_note),
    ];
    for (col, v) in strings {
        if let Some(v) = v {
            sets.push((col, text(v.as_str())));
        }
    }
    if let Some(s) = patch.source {
        sets.push(("source", text(s.as_str())));
    }
    if let Some(s) = patch.status {
        sets.push(("status", text(s.as_str())));
    }
    for (col, v) in [
        ("applied_at", applied_at),
        ("interviewed_at", interviewed_at),
        ("rejected_at", rejected_at),
    ] {
        if let Some(d) = v {
            sets.push((col, date_value(d)));
        }
    }
    if let Some(open) = patch.is_open {
        sets.push(("is_open", Value::Integer(open.into())));
        if open != current.is_open {
            sets.push(("closed_at", if open { Value::Null } else { text(fmt_dt(now())) }));
        }
    }
    if let Some(answers) = &patch.prep_answers {
        sets.push(("prep_answers", text(sql::to_json(answers)?)));
    }
    if let Some(reason) = &patch.pass_reason {
        sets.push(("pass_reason", text(reason.trim())));
    }
    if !sets.is_empty() {
        sets.push(("updated_at", text(fmt_dt(now()))));
    }
    sql::update_row(c, "position", id, sets)?;
    Ok(PositionUpdate {
        position: get_c(c, id)?,
        became_applied: changed_status == Some(PositionStatus::Applied),
    })
}

/// Hide a position. The row, its comments and its documents stay, so scans know not to add the posting again and
/// adding it by hand brings it back.
pub fn delete(db: &Db, id: Id) -> Result<()> {
    let n = db
        .conn()
        .execute(
            "UPDATE position SET deleted_at = ?1 WHERE id = (SELECT id FROM live_position WHERE id = ?2)",
            params![fmt_dt(now()), id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("position", id));
    }
    Ok(())
}

/// `apply_matches`: store scores with the current profile version. Returns (rows processed, profile version);
/// like the Python command every row counts, even an unknown id.
pub fn apply_matches(db: &Db, matches: &[MatchScore]) -> Result<(usize, i32)> {
    let c = db.conn();
    let version = crate::profile::get_c(&c)?.version;
    let now_s = fmt_dt(now());
    let tx = c.unchecked_transaction().db()?;
    for m in matches {
        tx.execute(
            "UPDATE position SET match_score = ?1, match_rationale = ?2, match_profile_version = ?3, matched_at = ?4
             WHERE id = (SELECT id FROM live_position WHERE id = ?5)",
            params![m.score, m.rationale, version, now_s, m.id],
        )
        .db()?;
    }
    tx.commit().db()?;
    Ok((matches.len(), version))
}

/// `apply_prep` for one position: answers (blank ones dropped, trimmed), note (trimmed), `prepared_at` now and
/// status new -> looking. Returns the number of answers stored when `answers` was given.
pub fn mark_prepared(
    db: &Db,
    id: Id,
    answers: Option<&[QuestionAnswer]>,
    note: Option<&str>,
) -> Result<(Position, Option<usize>)> {
    let c = db.conn();
    let current = get_c(&c, id)?;
    let now_s = fmt_dt(now());
    let mut sets = vec![("prepared_at", text(now_s.clone())), ("updated_at", text(now_s))];
    let mut n_answers = None;
    if let Some(answers) = answers {
        let kept: Vec<QuestionAnswer> = answers
            .iter()
            .filter(|a| !a.question.is_empty() && !a.answer.is_empty())
            .map(|a| QuestionAnswer {
                question: a.question.trim().to_string(),
                answer: a.answer.trim().to_string(),
            })
            .collect();
        n_answers = Some(kept.len());
        sets.push(("prep_answers", text(sql::to_json(&kept)?)));
    }
    if let Some(note) = note {
        sets.push(("prep_note", text(note.trim())));
    }
    if current.status == PositionStatus::New {
        sets.push(("status", text(PositionStatus::Looking.as_str())));
    }
    sql::update_row(&c, "position", id, sets)?;
    Ok((get_c(&c, id)?, n_answers))
}

/// `fetch_details` candidates: open positions with a URL, optionally restricted to ids and companies, oldest
/// rows first. The caller decides which descriptions are too thin (`refetch_thin` needs `scrape`).
pub fn detail_candidates(db: &Db, position_ids: &[Id], company_ids: &[Id], empty_only: bool) -> Result<Vec<Position>> {
    let mut w = Where::default();
    w.raw("p.is_open = 1 AND p.url != ''");
    if !position_ids.is_empty() {
        w.ids("p.id", position_ids);
    }
    if !company_ids.is_empty() {
        w.ids("p.company_id", company_ids);
    }
    if empty_only {
        w.raw("p.description = ''");
    }
    let (where_sql, params) = w.finish();
    let items = query_items(
        &db.conn(),
        &where_sql,
        params,
        "p.first_seen_at DESC, p.id DESC",
        None,
        None,
    )?;
    Ok(items.into_iter().map(|i| i.position).collect())
}

/// Replace the description (fetched detail page).
pub fn set_description(db: &Db, id: Id, description: &str) -> Result<()> {
    let sets = vec![("description", text(description)), ("updated_at", text(fmt_dt(now())))];
    let c = db.conn();
    get_c(&c, id)?;
    sql::update_row(&c, "position", id, sets)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companies::{self, NewCompany};
    use chrono::Duration;

    fn setup() -> (Db, Id) {
        let db = Db::open_in_memory().unwrap();
        let c = companies::create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                ..Default::default()
            },
        )
        .unwrap();
        (db, c.id)
    }

    fn pos(db: &Db, company_id: Id, title: &str) -> NewPosition {
        let _ = db;
        NewPosition {
            company_id,
            title: title.into(),
            ..Default::default()
        }
    }

    fn titles(items: Vec<PositionItem>) -> Vec<String> {
        items.into_iter().map(|i| i.position.title).collect()
    }

    // PriorityTests.test_fresh_postings_outrank_older_ones_with_the_same_score
    #[test]
    fn fresh_postings_outrank_older_ones_with_the_same_score() {
        let (db, cid) = setup();
        let now = Utc::now();
        create(
            &db,
            &NewPosition {
                match_score: Some(75),
                posted_at: Some(now - Duration::days(40)),
                ..pos(&db, cid, "Old")
            },
        )
        .unwrap();
        create(
            &db,
            &NewPosition {
                match_score: Some(70),
                posted_at: Some(now - Duration::days(1)),
                ..pos(&db, cid, "Fresh")
            },
        )
        .unwrap();
        create(
            &db,
            &NewPosition {
                match_score: Some(70),
                first_seen_at: Some(now - Duration::days(5)),
                ..pos(&db, cid, "Seen")
            },
        )
        .unwrap();
        let rows = list(&db, &PositionFilter::default()).unwrap();
        let got: Vec<(String, i32)> = rows.iter().map(|r| (r.position.title.clone(), r.priority)).collect();
        assert_eq!(got, [("Fresh".into(), 80), ("Seen".into(), 75), ("Old".into(), 65)]);
    }

    #[test]
    fn sql_priority_matches_priority_at() {
        let (db, cid) = setup();
        let now = Utc::now();
        for (i, hours) in [
            0i64,
            71,
            73,
            3 * 24 + 23,
            4 * 24,
            7 * 24 + 1,
            8 * 24,
            21 * 24 + 5,
            22 * 24,
            400 * 24,
            -48,
        ]
        .into_iter()
        .enumerate()
        {
            create(
                &db,
                &NewPosition {
                    match_score: if i % 2 == 0 { Some(50) } else { None },
                    posted_at: Some(now - Duration::hours(hours)),
                    ..pos(&db, cid, &format!("p{i}"))
                },
            )
            .unwrap();
        }
        let check_now = Utc::now();
        for item in list(&db, &PositionFilter::default()).unwrap() {
            assert_eq!(
                item.priority,
                item.position.priority_at(check_now),
                "{}",
                item.position.title
            );
        }
    }

    // ApplicationsTests.test_marking_applied_sets_today / test_interview_and_rejection_dates_are_stamped_once
    #[test]
    fn status_changes_stamp_dates_once() {
        let (db, cid) = setup();
        let p = create(&db, &pos(&db, cid, "Role")).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        let up = update_on(
            &db,
            p.id,
            &PositionPatch {
                status: Some(PositionStatus::Applied),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert!(up.became_applied);
        assert_eq!(up.position.applied_at, Some(today));

        let d = |day| NaiveDate::from_ymd_opt(2026, 10, day).unwrap();
        let p = create(
            &db,
            &NewPosition {
                status: Some(PositionStatus::Applied),
                applied_at: Some(d(1)),
                interviewed_at: Some(d(5)),
                ..pos(&db, cid, "Role 2")
            },
        )
        .unwrap();
        let status = |s| PositionPatch {
            status: Some(s),
            ..Default::default()
        };
        let up = update_on(&db, p.id, &status(PositionStatus::Interviewed), today).unwrap();
        assert!(!up.became_applied);
        assert_eq!(up.position.interviewed_at, Some(d(5)));
        let up = update_on(&db, p.id, &status(PositionStatus::Rejected), today).unwrap();
        assert_eq!(up.position.rejected_at, Some(today));
        assert_eq!(up.position.applied_at, Some(d(1)));
        // Same status again: nothing stamped, not "became applied".
        let up = update_on(&db, p.id, &status(PositionStatus::Rejected), d(20)).unwrap();
        assert_eq!(up.position.rejected_at, Some(today));
        // Back to applied: applied_at already set, kept; becomes applied again.
        let up = update_on(&db, p.id, &status(PositionStatus::Applied), d(20)).unwrap();
        assert!(up.became_applied);
        assert_eq!(up.position.applied_at, Some(d(1)));
    }

    #[test]
    fn explicit_date_in_patch_wins_over_today() {
        let (db, cid) = setup();
        let p = create(&db, &pos(&db, cid, "Role")).unwrap();
        let given = NaiveDate::from_ymd_opt(2026, 9, 9).unwrap();
        let up = update(
            &db,
            p.id,
            &PositionPatch {
                status: Some(PositionStatus::Applied),
                applied_at: Some(Some(given)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(up.position.applied_at, Some(given));
        let up = update(
            &db,
            p.id,
            &PositionPatch {
                applied_at: Some(None),
                notes: Some("prep".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((up.position.applied_at, up.position.notes.as_str()), (None, "prep"));
    }

    // HideAppliedTests
    #[test]
    fn hide_applied_and_not_interested_step_aside_for_explicit_status() {
        let (db, cid) = setup();
        create(&db, &pos(&db, cid, "Open")).unwrap();
        for (title, status) in [
            ("Applied", PositionStatus::Applied),
            ("Rejected", PositionStatus::Rejected),
            ("Nope", PositionStatus::NotInterested),
        ] {
            create(
                &db,
                &NewPosition {
                    status: Some(status),
                    ..pos(&db, cid, title)
                },
            )
            .unwrap();
        }
        create(
            &db,
            &NewPosition {
                status: Some(PositionStatus::New),
                applied_at: NaiveDate::from_ymd_opt(2026, 10, 1),
                ..pos(&db, cid, "Dated")
            },
        )
        .unwrap();
        let hide_applied = PositionFilter {
            hide_applied: true,
            ..Default::default()
        };
        assert_eq!(titles(list(&db, &hide_applied).unwrap()), ["Nope", "Open"]);
        let both = PositionFilter {
            hide_not_interested: true,
            ..hide_applied.clone()
        };
        assert_eq!(titles(list(&db, &both).unwrap()), ["Open"]);
        let explicit = PositionFilter {
            status: Some(PositionStatus::NotInterested),
            ..both
        };
        assert_eq!(titles(list(&db, &explicit).unwrap()), ["Nope"]);
        assert_eq!(count(&db, &PositionFilter::default()).unwrap(), 5);
        assert_eq!(count(&db, &hide_applied).unwrap(), 2);
    }

    #[test]
    fn search_sort_and_paging() {
        let (db, cid) = setup();
        let other = companies::create(
            &db,
            &NewCompany {
                name: "Wayflyer".into(),
                ..Default::default()
            },
        )
        .unwrap();
        create(
            &db,
            &NewPosition {
                match_score: Some(60),
                location: "Dublin".into(),
                ..pos(&db, other.id, "Backend Engineer")
            },
        )
        .unwrap();
        create(
            &db,
            &NewPosition {
                match_score: Some(90),
                ..pos(&db, cid, "Backend Lead")
            },
        )
        .unwrap();
        create(&db, &pos(&db, cid, "Designer")).unwrap();
        let f = |search: &str| PositionFilter {
            search: Some(search.into()),
            sort: PositionSort::Title,
            ..Default::default()
        };
        assert_eq!(
            titles(list(&db, &f("backend")).unwrap()),
            ["Backend Engineer", "Backend Lead"]
        );
        assert_eq!(titles(list(&db, &f("wayflyer backend")).unwrap()), ["Backend Engineer"]);
        assert_eq!(titles(list(&db, &f("dublin")).unwrap()), ["Backend Engineer"]);
        assert_eq!(titles(list(&db, &f("100%")).unwrap()), Vec::<String>::new());
        let by_score = PositionFilter {
            sort: PositionSort::Score,
            ..Default::default()
        };
        assert_eq!(
            titles(list(&db, &by_score).unwrap()),
            ["Backend Lead", "Backend Engineer", "Designer"]
        );
        let page = PositionFilter {
            limit: Some(1),
            offset: Some(1),
            ..by_score
        };
        assert_eq!(titles(list(&db, &page).unwrap()), ["Backend Engineer"]);
        let by_company = PositionFilter {
            sort: PositionSort::Company,
            ..Default::default()
        };
        assert_eq!(
            titles(list(&db, &by_company).unwrap()),
            ["Backend Lead", "Designer", "Backend Engineer"]
        );
        assert_eq!(
            titles(search(&db, "backend", 15).unwrap()),
            ["Backend Lead", "Backend Engineer"]
        );
        let company_only = PositionFilter {
            company_id: Some(other.id),
            ..Default::default()
        };
        assert_eq!(count(&db, &company_only).unwrap(), 1);
    }

    #[test]
    fn stale_scores_and_prepare_into_the_ready_queue() {
        let (db, cid) = setup();
        let p = create(&db, &pos(&db, cid, "Backend")).unwrap();
        let (n, version) = apply_matches(
            &db,
            &[MatchScore {
                id: p.id,
                score: 80,
                rationale: "good".into(),
            }],
        )
        .unwrap();
        assert_eq!((n, version), (1, 0));
        assert!(!get_item(&db, p.id).unwrap().score_stale);
        crate::profile::apply_extracted(&db, serde_json::json!({"name": "Ada"})).unwrap();
        assert!(get_item(&db, p.id).unwrap().score_stale);

        let answers = [
            QuestionAnswer {
                question: " Why Acme? ".into(),
                answer: "Because.".into(),
            },
            QuestionAnswer {
                question: String::new(),
                answer: "x".into(),
            },
        ];
        let (after, n) = mark_prepared(&db, p.id, Some(&answers), Some("Check the Go gap.\n")).unwrap();
        assert_eq!(n, Some(1));
        assert_eq!(after.prep_answers[0].question, "Why Acme?");
        assert_eq!(
            (after.prep_note.as_str(), after.status),
            ("Check the Go gap.", PositionStatus::Looking)
        );
        assert_eq!(titles(ready_queue(&db).unwrap()), ["Backend"]);
        update(
            &db,
            p.id,
            &PositionPatch {
                status: Some(PositionStatus::Applied),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(ready_queue(&db).unwrap().is_empty());
    }

    #[test]
    fn closing_by_patch_sets_closed_at_and_delete_removes() {
        let (db, cid) = setup();
        let p = create(&db, &pos(&db, cid, "Role")).unwrap();
        let closed = update(
            &db,
            p.id,
            &PositionPatch {
                is_open: Some(false),
                ..Default::default()
            },
        )
        .unwrap()
        .position;
        assert!(!closed.is_open && closed.closed_at.is_some());
        delete(&db, p.id).unwrap();
        assert!(matches!(get(&db, p.id), Err(Error::NotFound(_))));
        assert!(matches!(delete(&db, p.id), Err(Error::NotFound(_))));
    }
}
