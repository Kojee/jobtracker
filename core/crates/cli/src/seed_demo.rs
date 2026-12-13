//! `jobtracker seed-demo`: fill a fresh data folder with the fictional dataset in `seed_demo/data.rs`, so every
//! screen of the apps has content (CI screenshots, demo mode).
//!
//! The data goes through the product's own code paths: the MCP tools (`apply_profile`, `apply_matches`,
//! `apply_skills`, `apply_capture`) and the `model` / `docs` services the apps call. Documents are saved but never
//! compiled (no Tectonic, no network): their status stays "never". Those services stamp rows with the current
//! time, so a last pass moves every timestamp to its place relative to `--today`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use model::positions::{NewPosition, PositionPatch};
use model::Db;
use rusqlite::types::Value as SqlValue;
use serde_json::{json, Value};
use types::domain::{DocumentKind, DocumentStatus, Id, PositionStatus, ScanSummary, SnapshotStatus, Source};

mod data;

use data::{CaptureSeed, CompanySeed, PositionSeed};

/// Tables reported in the summary, in this order.
pub const TABLES: &[&str] = &[
    "company",
    "position",
    "comment",
    "answer",
    "document",
    "document_revision",
    "skill",
    "position_skill",
    "scan_run",
    "snapshot",
    "capture",
];

/// Every date is "n days (and h hours) before the anchor". The anchor is `--today` at 12:00 UTC, or now.
struct Clock {
    anchor: DateTime<Utc>,
}

impl Clock {
    fn at(&self, days: i64, hours: i64) -> DateTime<Utc> {
        self.anchor - Duration::days(days) - Duration::hours(hours)
    }

    fn date(&self, days: i64) -> NaiveDate {
        self.at(days, 0).date_naive()
    }
}

/// Times of each document's revisions in creation order, applied at the end.
#[derive(Default)]
struct RevisionPlan(HashMap<Id, Vec<DateTime<Utc>>>);

impl RevisionPlan {
    fn push(&mut self, doc: Id, at: DateTime<Utc>) {
        self.0.entry(doc).or_default().push(at);
    }
}

/// Seed the demo dataset. Refuses when the database already has companies or positions, unless `force` (which
/// adds on top and never changes or deletes existing rows, except linking demo skills that already exist).
///
/// With `compile`, every document is compiled at the end (needs Tectonic, and the network unless its cache already
/// has the packages); a document that does not compile keeps its error status and seeding still succeeds.
pub fn run(core: &mcp::Core, today: Option<NaiveDate>, force: bool, compile: bool) -> anyhow::Result<Value> {
    let db = &core.db;
    let (companies, positions) = (count(db, "company")?, count(db, "position")?);
    if (companies > 0 || positions > 0) && !force {
        bail!(
            "the data folder already has {companies} companies and {positions} positions; seed-demo only fills an \
             empty one (pass --force to add the demo data on top)"
        );
    }
    let clock = Clock {
        anchor: match today {
            Some(d) => d.and_hms_opt(12, 0, 0).context("invalid --today")?.and_utc(),
            None => Utc::now(),
        },
    };
    let mut revs = RevisionPlan::default();

    let fresh_profile = seed_profile(core, &clock, &mut revs)?;
    let company_ids = seed_companies(db)?;
    let mut positions = seed_positions(db, &clock, &company_ids)?;
    positions.push(seed_captures(core, &clock)?);
    seed_skills(core, &positions)?;
    seed_matches(core, &clock, &positions, fresh_profile)?;
    seed_preps(core, &clock, &positions, &mut revs)?;
    seed_statuses(core, &clock, &positions, &mut revs)?;
    seed_comments(db, &clock, &positions)?;
    seed_scans(core, &clock, &company_ids)?;
    redate_positions(db, &clock, &positions)?;
    redate_companies(db, &clock, &company_ids)?;
    redate_revisions(db, &revs)?;

    let compiled = if compile { Some(compile_all(core)?) } else { None };

    let mut tables = serde_json::Map::new();
    for t in TABLES {
        tables.insert((*t).to_string(), json!(count(db, t)?));
    }
    let mut out = json!({
        "today": clock.anchor.date_naive().to_string(),
        "tables": tables,
        "applications": model::services::applications(db)?.len(),
        "apply_queue": model::positions::ready_queue(db)?.len(),
    });
    if let Some(compiled) = compiled {
        out["compiled"] = compiled;
    }
    Ok(out)
}

