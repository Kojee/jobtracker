//! Scan tools over an in-memory database and recorded / static HTTP responses.

use std::path::Path;
use std::sync::Arc;

use mcp::{call_tool, tools, Core};
use model::captures::{self, NewCapture};
use model::companies::{self, NewCompany};
use model::profile::{self, ProfilePatch};
use model::{positions, Db};
use serde_json::{json, Value};
use types::domain::{Id, ScrapeStatus, SnapshotStatus};
use types::fixtures::{fixtures_root, FixtureClient, StaticClient};
use types::http::HttpClient;

fn core_with(http: impl HttpClient + 'static, dir: &Path) -> Core {
    Core::with_http(Db::open_in_memory().expect("db"), dir.to_path_buf(), Arc::new(http))
}

fn company(core: &Core, name: &str, url: &str) -> Id {
    companies::create(
        &core.db,
        &NewCompany {
            name: name.into(),
            careers_url: url.into(),
            ..Default::default()
        },
    )
    .expect("company")
    .id
}

fn call(core: &Core, name: &str, input: Value) -> Value {
    call_tool(core, name, input).unwrap_or_else(|e| panic!("{name}: {e}"))
}

const CAREERS_HTML: &str = "<html><body><h1>Careers at Acme</h1><p>We are hiring.</p>\
    <a href=\"/jobs/backend\">Backend Engineer</a><a href=\"/jobs/chef\">Chef</a></body></html>";

#[test]
fn scan_ashby_company_upserts_positions_with_an_auto_snapshot() {
    types::skip_without_fixtures!();
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = fixtures_root().join("ashby/dust");
    let fixture = FixtureClient::open(&dir).expect("fixture");
    let expected = fixture.expected().expect("expected");
    let core = core_with(fixture, tmp.path());
    let id = company(&core, "Dust", "https://jobs.ashbyhq.com/dust");

    let out = call(&core, "scan_companies", json!({}));
    assert_eq!(out["run"]["summary"]["companies"], 1);
    assert_eq!(out["run"]["summary"]["auto"], 1);
    assert_eq!(out["run"]["summary"]["needs_review"], 0);
    let r = &out["results"][0];
    assert_eq!(r["status"], "auto");
    assert_eq!(r["adapter"], "ashby");
    assert_eq!(r["company_id"], id);
    let n_jobs = expected.jobs.as_ref().map(Vec::len).unwrap_or(0) as u64;
    assert_eq!(r["found"], n_jobs);
    assert!(r["new"].as_u64().unwrap_or(0) > 0);
    assert!(r.get("snapshot_id").is_none());
    assert_eq!(out["snapshots_to_review"], json!([]));
    assert_eq!(out["run"]["summary"]["new_positions_auto"], r["new"]);

    let snaps =
        model::scans::list_snapshots(&core.db, Some(out["run"]["id"].as_i64().unwrap_or(0)), None).expect("snaps");
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].snapshot.status, SnapshotStatus::Auto);
    assert_eq!(snaps[0].snapshot.adapter, "ashby");
    let c = companies::get(&core.db, id).expect("company");
    assert_eq!(c.scrape_status, ScrapeStatus::Ok);
    assert_eq!(c.adapter, "ashby");
    let open = positions::count(&core.db, &Default::default()).expect("count");
    assert_eq!(open as u64, r["new"].as_u64().unwrap_or(0));
    let run = model::scans::last_run(&core.db).expect("run").expect("some run");
    assert!(run.finished_at.is_some());
}

