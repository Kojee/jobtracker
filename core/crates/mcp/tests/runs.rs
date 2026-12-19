//! Background runs: start_scan / start_fetch_details return at once, get_run follows them, cancel_run stops them.
//! Pages under `slow.example` wait until the test opens the gate, so a run can be observed while it is going.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use mcp::{call_tool, Core};
use model::companies::{self, NewCompany};
use model::Db;
use serde_json::{json, Value};
use types::domain::Id;
use types::fixtures::StaticClient;
use types::http::{HttpClient, HttpResponse};
use types::Result;

const CAREERS_HTML: &str = "<html><body><h1>Careers</h1><p>We are hiring.</p>\
    <a href=\"/jobs/backend\">Backend Engineer</a></body></html>";

#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn open(&self) {
        *self.0 .0.lock().unwrap() = true;
        self.0 .1.notify_all();
    }
    fn wait(&self) {
        let mut open = self.0 .0.lock().unwrap();
        while !*open {
            open = self.0 .1.wait(open).unwrap();
        }
    }
}

/// Serves the same careers page for every URL; `slow.example` pages wait for the gate.
struct Gated {
    gate: Gate,
    pages: StaticClient,
}

impl Gated {
    fn get_page(&self, url: &str) -> Result<HttpResponse> {
        if url.contains("slow.example") {
            self.gate.wait();
        }
        let mut page = self.pages.get("https://page")?;
        page.url = url.to_string();
        Ok(page)
    }
}

impl HttpClient for Gated {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.get_page(url)
    }
    fn get_with_headers(&self, url: &str, _: &[(&str, &str)]) -> Result<HttpResponse> {
        self.get_page(url)
    }
    fn post_json(&self, url: &str, _: &Value) -> Result<HttpResponse> {
        self.get_page(url)
    }
    fn post_json_with_headers(&self, url: &str, _: &Value, _: &[(&str, &str)]) -> Result<HttpResponse> {
        self.get_page(url)
    }
    fn post_form(&self, url: &str, _: &[(&str, &str)], _: &[(&str, &str)]) -> Result<HttpResponse> {
        self.get_page(url)
    }
}

struct Env {
    core: Core,
    gate: Gate,
    _dir: tempfile::TempDir,
}

fn env() -> Env {
    let dir = tempfile::tempdir().expect("tmp");
    let gate = Gate::default();
    let http = Gated {
        gate: gate.clone(),
        pages: StaticClient::default().with("https://page", CAREERS_HTML),
    };
    let core = Core::with_http(
        Db::open_in_memory().expect("db"),
        dir.path().to_path_buf(),
        Arc::new(http),
    );
    Env { core, gate, _dir: dir }
}

impl Env {
    fn company(&self, name: &str, url: &str) -> Id {
        companies::create(
            &self.core.db,
            &NewCompany {
                name: name.into(),
                careers_url: url.into(),
                ..Default::default()
            },
        )
        .expect("company")
        .id
    }

    fn call(&self, name: &str, input: Value) -> Value {
        call_tool(&self.core, name, input).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// get_run until the run ends (the gate must be open by then).
    fn until_done(&self, id: i64) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let out = self.call("get_run", json!({"run_id": id, "wait_seconds": 2}));
            if out["run"]["status"] != "running" {
                return out;
            }
            assert!(Instant::now() < deadline, "run {id} did not end: {out}");
        }
    }
}