/// Compile every document; returns how many compiled and the first error of those that did not.
fn compile_all(core: &mcp::Core) -> anyhow::Result<Value> {
    let ids: Vec<Id> = core.db.with(|c| {
        let mut statement = c.prepare("SELECT id FROM document ORDER BY id")?;
        let rows = statement.query_map([], |r| r.get(0))?;
        rows.collect::<Result<Vec<Id>, _>>()
    })?;
    let docs = core.documents();
    let (mut ok, mut failed) = (0, Vec::new());
    for id in ids {
        let doc = docs.compile_document(id)?;
        if doc.status == DocumentStatus::Ok {
            ok += 1;
        } else {
            let first = doc.errors.first().map(|e| e.message.clone()).unwrap_or_default();
            failed.push(json!({ "document": id, "error": first }));
        }
    }
    Ok(json!({ "ok": ok, "failed": failed }))
}

fn count(db: &Db, table: &str) -> anyhow::Result<i64> {
    Ok(db.with(|c| c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)))?)
}

/// Overwrite date-time columns of one row (RFC 3339 with microseconds, CONTRACTS rule 7).
fn set_times(db: &Db, table: &str, id: Id, cols: &[(&str, Option<DateTime<Utc>>)]) -> anyhow::Result<()> {
    let sets: Vec<String> = cols
        .iter()
        .enumerate()
        .map(|(i, (col, _))| format!("{col} = ?{}", i + 1))
        .collect();
    let sql = format!("UPDATE {table} SET {} WHERE id = ?{}", sets.join(", "), cols.len() + 1);
    let mut values: Vec<SqlValue> = cols
        .iter()
        .map(|(_, v)| v.map_or(SqlValue::Null, |d| SqlValue::Text(model::fmt_dt(d))))
        .collect();
    values.push(SqlValue::Integer(id));
    db.with(|c| c.execute(&sql, rusqlite::params_from_iter(values)))?;
    Ok(())
}

fn tool(core: &mcp::Core, name: &str, input: Value) -> anyhow::Result<Value> {
    mcp::call_tool(core, name, input).with_context(|| format!("seed-demo: {name}"))
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

// ------------------------------------------------------------------------------------------ profile

/// Base CV (three revisions), profile CV text and structured data, saved answers. Returns whether the profile
/// was empty and got the demo one (an existing profile is left alone).
fn seed_profile(core: &mcp::Core, clock: &Clock, revs: &mut RevisionPlan) -> anyhow::Result<bool> {
    let db = &core.db;
    let docs = core.documents();
    let final_cv = data::base_cv(data::BASE_SUMMARY, true);
    if model::documents::base_cv(db)?.is_none() {
        let base = model::documents::create(
            db,
            &model::documents::NewDocument {
                kind: DocumentKind::Cv,
                position_id: None,
                is_base: true,
                based_on_id: None,
                source: String::new(),
            },
        )?;
        let steps = [
            (
                data::base_cv(data::BASE_SUMMARY_V1, false),
                "imported from uploaded CV",
                80,
            ),
            (
                data::base_cv(data::BASE_SUMMARY_V1, true),
                "added the tidepool project",
                45,
            ),
            (final_cv.clone(), "rewrote the summary", 12),
        ];
        for (source, note, days) in steps {
            docs.save_source(base.id, &source, note, false)?;
            revs.push(base.id, clock.at(days, 2));
        }
    }

    let profile = model::profile::get(db)?;
    let fresh = profile.cv_text.is_empty() && model::profile::data_is_empty(&profile.data);
    if fresh {
        model::profile::set_cv_at(db, "alex-example-cv.tex", &final_cv, clock.at(12, 2))?;
        tool(core, "apply_profile", json!({ "profile": data::profile_data() }))?;
        set_times(db, "profile", 1, &[("profile_extracted_at", Some(clock.at(12, 1)))])?;
    }

    for (i, (question, answer)) in data::SAVED_ANSWERS.iter().enumerate() {
        let a = model::answers::create(db, question, answer)?;
        let at = clock.at(70 - 10 * i as i64, 3);
        set_times(
            db,
            "answer",
            a.id,
            &[("created_at", Some(at)), ("updated_at", Some(at))],
        )?;
    }
    Ok(fresh)
}

/// Preferences, projects, filters and application fields: a second profile edit, which bumps the profile version
/// (scores given before it become stale).
fn finish_profile(db: &Db, clock: &Clock) -> anyhow::Result<()> {
    let fields: serde_json::Map<String, Value> = data::APPLICATION_FIELDS
        .iter()
        .map(|(k, v)| ((*k).to_string(), json!(v)))
        .collect();
    model::profile::update(
        db,
        &model::profile::ProfilePatch {
            data: None,
            preferences: Some(data::PREFERENCES.into()),
            projects: Some(data::PROJECTS.into()),
            filter_locations: Some(strings(data::FILTER_LOCATIONS)),
            filter_keywords: Some(strings(data::FILTER_KEYWORDS)),
            filter_exclude_keywords: Some(strings(data::FILTER_EXCLUDE_KEYWORDS)),
            filter_exclude_locations: Some(strings(data::FILTER_EXCLUDE_LOCATIONS)),
            application_fields: Some(Value::Object(fields)),
        },
    )?;
    set_times(db, "profile", 1, &[("updated_at", Some(clock.at(5, 2)))])?;
    Ok(())
}

// ---------------------------------------------------------------------------------------- companies

fn careers_url(c: &CompanySeed) -> String {
    if c.has_careers_url {
        format!("https://careers.{}/jobs", c.domain)
    } else {
        String::new()
    }
}

/// Company name -> (id, seed, created by this run).
type CompanyIds = HashMap<&'static str, (Id, &'static CompanySeed, bool)>;