#[test]
fn generic_page_becomes_a_needs_review_snapshot_and_errors_are_recorded() {
    let tmp = tempfile::tempdir().expect("tmp");
    let http = StaticClient::default().with("https://acme.example/careers", CAREERS_HTML);
    let core = core_with(http, tmp.path());
    let acme = company(&core, "Acme Corp.", "https://acme.example/careers");
    let broken = company(&core, "Broken", "https://broken.example/jobs");

    let out = call(&core, "scan_companies", Value::Null);
    assert_eq!(out["run"]["summary"]["companies"], 2);
    assert_eq!(out["run"]["summary"]["needs_review"], 1);
    assert_eq!(out["run"]["summary"]["errors"], 1);
    let review = &out["snapshots_to_review"][0];
    assert_eq!(review["company_id"], acme);
    assert_eq!(review["status"], "needs_review");
    assert_eq!(review["adapter"], "html");
    assert!(review["text_chars"].as_u64().unwrap_or(0) > 0);
    let err = out["results"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["company_id"] == broken))
        .expect("broken result");
    assert_eq!(err["status"], "error");
    assert!(err["error"].as_str().unwrap_or("").contains("broken.example"));
    assert!(err["snapshot_id"].is_i64());

    let snap_id = review["snapshot_id"].as_i64().expect("snapshot id");
    let snap = model::scans::get_snapshot(&core.db, snap_id).expect("snapshot");
    assert_eq!(snap.snapshot.status, SnapshotStatus::NeedsReview);
    for p in [&snap.snapshot.html_path, &snap.snapshot.text_path] {
        let path = Path::new(p);
        assert!(path.is_absolute() && path.exists(), "{p}");
        assert!(path.starts_with(tmp.path().join("snapshots")));
        assert!(path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("")
            .starts_with("acme-corp-"));
    }
    let text = call(&core, "get_snapshot_text", json!({"snapshot_id": snap_id}));
    assert_eq!(text["company"], "Acme Corp.");
    assert_eq!(text["url"], "https://acme.example/careers");
    assert!(text["text"].as_str().unwrap_or("").contains("Backend Engineer"));
    assert_eq!(text["truncated"], false);
    let one = call(
        &core,
        "get_snapshot_text",
        json!({"snapshot_id": snap_id, "offset": 0, "limit": 1}),
    );
    assert_eq!(one["truncated"], one["total_lines"].as_u64().unwrap_or(0) > 1);

    // Rescanning supersedes the unreviewed snapshot.
    call(&core, "scan_companies", json!({"company_ids": [acme]}));
    let old = model::scans::get_snapshot(&core.db, snap_id).expect("snapshot");
    assert_eq!(old.snapshot.status, SnapshotStatus::Superseded);
    let c = companies::get(&core.db, acme).expect("company");
    assert_eq!(c.adapter, "html");
    assert!(c.last_scanned_at.is_some());
}

fn review_snapshot(core: &Core, name: &str) -> (Id, Id) {
    let id = company(core, name, "https://acme.example/careers");
    let out = call(core, "scan_companies", json!({"company_ids": [id]}));
    (
        id,
        out["snapshots_to_review"][0]["snapshot_id"].as_i64().expect("snapshot"),
    )
}

