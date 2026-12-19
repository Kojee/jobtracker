//! Integration tests for the match / skills / profile tools, called through the generic `call_tool` path so
//! input parsing and output JSON keys are exercised as the MCP server sees them.

use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{Duration, Utc};
use mcp::{call_tool, Core, NoHttp};
use model::companies::{self, NewCompany};
use model::positions::{self, NewPosition};
use model::profile::{self, ProfilePatch};
use model::Db;
use serde_json::{json, Value};
use types::domain::{Id, PositionStatus, SkillLevel};

struct Env {
    core: Core,
    _dir: tempfile::TempDir,
    company: Id,
}

fn env() -> Env {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = Db::open_in_memory().expect("db");
    let company = companies::create(
        &db,
        &NewCompany {
            name: "Acme".into(),
            ..Default::default()
        },
    )
    .expect("company")
    .id;
    let core = Core::with_http(db, dir.path().to_path_buf(), Arc::new(NoHttp));
    Env {
        core,
        _dir: dir,
        company,
    }
}

impl Env {
    /// A position first seen `age_h` hours ago (higher = older).
    fn pos(&self, title: &str, description: &str, age_h: i64, f: impl FnOnce(&mut NewPosition)) -> Id {
        let mut n = NewPosition {
            company_id: self.company,
            title: title.into(),
            url: format!("https://acme.example/{}", title.replace(' ', "-")),
            description: description.into(),
            first_seen_at: Some(Utc::now() - Duration::hours(age_h)),
            ..Default::default()
        };
        f(&mut n);
        positions::create(&self.core.db, &n).expect("position").id
    }

    fn call(&self, name: &str, input: Value) -> Value {
        call_tool(&self.core, name, input).unwrap_or_else(|e| panic!("{name}: {e}"))
    }
}

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn ids(out: &Value) -> Vec<i64> {
    out["positions"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["id"].as_i64()).collect())
        .unwrap_or_default()
}

#[test]
fn registers_exactly_the_seven_tools() {
    let names: Vec<&str> = mcp::match_tools::tools().iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        [
            "export_matches",
            "apply_matches",
            "export_skills",
            "apply_skills",
            "list_skills",
            "export_profile",
            "apply_profile"
        ]
    );
    for t in mcp::match_tools::tools() {
        assert_eq!(t.input_schema["type"], "object", "{}", t.name);
    }
}

#[test]
fn export_matches_selects_unscored_and_stale_newest_first() {
    let e = env();
    let old = e.pos("Old", "d", 48, |_| {});
    let new = e.pos("New", "d", 1, |_| {});
    let rejected = e.pos("Rejected", "d", 2, |n| n.status = Some(PositionStatus::Rejected));
    let closed = e.pos("Closed", "d", 3, |n| n.is_open = Some(false));
    let _ = (rejected, closed);

    let out = e.call("export_matches", json!({}));
    assert_eq!(ids(&out), vec![new, old]);
    assert_eq!(out["count"], 2);
    assert_eq!(out["remaining_after_this_batch"], 0);
    assert_eq!(out["profile_version"], 0);
    assert_eq!(out["profile_empty"], true);

    // Score both, then nothing is left to export.
    let applied = e.call(
        "apply_matches",
        json!({"matches": [{"id": new, "score": 80, "rationale": "good"}, {"id": old, "score": 40}]}),
    );
    assert_eq!(applied, json!({"updated": 2, "profile_version": 0}));
    let p = positions::get(&e.core.db, new).expect("get");
    assert_eq!(p.match_score, Some(80));
    assert_eq!(p.match_rationale, "good");
    assert_eq!(p.match_profile_version, Some(0));
    assert!(p.matched_at.is_some());
    assert_eq!(e.call("export_matches", json!({}))["count"], 0);

    // A profile change makes the scores stale.
    e.call("apply_profile", json!({"profile": {"skills": ["Rust"]}}));
    let out = e.call("export_matches", json!({}));
    assert_eq!(ids(&out), vec![new, old]);
    assert_eq!(out["profile_version"], 1);
    assert_eq!(out["profile_empty"], false);
}