fn seed_companies(db: &Db) -> anyhow::Result<CompanyIds> {
    use model::companies::{self, CompanyPatch};
    use types::domain::ScrapeStatus;
    let mut ids = HashMap::new();
    for c in data::COMPANIES {
        let (company, created) = companies::get_or_create_by_name(db, c.name, &careers_url(c))?;
        ids.insert(c.name, (company.id, c, created));
        if !created {
            continue;
        }
        companies::update(
            db,
            company.id,
            &CompanyPatch {
                website: Some(format!("https://www.{}", c.domain)),
                notes: Some(c.notes.into()),
                ..Default::default()
            },
        )?;
        if !c.adapter.is_empty() {
            companies::mark_company_ok(db, company.id, c.adapter)?;
        }
        match c.status {
            ScrapeStatus::Ok => {}
            ScrapeStatus::Untested => {
                companies::reset_scrape(db, company.id)?;
            }
            ScrapeStatus::Unscrapable => {
                companies::mark_company_unscrapable(db, company.id, c.scrape_note)?;
            }
            ScrapeStatus::Paused => {
                companies::update(
                    db,
                    company.id,
                    &CompanyPatch {
                        scrape_status: Some(ScrapeStatus::Paused),
                        scrape_note: Some(c.scrape_note.into()),
                        ..Default::default()
                    },
                )?;
            }
        }
        if c.checked_manually_days_ago.is_some() {
            companies::mark_checked_manually(db, company.id)?;
        }
    }
    Ok(ids)
}