#[test]
fn a_scan_runs_in_the_background_and_pages_can_be_reviewed_while_it_goes() {
    let e = env();
    let fast = e.company("Fast", "https://fast.example/careers");
    e.company("Slow", "https://slow.example/careers");

    let started = Instant::now();
    let out = e.call("start_scan", json!({}));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "start_scan waited for the fetch"
    );
    assert_eq!(out["already_running"], false);
    assert_eq!(out["next_after"], 0);
    assert_eq!(out["run"]["kind"], "scan");
    assert_eq!(out["run"]["status"], "running");
    assert_eq!(out["run"]["total"], 2);
    assert!(out["filters"].is_object());
    let id = out["run"]["id"].as_i64().expect("run id");

    // A second start joins the running scan instead of starting another one.
    let again = e.call("start_scan", json!({"company_ids": [fast]}));
    assert_eq!(again["already_running"], true);
    assert_eq!(again["run"]["id"], id);
    let running = e.call("list_runs", json!({"status": "running"}));
    assert_eq!(running["runs"].as_array().map(Vec::len), Some(1));

    // The fast company lands while the slow one is held: its page can be reviewed already.
    let first = e.call("get_run", json!({"run_id": id, "wait_seconds": 10}));
    assert_eq!(first["run"]["status"], "running", "{first}");
    assert_eq!(first["run"]["done"], 1);
    let results = first["results"].as_array().expect("results");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["company"], "Fast");
    assert_eq!(results[0]["status"], "needs_review");
    assert_eq!(first["next_after"], results[0]["seq"]);
    let review = first["snapshots_to_review"].as_array().expect("review");
    assert_eq!(review.len(), 1);
    let snapshot = review[0]["snapshot_id"].as_i64().expect("snapshot");
    e.call("apply_scan", json!({"snapshot_id": snapshot, "empty": true}));

    // Nothing new yet: a short wait comes back empty, with the same cursor.
    let quiet = e.call(
        "get_run",
        json!({"run_id": id, "wait_seconds": 1, "after": first["next_after"]}),
    );
    assert_eq!(quiet["results"], json!([]));
    assert_eq!(quiet["next_after"], first["next_after"]);
    assert_eq!(quiet["snapshots_to_review"], json!([]));

    e.gate.open();
    let done = e.until_done(id);
    assert_eq!(done["run"]["status"], "finished", "{done}");
    assert_eq!(done["run"]["done"], 2);
    assert_eq!(done["run"]["summary"]["companies"], 2);
    assert!(done["run"]["finished_at"].is_string());
    let rest = e.call("get_run", json!({"run_id": id, "after": first["next_after"]}));
    let rest = rest["results"].as_array().expect("results");
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0]["company"], "Slow");
    let review = done["snapshots_to_review"].as_array().expect("review");
    assert_eq!(review.len(), 1, "only the slow page still waits: {done}");

    // The slot is free again.
    let next = e.call("start_scan", json!({"company_ids": [fast]}));
    assert_eq!(next["already_running"], false);
    assert_ne!(next["run"]["id"], id);
    e.until_done(next["run"]["id"].as_i64().unwrap());
}

#[test]
fn cancel_stops_taking_companies_and_keeps_what_was_done() {
    let e = env();
    for i in 0..8 {
        e.company(&format!("Slow {i}"), &format!("https://slow.example/{i}"));
    }
    let id = e.call("start_scan", json!({}))["run"]["id"].as_i64().expect("id");
    let cancelling = e.call("cancel_run", json!({"run_id": id}));
    assert_eq!(cancelling["status"], "running");
    assert_eq!(cancelling["cancel_requested"], true);

    e.gate.open();
    let done = e.until_done(id);
    assert_eq!(done["run"]["status"], "cancelled", "{done}");
    let n = done["run"]["done"].as_i64().unwrap_or(0);
    assert!(n < 8, "{done}");
    assert_eq!(done["results"].as_array().map(Vec::len), Some(n as usize));
    // Cancelling an ended run changes nothing.
    assert_eq!(e.call("cancel_run", json!({"run_id": id}))["status"], "cancelled");
}

#[test]
fn descriptions_are_fetched_in_the_background_too() {
    let e = env();
    let acme = e.company("Acme", "");
    for (title, url) in [
        ("Backend", "https://slow.example/jobs/1"),
        ("Frontend", "https://fast.example/jobs/2"),
    ] {
        model::positions::create(
            &e.core.db,
            &model::positions::NewPosition {
                company_id: acme,
                title: title.into(),
                url: url.into(),
                ..Default::default()
            },
        )
        .expect("position");
    }
    let out = e.call("start_fetch_details", json!({}));
    assert_eq!(out["run"]["kind"], "details");
    assert_eq!(out["run"]["total"], 2);
    assert!(out.get("filters").is_none());
    let id = out["run"]["id"].as_i64().expect("id");
    // A scan is a different kind: it may run at the same time.
    e.company("Other", "https://fast.example/careers");
    let scan = e.call("start_scan", json!({}));
    assert_eq!(scan["already_running"], false);

    e.gate.open();
    let done = e.until_done(id);
    assert_eq!(done["run"]["status"], "finished", "{done}");
    assert_eq!(done["run"]["summary"]["positions"], 2);
    assert!(done.get("snapshots_to_review").is_none());
    e.until_done(scan["run"]["id"].as_i64().unwrap());
    let kinds = e.call("list_runs", json!({"kind": "details"}));
    assert_eq!(kinds["runs"].as_array().map(Vec::len), Some(1));
}

#[test]
fn bad_input_is_refused() {
    let e = env();
    assert!(call_tool(&e.core, "get_run", json!({"run_id": 42})).is_err());
    assert!(call_tool(&e.core, "list_runs", json!({"kind": "nope"})).is_err());
    assert!(call_tool(&e.core, "cancel_run", json!({"run_id": 42})).is_err());
}