#[test]
fn apply_scan_jobs_empty_and_illegible() {
    let tmp = tempfile::tempdir().expect("tmp");
    let http = StaticClient::default().with("https://acme.example/careers", CAREERS_HTML);
    let core = core_with(http, tmp.path());
    profile::update(
        &core.db,
        &ProfilePatch {
            filter_keywords: Some(vec!["engineer".into()]),
            ..Default::default()
        },
    )
    .expect("filters");

    let (acme, snap) = review_snapshot(&core, "Acme");
    // Neither or several modes: rejected.
    assert!(call_tool(&core, "apply_scan", json!({"snapshot_id": snap})).is_err());
    assert!(call_tool(
        &core,
        "apply_scan",
        json!({"snapshot_id": snap, "empty": true, "jobs": []})
    )
    .is_err());

    let out = call(
        &core,
        "apply_scan",
        json!({"snapshot_id": snap, "complete": true, "jobs": [
            {"title": "Backend Engineer", "url": "https://acme.example/jobs/backend", "location": "Remote"},
            {"title": "Chef", "url": "https://acme.example/jobs/chef"}
        ]}),
    );
    assert_eq!(out["company"], "Acme");
    assert_eq!(out["found"], 2);
    assert_eq!(out["kept"], 1);
    assert_eq!(out["filtered_out"], 1);
    assert_eq!(out["new"], 1);
    assert!(out.get("scrape_status").is_none());
    let s = model::scans::get_snapshot(&core.db, snap).expect("snap");
    assert_eq!(s.snapshot.status, SnapshotStatus::Legible);
    assert_eq!(
        (s.snapshot.jobs_found, s.snapshot.jobs_kept, s.snapshot.jobs_new),
        (2, 1, 1)
    );
    let c = companies::get(&core.db, acme).expect("company");
    assert_eq!((c.scrape_status, c.adapter.as_str()), (ScrapeStatus::Ok, "html"));

    let (_, snap2) = review_snapshot(&core, "Acme Two");
    let out = call(&core, "apply_scan", json!({"snapshot_id": snap2, "empty": true}));
    assert_eq!(out["found"], 0);
    assert_eq!(out["new"], 0);
    let s = model::scans::get_snapshot(&core.db, snap2).expect("snap");
    assert_eq!(s.snapshot.status, SnapshotStatus::Legible);

    let (other, snap3) = review_snapshot(&core, "Acme Three");
    let out = call(
        &core,
        "apply_scan",
        json!({"snapshot_id": snap3, "illegible": "login wall"}),
    );
    assert_eq!(
        out,
        json!({"company": "Acme Three", "scrape_status": "unscrapable", "note": "login wall"})
    );
    let s = model::scans::get_snapshot(&core.db, snap3).expect("snap");
    assert_eq!(s.snapshot.status, SnapshotStatus::Illegible);
    assert_eq!(s.snapshot.error, "login wall");
    let c = companies::get(&core.db, other).expect("company");
    assert_eq!(c.scrape_status, ScrapeStatus::Unscrapable);
    assert_eq!(c.scrape_note, "login wall");
}

#[test]
fn create_company_adds_once_and_is_scannable() {
    let tmp = tempfile::tempdir().expect("tmp");
    let core = core_with(StaticClient::default(), tmp.path());
    let out = call(
        &core,
        "create_company",
        json!({"name": "  Axpo Italia ", "careers_url": " https://jobs.axpo.example/it ", "website": "https://axpo.example", "notes": "Genova desk"}),
    );
    assert_eq!(out["created"], true);
    let c = &out["company"];
    assert_eq!(c["name"], "Axpo Italia");
    assert_eq!(c["careers_url"], "https://jobs.axpo.example/it");
    assert_eq!(c["website"], "https://axpo.example");
    assert_eq!(c["notes"], "Genova desk");
    assert_eq!(c["scrape_status"], "untested");
    let id = c["id"].as_i64().expect("id");
    let scannable = companies::list_scannable(&core.db, &[], false).expect("scannable");
    assert_eq!(scannable.iter().map(|c| c.id).collect::<Vec<_>>(), vec![id]);

    // Same name, other case: the existing company comes back unchanged.
    let again = call(
        &core,
        "create_company",
        json!({"name": "axpo italia", "careers_url": "https://other.example/jobs"}),
    );
    assert_eq!(again["created"], false);
    assert_eq!(again["company"]["id"], id);
    assert_eq!(again["company"]["careers_url"], "https://jobs.axpo.example/it");
    assert_eq!(companies::list(&core.db).expect("list").len(), 1);

    // Only the name is required.
    let bare = call(&core, "create_company", json!({"name": "Statkraft"}));
    assert_eq!(bare["created"], true);
    assert_eq!(bare["company"]["careers_url"], "");

    assert!(call_tool(&core, "create_company", json!({"name": "   "})).is_err());
    assert!(call_tool(&core, "create_company", json!({"careers_url": "https://x.example"})).is_err());
}