fn redate_companies(db: &Db, clock: &Clock, ids: &CompanyIds) -> anyhow::Result<()> {
    for (id, c, created) in ids.values() {
        if !created {
            continue;
        }
        set_times(
            db,
            "company",
            *id,
            &[
                ("created_at", Some(clock.at(c.created_days_ago, 5))),
                ("last_scanned_at", c.scanned_days_ago.map(|d| clock.at(d, 3))),
                (
                    "last_checked_manually_at",
                    c.checked_manually_days_ago.map(|d| clock.at(d, 5)),
                ),
            ],
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------- positions

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn company_of(name: &str) -> anyhow::Result<&'static CompanySeed> {
    data::COMPANIES
        .iter()
        .find(|c| c.name == name)
        .with_context(|| format!("seed-demo data: unknown company {name}"))
}

/// A few paragraphs: the company, the role, the skills it asks for, the offer.
fn description(p: &PositionSeed) -> anyhow::Result<String> {
    if p.summary.is_empty() {
        return Ok(String::new());
    }
    let company = company_of(p.company)?;
    let mut s = format!("{}\n\nAbout the role\n\n{}\n\n", company.blurb, p.summary);
    s.push_str("What we are looking for\n\n");
    if p.required.is_empty() {
        s.push_str("- Several years of experience building production software\n");
    }
    for skill in p.required {
        s.push_str(&format!("- Solid, hands-on experience with {skill}\n"));
    }
    s.push_str("- Clear written communication and ownership of what you ship\n");
    if !p.optional.is_empty() {
        s.push_str("\nNice to have\n\n");
        for skill in p.optional {
            s.push_str(&format!("- {skill}\n"));
        }
    }
    let salary = if p.salary.is_empty() {
        "A competitive salary and equity".to_string()
    } else {
        format!("Salary {} plus equity", p.salary)
    };
    s.push_str(&format!(
        "\nWhat we offer\n\n- {salary}\n- 30 days of holiday and flexible hours\n- A yearly learning budget\n\nLocation: {}\n",
        p.location
    ));
    Ok(s)
}

fn position_url(p: &PositionSeed, n: usize) -> anyhow::Result<String> {
    let company = company_of(p.company)?;
    Ok(format!(
        "https://careers.{}/jobs/{}-{}",
        company.domain,
        external_id(n),
        slug(p.title)
    ))
}

fn external_id(n: usize) -> String {
    (4_100_000 + 1_337 * n).to_string()
}

type Positions = Vec<(Id, &'static PositionSeed)>;

fn find<'a>(positions: &'a Positions, key: &str) -> anyhow::Result<&'a (Id, &'static PositionSeed)> {
    positions
        .iter()
        .find(|(_, p)| p.key == key)
        .with_context(|| format!("seed-demo data: unknown position {key}"))
}

fn seed_positions(db: &Db, clock: &Clock, companies: &CompanyIds) -> anyhow::Result<Positions> {
    let mut out = Vec::new();
    for (n, p) in data::POSITIONS.iter().enumerate() {
        let (company_id, _, _) = companies
            .get(p.company)
            .with_context(|| format!("seed-demo data: unknown company {}", p.company))?;
        let scanned = p.source == Source::Scan;
        let pos = model::positions::create(
            db,
            &NewPosition {
                company_id: *company_id,
                title: p.title.into(),
                url: position_url(p, n)?,
                location: p.location.into(),
                description: description(p)?,
                salary: p.salary.into(),
                external_id: if scanned { external_id(n) } else { String::new() },
                source: Some(p.source),
                next_action: p.next_action.into(),
                contact: p.contact.into(),
                notes: p.notes.into(),
                posted_at: p.posted_days_ago.map(|d| clock.at(d, 10)),
                first_seen_at: Some(clock.at(p.seen_days_ago, 4)),
                ..Default::default()
            },
        )?;
        out.push((pos.id, p));
    }
    Ok(out)
}

fn redate_positions(db: &Db, clock: &Clock, positions: &Positions) -> anyhow::Result<()> {
    for (id, p) in positions {
        let pos = model::positions::get(db, *id)?;
        let first_seen = clock.at(p.seen_days_ago, 4);
        let closed = p.closed_days_ago.map(|d| clock.at(d, 3));
        let last_seen = match p.closed_days_ago {
            Some(d) => clock.at(d + 1, 3),
            None => clock.at(0, 3),
        }
        .max(first_seen);
        let matched = pos.match_score.map(|_| {
            if p.stale || p.seen_days_ago <= 5 {
                clock.at(p.seen_days_ago, 2)
            } else {
                clock.at(5, 1)
            }
        });
        let skills = pos.skills_extracted_at.map(|_| clock.at(p.seen_days_ago, 1));
        let prepared = data::PREPS
            .iter()
            .find(|prep| prep.key == p.key)
            .filter(|_| pos.prepared_at.is_some())
            .map(|prep| clock.at(prep.days_ago, 5));
        let events = [
            p.applied_days_ago,
            p.interviewed_days_ago,
            p.rejected_days_ago,
            p.closed_days_ago,
        ];
        let updated = events
            .iter()
            .flatten()
            .map(|d| clock.at(*d, 8))
            .chain([first_seen])
            .chain(prepared)
            .chain(matched)
            .max()
            .unwrap_or(first_seen);
        set_times(
            db,
            "position",
            *id,
            &[
                ("first_seen_at", Some(first_seen)),
                ("last_seen_at", Some(last_seen)),
                ("closed_at", closed),
                ("matched_at", matched),
                ("skills_extracted_at", skills),
                ("prepared_at", prepared),
                ("created_at", Some(first_seen)),
                ("updated_at", Some(updated)),
            ],
        )?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------- skills and matches

fn seed_skills(core: &mcp::Core, positions: &Positions) -> anyhow::Result<()> {
    let skills: Vec<Value> = data::SKILLS
        .iter()
        .map(|s| json!({"name": s.name, "category": s.category, "aliases": s.aliases, "level": s.level.as_str()}))
        .collect();
    let links: Vec<Value> = positions
        .iter()
        .filter(|(_, p)| !p.required.is_empty() || !p.optional.is_empty())
        .map(|(id, p)| {
            let refs: Vec<Value> = p
                .required
                .iter()
                .map(|n| json!({"name": n, "required": true}))
                .chain(p.optional.iter().map(|n| json!({"name": n, "required": false})))
                .collect();
            json!({"id": id, "skills": refs})
        })
        .collect();
    let out = tool(core, "apply_skills", json!({"skills": skills, "positions": links}))?;
    let created: Vec<&str> = out["skills_created"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let all = model::skills::list(&core.db)?;
    for s in data::SKILLS {
        let (Some(level), true) = (s.user_level, created.contains(&s.name)) else {
            continue;
        };
        if let Some(skill) = all.iter().find(|k| k.name == s.name) {
            model::skills::set_level(&core.db, skill.id, level)?;
        }
    }
    Ok(())
}

/// Scores. Stale ones are given before the profile's second edit, the others after it.
fn seed_matches(core: &mcp::Core, clock: &Clock, positions: &Positions, fresh_profile: bool) -> anyhow::Result<()> {
    let batch = |stale: bool| -> Vec<Value> {
        positions
            .iter()
            .filter(|(_, p)| p.stale == stale)
            .filter_map(|(id, p)| p.score.map(|s| json!({"id": id, "score": s, "rationale": p.rationale})))
            .collect()
    };
    tool(core, "apply_matches", json!({"matches": batch(true)}))?;
    if fresh_profile {
        finish_profile(&core.db, clock)?;
    }
    tool(core, "apply_matches", json!({"matches": batch(false)}))?;
    Ok(())
}

// ------------------------------------------------------------------------------------------ prep

fn new_doc(db: &Db, kind: DocumentKind, position_id: Id, based_on: Option<Id>) -> anyhow::Result<Id> {
    Ok(model::documents::create(
        db,
        &model::documents::NewDocument {
            kind,
            position_id: Some(position_id),
            is_base: false,
            based_on_id: based_on,
            source: String::new(),
        },
    )?
    .id)
}

/// What `apply_prep` does (tailored CV, cover letter, answers, note, prepared + looking), without compiling.
fn seed_preps(core: &mcp::Core, clock: &Clock, positions: &Positions, revs: &mut RevisionPlan) -> anyhow::Result<()> {
    let db = &core.db;
    let docs = core.documents();
    let base = model::documents::base_cv(db)?;
    let base_source = data::base_cv(data::BASE_SUMMARY, true);
    for prep in data::PREPS {
        let (id, _) = *find(positions, prep.key)?;
        let d = prep.days_ago;

        let cv = new_doc(db, DocumentKind::Cv, id, base.as_ref().map(|b| b.id))?;
        docs.save_source(cv, &base_source, "created from base CV", false)?;
        revs.push(cv, clock.at(d, 7));
        let tailored = base_source.replace(data::BASE_SUMMARY, prep.cv_summary);
        docs.save_source(cv, &tailored, "/prep: tailored CV", false)?;
        revs.push(cv, clock.at(d, 6));
        if let Some((summary, note)) = prep.tailor {
            let again = base_source.replace(data::BASE_SUMMARY, summary);
            docs.save_source(cv, &again, &format!("/tailor: {note}"), false)?;
            revs.push(cv, clock.at(d - 2, 4));
        }

        let letter = new_doc(db, DocumentKind::CoverLetter, id, None)?;
        docs.save_source(letter, "", "created (blank)", false)?;
        revs.push(letter, clock.at(d, 7));
        docs.save_source(
            letter,
            &format!("{}\n", prep.cover_letter.trim()),
            "/prep: cover letter",
            false,
        )?;
        revs.push(letter, clock.at(d, 6));

        let answers: Vec<types::domain::QuestionAnswer> = prep
            .answers
            .iter()
            .map(|(q, a)| types::domain::QuestionAnswer {
                question: (*q).into(),
                answer: (*a).into(),
            })
            .collect();
        model::positions::mark_prepared(db, id, Some(&answers), Some(prep.note))?;
    }
    Ok(())
}

/// Spread each document's revisions (oldest id first) over their planned times; the document is created at the
/// first and updated at the last.
fn redate_revisions(db: &Db, revs: &RevisionPlan) -> anyhow::Result<()> {
    for (doc, times) in &revs.0 {
        let ids: Vec<Id> = db.with(|c| {
            let mut stmt = c.prepare("SELECT id FROM document_revision WHERE document_id = ?1 ORDER BY id")?;
            let rows = stmt.query_map([doc], |r| r.get(0))?;
            rows.collect()
        })?;
        for (rev, at) in ids.iter().zip(times) {
            set_times(db, "document_revision", *rev, &[("created_at", Some(*at))])?;
        }
        set_times(
            db,
            "document",
            *doc,
            &[
                ("created_at", times.first().copied()),
                ("updated_at", times.last().copied()),
            ],
        )?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------- statuses, comments

/// Applications as the apps record them: applied first (freezing the documents as sent), then the later status
/// with its dates; closed postings last.
fn seed_statuses(
    core: &mcp::Core,
    clock: &Clock,
    positions: &Positions,
    revs: &mut RevisionPlan,
) -> anyhow::Result<()> {
    let db = &core.db;
    let docs = core.documents();
    let today = clock.date(0);
    for (id, p) in positions {
        if let Some(applied) = p.applied_days_ago {
            let patch = PositionPatch {
                status: Some(PositionStatus::Applied),
                applied_at: Some(Some(clock.date(applied))),
                ..Default::default()
            };
            let up = model::positions::update_on(db, *id, &patch, today)?;
            if up.became_applied {
                for doc in model::documents::for_position(db, *id)? {
                    docs.snapshot_sent(doc.id, "sent with application")?;
                    revs.push(doc.id, clock.at(applied, 8));
                }
            }
        }
        let current = model::positions::get(db, *id)?.status;
        if p.status != current && p.status != PositionStatus::New {
            let patch = PositionPatch {
                status: Some(p.status),
                interviewed_at: p.interviewed_days_ago.map(|d| Some(clock.date(d))),
                rejected_at: p.rejected_days_ago.map(|d| Some(clock.date(d))),
                ..Default::default()
            };
            model::positions::update_on(db, *id, &patch, today)?;
        }
        if p.closed_days_ago.is_some() {
            let patch = PositionPatch {
                is_open: Some(false),
                ..Default::default()
            };
            model::positions::update_on(db, *id, &patch, today)?;
        }
    }
    Ok(())
}

fn seed_comments(db: &Db, clock: &Clock, positions: &Positions) -> anyhow::Result<()> {
    for (id, p) in positions {
        for (days, text) in p.comments {
            let c = model::comments::create(db, *id, text)?;
            set_times(db, "comment", c.id, &[("created_at", Some(clock.at(*days, 6)))])?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------ scans and captures

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// A saved page, laid out like the scan and the extension save them:
/// `<data_dir>/snapshots/<yyyymmdd>/<slug>-<yyyymmdd-HHMMSS>.{html,txt}`. Returns absolute (html, text) paths.
fn write_page(data_dir: &Path, prefix: &str, at: DateTime<Utc>, text: &str) -> anyhow::Result<(String, String)> {
    let ts = at.format("%Y%m%d-%H%M%S").to_string();
    let dir = absolute(&data_dir.join("snapshots").join(&ts[..8]));
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let name = slug(prefix);
    let hp = dir.join(format!("{name}-{ts}.html"));
    let tp = dir.join(format!("{name}-{ts}.txt"));
    let html = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{}</title></head><body><pre>{}</pre></body></html>\n",
        html_escape(prefix),
        html_escape(text)
    );
    std::fs::write(&hp, html).with_context(|| format!("writing {}", hp.display()))?;
    std::fs::write(&tp, text).with_context(|| format!("writing {}", tp.display()))?;
    Ok((hp.to_string_lossy().into_owned(), tp.to_string_lossy().into_owned()))
}

fn seed_scans(core: &mcp::Core, clock: &Clock, companies: &CompanyIds) -> anyhow::Result<()> {
    use model::scans::{self, NewSnapshot};
    let db = &core.db;
    for (days, snaps) in data::SCANS {
        let started = clock.at(*days, 3);
        let run = scans::create_run(db)?;
        let mut summary = ScanSummary::default();
        for (i, s) in snaps.iter().enumerate() {
            let (company_id, company, _) = companies
                .get(s.company)
                .with_context(|| format!("seed-demo data: unknown company {}", s.company))?;
            let at = started + Duration::seconds(20 + 15 * i as i64);
            let mut new = NewSnapshot::new(run.id, *company_id, s.status);
            new.adapter = company.adapter.into();
            new.error = s.error.into();
            new.jobs_found = s.found;
            new.jobs_kept = s.kept;
            new.jobs_new = s.new;
            summary.companies += 1;
            match s.status {
                SnapshotStatus::Auto => {
                    summary.auto += 1;
                    summary.new_positions_auto += u32::try_from(s.new).unwrap_or(0);
                }
                SnapshotStatus::Error => summary.errors += 1,
                _ => {
                    summary.needs_review += 1;
                    let (html, text) = write_page(&core.data_dir, s.company, at, &data::page_text(s.company))?;
                    new.html_path = html;
                    new.text_path = text;
                }
            }
            let snap = scans::create_snapshot(db, &new)?;
            set_times(db, "snapshot", snap.id, &[("created_at", Some(at))])?;
        }
        scans::finish_run(db, run.id, &summary)?;
        let finished = started + Duration::seconds(30 + 15 * snaps.len() as i64);
        set_times(
            db,
            "scan_run",
            run.id,
            &[("started_at", Some(started)), ("finished_at", Some(finished))],
        )?;
    }
    Ok(())
}

fn new_capture(core: &mcp::Core, clock: &Clock, c: &CaptureSeed) -> anyhow::Result<Id> {
    let at = clock.at(c.days_ago, 9);
    let (html_path, text_path) = write_page(&core.data_dir, c.title, at, c.text)?;
    let cap = model::captures::create(
        &core.db,
        &model::captures::NewCapture {
            url: c.url.into(),
            title: c.title.into(),
            html_path,
            text_path,
        },
    )?;
    set_times(&core.db, "capture", cap.id, &[("created_at", Some(at))])?;
    Ok(cap.id)
}

/// Two pending captures, and one `/scan` already turned into a position (returned).
fn seed_captures(core: &mcp::Core, clock: &Clock) -> anyhow::Result<(Id, &'static PositionSeed)> {
    for c in data::PENDING_CAPTURES {
        new_capture(core, clock, c)?;
    }
    let cap = &data::PROCESSED_CAPTURE;
    let id = new_capture(core, clock, cap)?;
    let p = &data::CAPTURED_POSITION;
    let job = json!({
        "title": p.title,
        "url": cap.url,
        "location": p.location,
        "description": description(p)?,
    });
    tool(
        core,
        "apply_capture",
        json!({"capture_id": id, "company": p.company, "careers_url": "", "jobs": [job], "note": "1 position"}),
    )?;
    let pos = model::services::find_position_by_url(&core.db, cap.url)?
        .context("seed-demo: apply_capture did not create the captured position")?;
    Ok((pos.position.id, p))
}
