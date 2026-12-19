//! Package 3 adapters replayed against `core/fixtures/<adapter>/*` (recorded from the Python app; Deel and Gem
//! recorded with curl for the port), plus a hand-made SmartRecruiters exchange.

use std::path::Path;

use serde_json::Value;
use types::filters::ScanFilters;
use types::fixtures::{fixture_dirs, FixtureClient, StaticClient};
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};

use adapters::adapter_for;

fn meta(dir: &Path) -> (AdapterConfig, ScanFilters) {
    let raw = std::fs::read_to_string(dir.join("meta.json")).expect("meta.json");
    let v: Value = serde_json::from_str(&raw).expect("meta.json is JSON");
    let cfg = serde_json::from_value(v.get("config").cloned().unwrap_or(Value::Null)).unwrap_or_default();
    let filters = serde_json::from_value(v.get("filters").cloned().unwrap_or(Value::Null)).unwrap_or_default();
    (cfg, filters)
}

/// `FixtureClient::expected()` cannot read the recorded files: `FetchResult` has no `#[serde(default)]` on
/// `html`/`text`, which the recorder omits. Fill them in before deserialising (contract issue, reported).
fn expected(dir: &Path) -> FetchResult {
    let raw = std::fs::read_to_string(dir.join("expected.json")).expect("expected.json");
    let mut v: Value = serde_json::from_str(&raw).expect("expected.json is JSON");
    if let Some(obj) = v.as_object_mut() {
        for key in ["html", "text"] {
            obj.entry(key).or_insert(Value::String(String::new()));
        }
    }
    serde_json::from_value(v).expect("expected.json is a FetchResult")
}

/// Ashby keeps Python's "Compensation: ...\n\n" description prefix and also fills `salary` with it.
fn expected_salary(adapter: &str, job: &Job) -> String {
    if adapter != "ashby" {
        return job.salary.clone();
    }
    job.description
        .strip_prefix("Compensation: ")
        .and_then(|rest| rest.split_once("\n\n").map(|(c, _)| c.to_string()))
        .or_else(|| job.description.strip_prefix("Compensation: ").map(str::to_string))
        .unwrap_or_default()
}

fn compare(adapter: &str, got: &FetchResult, want: &FetchResult) -> Vec<String> {
    let mut diffs = Vec::new();
    if got.adapter != want.adapter {
        diffs.push(format!("adapter {} != {}", got.adapter, want.adapter));
    }
    if got.complete != want.complete {
        diffs.push(format!("complete {} != {}", got.complete, want.complete));
    }
    if got.notes.is_empty() != want.notes.is_empty() {
        diffs.push(format!("notes {:?} vs {:?}", got.notes, want.notes));
    }
    let (g, w) = (
        got.jobs.clone().unwrap_or_default(),
        want.jobs.clone().unwrap_or_default(),
    );
    if g.len() != w.len() {
        diffs.push(format!("{} jobs != {}", g.len(), w.len()));
    }
    for (a, b) in g.iter().zip(w.iter()) {
        let label = &b.title;
        let mut check = |field: &str, x: &str, y: &str| {
            if x != y {
                diffs.push(format!("{label}: {field}\n  got:  {x:?}\n  want: {y:?}"));
            }
        };
        check("title", &a.title, &b.title);
        check("url", &a.url, &b.url);
        check("location", &a.location, &b.location);
        check("external_id", &a.external_id, &b.external_id);
        check("salary", &a.salary, &expected_salary(adapter, b));
        check("description", &a.description, &b.description);
        if a.posted_at != b.posted_at {
            diffs.push(format!("{label}: posted_at {:?} != {:?}", a.posted_at, b.posted_at));
        }
    }
    diffs
}