#[test]
fn update_company_is_partial() {
    let tmp = tempfile::tempdir().expect("tmp");
    let core = core_with(StaticClient::default(), tmp.path());
    let id = company(&core, "Acme", "https://acme.example/careers");
    companies::mark_company_ok(&core.db, id, "html").expect("ok");
    let out = call(&core, "update_company", json!({"company_id": id, "notes": "big"}));
    assert_eq!(out["notes"], "big");
    assert_eq!(out["scrape_status"], "ok");
    assert_eq!(out["careers_url"], "https://acme.example/careers");
    let out = call(
        &core,
        "update_company",
        json!({"company_id": id, "careers_url": "https://jobs.ashbyhq.com/acme"}),
    );
    assert_eq!(out["scrape_status"], "untested");
    let out = call(
        &core,
        "update_company",
        json!({"company_id": id, "scrape_status": "paused"}),
    );
    assert_eq!(out["scrape_status"], "paused");
    assert!(call_tool(
        &core,
        "update_company",
        json!({"company_id": id, "scrape_status": "bogus"})
    )
    .is_err());
}

fn capture(core: &Core, dir: &Path, text: &str) -> Id {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tp = dir.join(format!("capture-{n}.txt"));
    std::fs::write(&tp, text).expect("write");
    captures::create(
        &core.db,
        &NewCapture {
            url: "https://boards.example/acme/123".into(),
            title: "Chef at Acme".into(),
            html_path: String::new(),
            text_path: tp.to_string_lossy().into_owned(),
        },
    )
    .expect("capture")
    .id
}

#[test]
fn captures_are_listed_applied_without_filters_and_skipped() {
    let tmp = tempfile::tempdir().expect("tmp");
    let core = core_with(StaticClient::default(), tmp.path());
    profile::update(
        &core.db,
        &ProfilePatch {
            filter_keywords: Some(vec!["engineer".into()]),
            filter_exclude_keywords: Some(vec!["chef".into()]),
            ..Default::default()
        },
    )
    .expect("filters");
    let existing = company(&core, "Acme", "");
    let cap = capture(&core, tmp.path(), "line one\nline two\nline three");
    let cap2 = capture(&core, tmp.path(), "other");

    let list = call(&core, "list_captures", Value::Null);
    assert_eq!(list.as_array().map(Vec::len), Some(2));
    assert!(list[0].get("text_path").is_none());

    let text = call(
        &core,
        "get_capture_text",
        json!({"capture_id": cap, "offset": 1, "limit": 1}),
    );
    assert_eq!(text["text"], "line two");
    assert_eq!(text["total_lines"], 3);
    assert_eq!(text["offset"], 1);
    assert_eq!(text["truncated"], true);

    let out = call(
        &core,
        "apply_capture",
        json!({"capture_id": cap, "company": " acme ", "note": "from LinkedIn", "jobs": [
            {"title": "Chef", "url": "https://boards.example/acme/123", "location": "Sydney"}
        ]}),
    );
    assert_eq!(out["company"], "Acme");
    assert_eq!(out["company_created"], false);
    assert_eq!(out["found"], 1);
    assert_eq!(out["kept"], 1);
    assert_eq!(out["filtered_out"], 0);
    assert_eq!(out["new"], 1);
    let c = captures::get(&core.db, cap).expect("capture");
    assert_eq!(c.capture.status, types::domain::CaptureStatus::Processed);
    assert_eq!(c.capture.company_id, Some(existing));
    assert_eq!(c.capture.note, "from LinkedIn");

    let out = call(
        &core,
        "apply_capture",
        json!({"capture_id": cap2, "company": "NewCo", "careers_url": "https://newco.example/jobs", "jobs": []}),
    );
    assert_eq!(out["company_created"], true);
    let (newco, _) = companies::get_or_create_by_name(&core.db, "newco", "").expect("newco");
    assert_eq!(newco.careers_url, "https://newco.example/jobs");

    let cap3 = capture(&core, tmp.path(), "x");
    let out = call(&core, "skip_capture", json!({"capture_id": cap3, "note": "duplicate"}));
    assert_eq!(out, json!({"id": cap3, "status": "skipped"}));
    assert_eq!(call(&core, "list_captures", json!({})), json!([]));
}

const JOB_PAGE: &str = "<html><body><main><h1>Backend Engineer</h1>\
    <h2>Responsibilities</h2><p>You will build APIs and services in Rust for our platform team.</p>\
    <h2>Requirements</h2><p>Experience with distributed systems and databases.</p></main></body></html>";