#[test]
fn export_matches_all_ids_limit_and_remaining() {
    let e = env();
    let a = e.pos("A", "d", 30, |_| {});
    let b = e.pos("B", "d", 20, |_| {});
    let c = e.pos("C", "d", 10, |n| n.status = Some(PositionStatus::NotInterested));
    let closed = e.pos("D", "d", 5, |n| n.is_open = Some(false));
    e.call("apply_matches", json!({"matches": [{"id": a, "score": 50}]}));

    // `all`: every open position, scored and excluded statuses included.
    let out = e.call("export_matches", json!({"all": true}));
    assert_eq!(ids(&out), vec![c, b, a]);

    // limit + remaining.
    let out = e.call("export_matches", json!({"all": true, "limit": 2}));
    assert_eq!(ids(&out), vec![c, b]);
    assert_eq!(out["count"], 2);
    assert_eq!(out["remaining_after_this_batch"], 1);

    // Explicit ids: scored and excluded ones too, but still only open ones.
    let out = e.call("export_matches", json!({"position_ids": [a, c, closed]}));
    assert_eq!(ids(&out), vec![c, a]);
}

#[test]
fn export_matches_truncates_descriptions_on_char_boundaries() {
    let e = env();
    let long = "é".repeat(7000);
    e.pos("Long", &long, 1, |_| {});
    let out = e.call("export_matches", json!({}));
    let d = out["positions"][0]["description"].as_str().unwrap_or_default();
    assert_eq!(d.chars().count(), 6000);
    let out = e.call("export_matches", json!({"max_desc": 3}));
    assert_eq!(out["positions"][0]["description"], "ééé");
}

#[test]
fn export_matches_sends_cv_text_only_without_structured_profile() {
    let e = env();
    profile::set_cv(&e.core.db, "cv.tex", "My CV").expect("cv");
    profile::update(
        &e.core.db,
        &ProfilePatch {
            preferences: Some("Remote".into()),
            projects: Some("- jobtracker".into()),
            ..Default::default()
        },
    )
    .expect("prefs");
    let out = e.call("export_matches", json!({}));
    assert_eq!(out["cv_text"], "My CV");
    assert_eq!(out["preferences"], "Remote");
    assert_eq!(out["projects"], "- jobtracker");
    e.call("apply_profile", json!({"profile": {"name": "Marco"}}));
    let out = e.call("export_matches", json!({}));
    assert_eq!(out["cv_text"], "");
    assert_eq!(out["profile"], json!({"name": "Marco"}));
}