/// Replays every fixture of `name`; returns the number that passed. Panics with all differences otherwise.
fn replay(name: &str, expect_dirs: usize) -> usize {
    let adapter: Box<dyn Adapter> = adapter_for(name).expect("registered adapter");
    let dirs = fixture_dirs(name);
    assert_eq!(dirs.len(), expect_dirs, "{name} fixture count");
    let mut failures = Vec::new();
    for dir in &dirs {
        let client = FixtureClient::open(dir).expect("fixture");
        let (cfg, filters) = meta(dir);
        let result = adapter.fetch(&client, &cfg, &FetchContext { filters });
        let want = expected(dir);
        if want.adapter == "html" && want.jobs.is_none() {
            // The API call failed while recording (timeout, reset) and Python fell back to the careers page,
            // which is `scrape`'s job. The adapter itself must just fail.
            if result.is_ok() {
                failures.push(format!("{}: expected the API request to fail", dir.display()));
            }
            continue;
        }
        let got = match result {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        if std::env::var_os("REGEN_EXPECTED").is_some() && matches!(name, "deel" | "gem") {
            let json = serde_json::to_string_pretty(&got).expect("serialise");
            std::fs::write(dir.join("expected.json"), json + "\n").expect("write expected.json");
        }
        let mut diffs = compare(name, &got, &want);
        let left = client.unconsumed();
        if !left.is_empty() {
            diffs.push(format!("unconsumed requests: {left:?}"));
        }
        if !diffs.is_empty() {
            failures.push(format!("{}:\n{}", dir.display(), diffs.join("\n")));
        }
    }
    let passed = dirs.len() - failures.len();
    eprintln!("{name}: {passed}/{} fixtures pass", dirs.len());
    assert!(
        failures.is_empty(),
        "{name}: {} failing\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    passed
}

#[test]
fn ashby_fixtures() {
    types::skip_without_fixtures!();
    replay("ashby", 39);
}

#[test]
fn greenhouse_fixtures() {
    types::skip_without_fixtures!();
    replay("greenhouse", 37);
}

#[test]
fn lever_fixtures() {
    types::skip_without_fixtures!();
    replay("lever", 5);
}

#[test]
fn workable_fixtures() {
    types::skip_without_fixtures!();
    replay("workable", 3);
}

#[test]
fn deel_fixtures() {
    types::skip_without_fixtures!();
    replay("deel", 2);
}

#[test]
fn gem_fixtures() {
    types::skip_without_fixtures!();
    replay("gem", 1);
}

#[test]
fn deel_and_gem_listings_carry_dates_and_descriptions() {
    types::skip_without_fixtures!();
    for name in ["deel", "gem"] {
        for dir in fixture_dirs(name) {
            let want = expected(&dir);
            let jobs = want.jobs.unwrap_or_default();
            assert!(!jobs.is_empty(), "{}", dir.display());
            for j in &jobs {
                assert!(j.posted_at.is_some(), "{}: {}", dir.display(), j.title);
                assert!(j.description.len() > 200, "{}: {}", dir.display(), j.title);
                assert!(!j.location.is_empty() && !j.external_id.is_empty(), "{}", j.title);
            }
        }
    }
}

#[test]
fn smartrecruiters_pages_details_and_keep() {
    let base = "https://api.smartrecruiters.com/v1/companies/Acme/postings";
    let listing = r#"{"content": [
        {"id": "744000001", "name": "Backend Engineer", "releasedDate": "2025-10-01T09:30:00.000Z",
         "location": {"city": "Milan", "country": "it", "remote": true}},
        {"id": "744000002", "name": "Sales Manager", "location": {"city": "Austin", "country": "us"}},
        {"id": "744000003", "name": "Platform Engineer", "location": {"city": "", "country": "de"}}
    ]}"#;
    let detail = r#"{"jobAd": {"sections": {
        "companyDescription": {"title": "Company", "text": "<p>We build &amp; ship.</p>"},
        "jobDescription": {"title": "Job", "text": "<ul><li>Rust</li><li>Go</li></ul>"},
        "qualifications": {"title": "Q", "text": "<p>5 years</p>"},
        "additionalInformation": {"title": "More", "text": "<p>Hybrid</p>"},
        "videos": []
    }}}"#;
    let client = StaticClient::default()
        .with(&format!("{base}?limit=100&offset=0"), listing)
        .with(&format!("{base}/744000001"), detail);
    // 744000003's detail is missing: Python swallowed that and left the description empty.
    let filters = ScanFilters {
        keywords: vec!["engineer".into()],
        ..Default::default()
    };
    let cfg = AdapterConfig::new().with("org", "Acme");
    let res = adapter_for("smartrecruiters")
        .expect("registered")
        .fetch(&client, &cfg, &FetchContext { filters })
        .expect("fetch");
    assert_eq!(res.adapter, "smartrecruiters");
    assert!(res.complete);
    let jobs = res.jobs.expect("jobs");
    assert_eq!(jobs.len(), 2, "Sales Manager is dropped by keep()");
    assert_eq!(jobs[0].title, "Backend Engineer");
    assert_eq!(jobs[0].url, "https://jobs.smartrecruiters.com/Acme/744000001");
    assert_eq!(jobs[0].external_id, "744000001");
    assert_eq!(jobs[0].location, "Milan, it, Remote");
    assert_eq!(
        jobs[0].description,
        "We build & ship.\n\nRust\n\nGo\n\n5 years\n\nHybrid"
    );
    assert_eq!(
        jobs[0].posted_at.map(|d| d.to_rfc3339()),
        Some("2025-10-01T09:30:00+00:00".to_string())
    );
    assert_eq!(jobs[1].location, "de");
    assert_eq!(jobs[1].description, "");
    assert!(jobs[1].posted_at.is_none());
}

#[test]
fn smartrecruiters_follows_full_pages() {
    let base = "https://api.smartrecruiters.com/v1/companies/Big/postings";
    let page = |start: usize, n: usize| {
        let items: Vec<String> = (start..start + n)
            .map(|i| format!(r#"{{"id": "{i}", "name": "Engineer {i}", "location": {{}}}}"#))
            .collect();
        format!(r#"{{"content": [{}]}}"#, items.join(","))
    };
    let client = StaticClient::default()
        .with(&format!("{base}?limit=100&offset=0"), &page(0, 100))
        .with(&format!("{base}?limit=100&offset=100"), &page(100, 3));
    let cfg = AdapterConfig::new().with("org", "Big");
    let res = adapter_for("smartrecruiters")
        .expect("registered")
        .fetch(&client, &cfg, &FetchContext::default())
        .expect("fetch");
    assert_eq!(res.jobs.expect("jobs").len(), 103);
}
