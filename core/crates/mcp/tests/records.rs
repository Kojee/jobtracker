//! The tools that read and edit what the app shows, called as an agent would (JSON in, JSON out).

use std::sync::Arc;

use mcp::{call_tool, tools, Core, NoHttp, TOOL_NAMES};
use serde_json::{json, Value};

struct Fixture {
    core: Core,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Core::with_http(
            model::Db::open_in_memory().expect("db"),
            dir.path().to_path_buf(),
            Arc::new(NoHttp),
        );
        Fixture { core, _dir: dir }
    }

    fn call(&self, name: &str, input: Value) -> Value {
        call_tool(&self.core, name, input).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn fails(&self, name: &str, input: Value) -> String {
        match call_tool(&self.core, name, input) {
            Ok(v) => panic!("{name} succeeded: {v}"),
            Err(e) => e.to_string(),
        }
    }

    fn position(&self, company: &str, title: &str, url: &str) -> i64 {
        let out = self.call(
            "create_position",
            json!({"company": company, "title": title, "url": url}),
        );
        out["position"]["id"].as_i64().unwrap()
    }
}

fn ids(list: &Value) -> Vec<i64> {
    list["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_i64().unwrap())
        .collect()
}

#[test]
fn every_tool_is_registered_once_with_a_hint_where_it_matters() {
    let all = tools();
    let names: Vec<&str> = all.iter().map(|t| t.name).collect();
    assert_eq!(names, TOOL_NAMES);
    for t in &all {
        if t.name.starts_with("list_") || t.name.starts_with("get_") || t.name.starts_with("export_") {
            assert!(t.hints.read_only, "{} should be read-only", t.name);
        }
    }
    let destructive: Vec<&str> = all
        .iter()
        .filter(|t| t.hints.destructive == Some(true))
        .map(|t| t.name)
        .collect();
    assert_eq!(destructive, ["delete_item", "undo_change"]);
}

#[test]
fn create_list_get_update_a_position() {
    let f = Fixture::new();
    let id = f.position("Acme", "Backend", "https://acme.test/jobs/1");
    // Same URL: the same position, nothing logged.
    let again = f.call(
        "create_position",
        json!({"company": "ACME", "title": "x", "url": "https://acme.test/jobs/1/"}),
    );
    assert_eq!(
        (again["created"].clone(), again["position"]["id"].as_i64()),
        (json!(false), Some(id))
    );
    assert!(again.get("change_id").is_none());
    let other = f.position("Globex", "Data", "");

    let list = f.call("list_positions", json!({"sort": "company"}));
    assert_eq!((list["total"].as_u64(), ids(&list)), (Some(2), vec![id, other]));
    let page = f.call("list_positions", json!({"sort": "company", "limit": 1, "offset": 1}));
    assert_eq!((page["total"].as_u64(), ids(&page)), (Some(2), vec![other]));
    assert!(list["positions"][0].get("description").is_none());

    let out = f.call(
        "update_positions",
        json!({"position_ids": [id, other], "fields": {"status": "applied", "notes": "via referral"}}),
    );
    assert_eq!(out["updated"], 2);
    let today = chrono::Local::now().date_naive().to_string();
    assert_eq!(out["positions"][0]["applied_at"], today.as_str());
    let applied = f.call("list_positions", json!({"status": "applied"}));
    assert_eq!(applied["total"], 2);

    f.call("add_comment", json!({"position_id": id, "text": "recruiter: Ada"}));
    let d = f.call("get_position", json!({"position_id": id}));
    assert_eq!(
        (d["company"].as_str(), d["notes"].as_str()),
        (Some("Acme"), Some("via referral"))
    );
    assert_eq!(d["comments"][0]["text"], "recruiter: Ada");
    assert_eq!(d["documents"], json!([]));

    // Clearing a date with "".
    f.call(
        "update_positions",
        json!({"position_ids": [id], "fields": {"applied_at": ""}}),
    );
    assert_eq!(
        f.call("get_position", json!({"position_id": id}))["applied_at"],
        Value::Null
    );
}

#[test]
fn invalid_input_is_explained() {
    let f = Fixture::new();
    let id = f.position("Acme", "Backend", "");
    let other = f.position("Acme", "Data", "");
    let e = f.fails(
        "update_positions",
        json!({"position_ids": [id], "fields": {"status": "hired"}}),
    );
    assert!(e.contains("not_interested"), "{e}");
    let e = f.fails(
        "update_positions",
        json!({"position_ids": [id, other], "fields": {"title": "x"}}),
    );
    assert!(e.contains("one position at a time"), "{e}");
    let e = f.fails(
        "update_positions",
        json!({"position_ids": [id], "fields": {"applied_at": "June"}}),
    );
    assert!(e.contains("YYYY-MM-DD"), "{e}");
    let e = f.fails("create_position", json!({"title": "x"}));
    assert!(e.contains("company_id or company"), "{e}");
    let e = f.fails("delete_item", json!({"kind": "skill", "id": 1}));
    assert!(e.contains("company, position, comment or answer"), "{e}");
    let e = f.fails("list_positions", json!({"sort": "salary"}));
    assert!(e.contains("first_seen"), "{e}");
}

#[test]
fn a_batch_update_is_all_or_nothing_and_undone_in_one_step() {
    let f = Fixture::new();
    let a = f.position("Acme", "Backend", "");
    let b = f.position("Acme", "Data", "");
    let e = f.fails(
        "update_positions",
        json!({"position_ids": [a, 999], "fields": {"status": "not_interested"}}),
    );
    assert!(e.contains("999"), "{e}");
    assert_eq!(
        f.call("list_positions", json!({"status": "not_interested"}))["total"],
        0
    );

    let out = f.call(
        "update_positions",
        json!({"position_ids": [a, b], "fields": {"status": "not_interested"}}),
    );
    let changes = f.call("list_changes", json!({"limit": 1}));
    assert_eq!(
        changes[0]["summary"],
        "Edited 2 positions: status (status not_interested)"
    );
    f.call("undo_change", json!({"change_id": out["change_id"]}));
    assert_eq!(f.call("list_positions", json!({"status": "new"}))["total"], 2);
}

#[test]
fn deleting_a_company_reports_what_went_with_it_and_undo_brings_it_back() {
    let f = Fixture::new();
    let a = f.position("Acme", "Backend", "https://acme.test/1");
    f.position("Acme", "Data", "https://acme.test/2");
    f.call(
        "update_positions",
        json!({"position_ids": [a], "fields": {"status": "applied"}}),
    );
    let company = f.call("list_companies", json!({"search": "acm"}))[0]["id"].clone();

    let out = f.call("delete_item", json!({"kind": "company", "id": company}));
    assert_eq!(
        (out["positions_hidden"].as_u64(), out["applications_hidden"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(out["deleted"], "Deleted company Acme and its 2 positions");
    assert_eq!(f.call("list_positions", json!({}))["total"], 0);
    assert_eq!(f.call("list_companies", json!({})), json!([]));

    let undo = f.call("undo_change", json!({"change_id": out["change_id"]}));
    assert!(undo["undone"]["undone_at"].is_string());
    assert_eq!(f.call("list_positions", json!({}))["total"], 2);
    let e = f.fails("undo_change", json!({"change_id": out["change_id"]}));
    assert!(e.contains("already undone"), "{e}");
    // The undo is undone: deleted again.
    f.call("undo_change", json!({"change_id": undo["change_id"]}));
    assert_eq!(f.call("list_positions", json!({}))["total"], 0);
}

#[test]
fn comments_answers_and_profile_settings() {
    let f = Fixture::new();
    let p = f.position("Acme", "Backend", "");
    let c = f.call("add_comment", json!({"position_id": p, "text": "first"}));
    let edited = f.call("update_comment", json!({"comment_id": c["id"], "text": "second"}));
    assert_eq!(edited["text"], "second");
    f.call("delete_item", json!({"kind": "comment", "id": c["id"]}));
    assert_eq!(f.call("get_position", json!({"position_id": p}))["comments"], json!([]));

    let a = f.call(
        "save_answer",
        json!({"question": "Notice period?", "answer": "One month"}),
    );
    f.call(
        "save_answer",
        json!({"answer_id": a["id"], "question": "Notice period?", "answer": "Two months"}),
    );
    assert_eq!(f.call("list_answers", json!({}))[0]["answer"], "Two months");

    f.call(
        "update_profile",
        json!({"application_fields": {"email": "a@b.c", "phone": "123"}}),
    );
    let out = f.call(
        "update_profile",
        json!({"preferences": "Remote", "filter_exclude_keywords": ["intern"], "application_fields": {"phone": ""}}),
    );
    assert_eq!(out["application_fields"], json!({"email": "a@b.c"}));
    assert_eq!(
        (out["version"].as_i64(), out["filter_exclude_keywords"].clone()),
        (Some(1), json!(["intern"]))
    );
    let e = f.fails("update_profile", json!({"application_fields": {"age": 30}}));
    assert!(e.contains("must be a string"), "{e}");

    let profile = f.call("export_profile", json!({}));
    assert_eq!(profile["filter_exclude_keywords"], json!(["intern"]));
    assert!(profile.get("application_fields").is_none());
    let profile = f.call("export_profile", json!({"include_application_fields": true}));
    assert_eq!(profile["application_fields"], json!({"email": "a@b.c"}));

    f.call("undo_change", json!({"change_id": out["change_id"]}));
    assert_eq!(f.call("export_profile", json!({}))["preferences"], "");
}

#[test]
fn update_company_can_record_a_manual_check() {
    let f = Fixture::new();
    f.position("Acme", "Backend", "");
    let company = f.call("list_companies", json!({}))[0]["id"].clone();
    let out = f.call("update_company", json!({"company_id": company, "checked_today": true}));
    assert!(out["last_checked_manually_at"].is_string());
    let unscrapable = f.call("list_companies", json!({"scrape_status": "unscrapable"}));
    assert_eq!(unscrapable, json!([]));
}

#[test]
fn list_changes_shows_agent_and_app_changes() {
    let f = Fixture::new();
    let p = f.position("Acme", "Backend", "");
    mcp::ops::delete_position(&f.core, mcp::ops::Actor::App, p).unwrap();
    let all = f.call("list_changes", json!({}));
    let who: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["actor"].as_str().unwrap())
        .collect();
    assert_eq!(who, ["app", "agent"]);
    assert_eq!(
        f.call("list_changes", json!({"actor": "agent"}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