#[test]
fn skills_round_trip_keeps_user_level() {
    let e = env();
    let p1 = e.pos("Backend", "Rust and Postgres", 10, |n| n.match_score = Some(80));
    let p2 = e.pos("Frontend", "Vue", 5, |_| {});
    let _no_desc = e.pos("Empty", "", 1, |_| {});
    let _closed = e.pos("Closed", "Go", 2, |n| n.is_open = Some(false));

    let out = e.call("export_skills", json!({}));
    assert_eq!(ids(&out), vec![p2, p1]);
    assert_eq!(out["vocabulary_size"], 0);
    assert_eq!(out["remaining_after_this_batch"], 0);
    assert_eq!(out["profile_empty"], true);
    assert_eq!(e.call("export_skills", json!({"include_closed": true}))["count"], 3);
    assert_eq!(ids(&e.call("export_skills", json!({"min_score": 70}))), vec![p1]);
    let limited = e.call("export_skills", json!({"limit": 1, "max_desc": 4}));
    assert_eq!(limited["positions"][0]["description"], "Vue");
    assert_eq!(limited["remaining_after_this_batch"], 1);

    let applied = e.call(
        "apply_skills",
        json!({
            "skills": [{"name": "Rust", "category": "language", "aliases": ["rust-lang"], "level": "known"}],
            "positions": [
                {"id": p1, "skills": ["Rust", {"name": "PostgreSQL", "required": false}]},
                {"id": p2, "skills": ["rust-lang", "Vue"]}
            ]
        }),
    );
    assert_eq!(applied["positions"], 2);
    assert_eq!(applied["links"], 4);
    assert_eq!(applied["skills_created"], json!(["Rust", "PostgreSQL", "Vue"]));
    assert_eq!(applied["skills_updated"], 0);
    assert_eq!(e.call("export_skills", json!({}))["count"], 0);
    assert_eq!(e.call("export_skills", json!({"all": true}))["count"], 2);

    // The user sets a level; a later extraction must not overwrite it.
    let rust = model::skills::list(&e.core.db)
        .expect("list")
        .into_iter()
        .find(|s| s.name == "Rust")
        .expect("rust");
    model::skills::set_level(&e.core.db, rust.id, SkillLevel::Learning).expect("level");
    let again = e.call("apply_skills", json!({"skills": [{"name": "Rust", "level": "known"}]}));
    assert_eq!(again["skills_updated"], 1);
    let vocab = e.call("export_skills", json!({"all": true}))["vocabulary"].clone();
    let rust = vocab
        .as_array()
        .and_then(|a| a.iter().find(|s| s["name"] == "Rust"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(rust["level"], "learning");
    assert_eq!(rust["level_set_by_user"], true);
    assert_eq!(rust["category"], "language");
    let pg = vocab
        .as_array()
        .and_then(|a| a.iter().find(|s| s["name"] == "PostgreSQL"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(pg["category"], "");
    assert_eq!(pg["level"], "unknown");

    // list_skills counts.
    let list = e.call("list_skills", json!({}));
    assert_eq!(list["positions_analysed"], 2);
    assert_eq!(list["good_fit_positions"], 1);
    let by_name = |n: &str| {
        list["skills"]
            .as_array()
            .and_then(|a| a.iter().find(|s| s["name"] == n))
            .cloned()
            .unwrap_or_default()
    };
    let r = by_name("Rust");
    assert_eq!(
        (r["positions"].clone(), r["required"].clone(), r["good_fit"].clone()),
        (json!(2), json!(2), json!(1))
    );
    assert_eq!(r["level"], "learning");
    let pg = by_name("PostgreSQL");
    assert_eq!((pg["positions"].clone(), pg["required"].clone()), (json!(1), json!(0)));
    assert_eq!(
        keys(&r),
        set(&[
            "id",
            "name",
            "category",
            "aliases",
            "level",
            "level_set_by_user",
            "positions",
            "required",
            "good_fit"
        ])
    );

    // Closing a position drops it from the default counts but not with include_closed.
    positions::update(
        &e.core.db,
        p2,
        &positions::PositionPatch {
            is_open: Some(false),
            ..Default::default()
        },
    )
    .expect("close");
    assert_eq!(e.call("list_skills", json!({}))["positions_analysed"], 1);
    assert_eq!(
        e.call("list_skills", json!({"include_closed": true}))["positions_analysed"],
        2
    );
}

#[test]
fn profile_export_and_apply_bump_version() {
    let e = env();
    let out = e.call("export_profile", json!({}));
    assert_eq!(out["has_cv"], false);
    assert_eq!(out["cv_chars"], 0);
    // Null input is accepted too (the wrapper maps it to {}).
    e.call("export_profile", Value::Null);

    profile::set_cv(&e.core.db, "cv.tex", "Ünïcode CV").expect("cv");
    let out = e.call("export_profile", json!({}));
    assert_eq!(out["has_cv"], true);
    assert_eq!(out["cv_chars"], 10);
    assert_eq!(out["cv_file"], "cv.tex");
    assert!(out["cv_uploaded_at"].is_string());

    let applied = e.call(
        "apply_profile",
        json!({"profile": {"skills": [], "seniority": "senior"}}),
    );
    assert_eq!(applied["profile_version"], 1);
    let mut k: Vec<String> = applied["keys"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    k.sort();
    assert_eq!(k, ["seniority", "skills"]);
    assert_eq!(profile::get(&e.core.db).expect("profile").version, 1);
    assert_eq!(
        e.call("apply_profile", json!({"profile": {"a": 1}}))["profile_version"],
        2
    );
    let out = e.call("export_profile", json!({}));
    assert_eq!(out["current_profile"], json!({"a": 1}));

    assert!(call_tool(&e.core, "apply_profile", json!({"profile": [1, 2]})).is_err());
}

/// The outputs carry exactly the keys the Python commands wrote (exchange file + stdout summary, minus `out`), plus
/// `decisions` in `export_matches`.
#[test]
fn outputs_have_the_python_keys() {
    let e = env();
    let p = e.pos("Dev", "Rust", 1, |_| {});

    let m = e.call("export_matches", json!({}));
    assert_eq!(
        keys(&m),
        set(&[
            "profile_version",
            "profile",
            "preferences",
            "projects",
            "cv_text",
            "remaining_after_this_batch",
            "positions",
            "count",
            "profile_empty",
            "decisions"
        ])
    );
    assert_eq!(
        keys(&m["positions"][0]),
        set(&[
            "id",
            "company",
            "title",
            "location",
            "url",
            "salary",
            "status",
            "description"
        ])
    );
    assert_eq!(m["positions"][0]["company"], "Acme");
    assert_eq!(m["positions"][0]["status"], "new");

    let s = e.call("export_skills", json!({}));
    assert_eq!(
        keys(&s),
        set(&[
            "profile",
            "projects",
            "vocabulary",
            "remaining_after_this_batch",
            "positions",
            "count",
            "vocabulary_size",
            "profile_empty"
        ])
    );
    assert_eq!(
        keys(&s["positions"][0]),
        set(&["id", "company", "title", "description"])
    );

    let a = e.call("apply_skills", json!({"positions": [{"id": p, "skills": ["Rust"]}]}));
    assert_eq!(
        keys(&a),
        set(&["positions", "links", "skills_created", "skills_updated"])
    );
    let s = e.call("export_skills", json!({"all": true}));
    assert_eq!(
        keys(&s["vocabulary"][0]),
        set(&["name", "category", "aliases", "level", "level_set_by_user"])
    );
    assert_eq!(
        keys(&e.call("list_skills", json!({}))),
        set(&["positions_analysed", "good_fit_positions", "good_fit_score", "skills"])
    );

    let am = e.call("apply_matches", json!({"matches": [{"id": p, "score": 1}]}));
    assert_eq!(keys(&am), set(&["updated", "profile_version"]));

    let ep = e.call("export_profile", json!({}));
    assert_eq!(
        keys(&ep),
        set(&[
            "cv_file",
            "cv_uploaded_at",
            "cv_text",
            "current_profile",
            "preferences",
            "projects",
            "filter_locations",
            "filter_keywords",
            // Added for agents (docs/mcp-full-control.md).
            "filter_exclude_keywords",
            "filter_exclude_locations",
            "has_cv",
            "cv_chars"
        ])
    );
    let ap = e.call("apply_profile", json!({"profile": {"x": 1}}));
    // Plus `change_id`, added for undo (docs/mcp-full-control.md).
    assert_eq!(keys(&ap), set(&["profile_version", "keys", "change_id"]));
}

#[test]
fn export_matches_returns_the_users_decisions_with_their_reasons() {
    let e = env();
    let passed = e.pos("Passed", "d", 5, |_| {});
    let applied = e.pos("Applied", "d", 4, |_| {});
    let _untouched = e.pos("Untouched", "d", 3, |_| {});
    e.call(
        "update_positions",
        json!({"position_ids": [passed], "fields": {"status": "not_interested", "pass_reason": "  France-only remote  "}}),
    );
    e.call(
        "update_positions",
        json!({"position_ids": [applied], "fields": {"status": "applied"}}),
    );
    assert_eq!(
        positions::get(&e.core.db, passed).expect("get").pass_reason,
        "France-only remote"
    );

    let out = e.call("export_matches", json!({}));
    let decisions = out["decisions"].as_array().expect("decisions");
    let got: Vec<(i64, &str, &str)> = decisions
        .iter()
        .map(|d| {
            (
                d["id"].as_i64().unwrap(),
                d["status"].as_str().unwrap(),
                d["reason"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got.contains(&(passed, "not_interested", "France-only remote")),
        "{got:?}"
    );
    assert!(got.contains(&(applied, "applied", "")), "{got:?}");
    assert!(decisions.iter().all(|d| d["company"] == "Acme"));

    let later = e.call("export_matches", json!({"skip_decisions": true}));
    assert_eq!(later["decisions"], json!([]));
}