#[test]
fn fetch_details_saves_improved_descriptions() {
    let tmp = tempfile::tempdir().expect("tmp");
    let http = StaticClient::default().with("https://acme.example/jobs/backend", JOB_PAGE);
    let core = core_with(http, tmp.path());
    let cap = capture(&core, tmp.path(), "x");
    call(
        &core,
        "apply_capture",
        json!({"capture_id": cap, "company": "Acme", "jobs": [
            {"title": "Backend Engineer", "url": "https://acme.example/jobs/backend"},
            {"title": "Gone", "url": "https://acme.example/jobs/missing"},
            {"title": "Described", "url": "https://acme.example/jobs/described", "description": "already here"}
        ]}),
    );

    let out = call(&core, "fetch_details", Value::Null);
    assert_eq!(out["run"]["status"], "finished", "{out}");
    assert_eq!(out["run"]["kind"], "details");
    assert_eq!(out["run"]["summary"], json!({"positions": 2, "saved": 1, "failed": 1}));
    let arr = out["results"].as_array().expect("array");
    assert_eq!(arr.len(), 2, "{out}");
    let done = arr.iter().find(|r| r["title"] == "Backend Engineer").expect("done");
    assert_eq!(done["saved"], true);
    assert_eq!(done["job_text"], true);
    assert!(done["chars"].as_u64().unwrap_or(0) > 0);
    let gone = arr.iter().find(|r| r.get("error").is_some()).expect("failed one");
    assert_eq!(gone["title"], "Gone");
    assert!(gone["id"].is_i64() && gone["seq"].is_i64());
    let id = done["id"].as_i64().expect("id");
    let p = positions::get(&core.db, id).expect("position");
    assert!(p.description.contains("Responsibilities"));

    // Now it has a description: no longer a candidate unless refetch_thin, and "already here" is thin.
    let out = call(&core, "fetch_details", json!({"position_ids": [id]}));
    assert_eq!(out["results"], json!([]));
    assert_eq!(out["run"]["total"], 0);
    let out = call(&core, "fetch_details", json!({"refetch_thin": true, "limit": 10}));
    let titles: Vec<&str> = out["results"]
        .as_array()
        .map(|a| a.iter().filter_map(|r| r["title"].as_str()).collect())
        .unwrap_or_default();
    assert!(!titles.contains(&"Backend Engineer"), "{out}");
    assert_eq!(titles.len(), 2, "{out}");
}

#[test]
fn status_counts() {
    let tmp = tempfile::tempdir().expect("tmp");
    let http = StaticClient::default().with("https://acme.example/careers", CAREERS_HTML);
    let core = core_with(http, tmp.path());
    company(&core, "NoUrl", "");
    review_snapshot(&core, "Acme");
    capture(&core, tmp.path(), "x");
    let out = call(&core, "status", Value::Null);
    assert_eq!(out["companies"], 2);
    assert_eq!(out["companies_missing_url"], 1);
    assert_eq!(out["captures_pending"], 1);
    assert_eq!(out["snapshots_needing_review"], 1);
    assert_eq!(out["positions_open"], 0);
    assert!(out["last_scan"]["id"].is_i64());
}

#[test]
fn tools_with_all_default_inputs_accept_null() {
    let tmp = tempfile::tempdir().expect("tmp");
    let core = core_with(StaticClient::default(), tmp.path());
    let scan_tools: Vec<_> = tools().into_iter().take(11).collect();
    for name in ["scan_companies", "list_captures", "fetch_details", "status"] {
        let t = scan_tools.iter().find(|t| t.name == name).expect("tool");
        (t.handler)(&core, Value::Null).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(t.input_schema["type"], "object", "{name}");
    }
    // Tools with a required id reject null with an input error rather than panicking.
    for name in [
        "get_snapshot_text",
        "apply_scan",
        "create_company",
        "update_company",
        "get_capture_text",
        "apply_capture",
        "skip_capture",
    ] {
        let t = scan_tools.iter().find(|t| t.name == name).expect("tool");
        assert!(
            matches!((t.handler)(&core, Value::Null), Err(types::Error::Invalid(_))),
            "{name}"
        );
    }
}
