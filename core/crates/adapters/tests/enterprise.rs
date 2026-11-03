//! Package 4 adapters replayed against `core/fixtures/<adapter>/*` (recorded from the Python app).

use std::path::Path;
use std::time::Duration;

use adapters::eightfold_pcsx::EightfoldPcsx;
use serde_json::Value;
use types::filters::ScanFilters;
use types::fixtures::{fixture_dirs, FixtureClient};
use types::http::{HttpClient, HttpResponse, RETRIES};
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult};
use types::{Error, Result};

/// The real client (`scrape::ReqwestClient`) retries 429/503 up to `RETRIES` times; `FixtureClient` serves
/// each recorded 429 as an error, so tests put the same retry loop in front of it.
struct Retrying<'a>(&'a FixtureClient);

impl Retrying<'_> {
    fn retry(&self, f: impl Fn() -> Result<HttpResponse>) -> Result<HttpResponse> {
        let mut attempt = 0;
        loop {
            match f() {
                Err(Error::Http {
                    status: Some(429 | 503),
                    ..
                }) if attempt < RETRIES => attempt += 1,
                other => return other,
            }
        }
    }
}

impl HttpClient for Retrying<'_> {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.retry(|| self.0.get(url))
    }
    fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse> {
        self.retry(|| self.0.get_with_headers(url, headers))
    }
    fn post_json(&self, url: &str, payload: &Value) -> Result<HttpResponse> {
        self.retry(|| self.0.post_json(url, payload))
    }
    fn post_json_with_headers(&self, url: &str, payload: &Value, headers: &[(&str, &str)]) -> Result<HttpResponse> {
        self.retry(|| self.0.post_json_with_headers(url, payload, headers))
    }
    fn post_form(&self, url: &str, fields: &[(&str, &str)], headers: &[(&str, &str)]) -> Result<HttpResponse> {
        self.retry(|| self.0.post_form(url, fields, headers))
    }
}

struct Fixture {
    client: FixtureClient,
    config: AdapterConfig,
    ctx: FetchContext,
    expected: FetchResult,
}

fn load(dir: &Path) -> Fixture {
    let client = FixtureClient::open(dir).unwrap();
    let meta = client.meta().unwrap();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
    let filters: ScanFilters =
        serde_json::from_value(raw.get("filters").cloned().unwrap_or(Value::Null)).unwrap_or_default();
    // `FixtureClient::expected()` fails on these files: they omit `html`/`text` and `FetchResult` has no
    // `#[serde(default)]` on them (contract issue reported). Fill the defaults before deserialising.
    let mut want: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("expected.json")).unwrap()).unwrap();
    for key in ["html", "text"] {
        want.as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert(Value::String(String::new()));
    }
    let expected: FetchResult = serde_json::from_value(want).unwrap();
    Fixture {
        client,
        config: meta.config,
        ctx: FetchContext { filters },
        expected,
    }
}

fn assert_same(dir: &Path, got: &FetchResult, expected: &FetchResult) {
    let name = dir.display();
    assert_eq!(got.adapter, expected.adapter, "{name}: adapter");
    assert_eq!(got.complete, expected.complete, "{name}: complete");
    assert_eq!(got.notes, expected.notes, "{name}: notes");
    let (got_jobs, want_jobs) = (
        got.jobs.as_deref().unwrap_or(&[]),
        expected.jobs.as_deref().unwrap_or(&[]),
    );
    assert_eq!(
        got_jobs.iter().map(|j| &j.url).collect::<Vec<_>>(),
        want_jobs.iter().map(|j| &j.url).collect::<Vec<_>>(),
        "{name}: job urls"
    );
    for (g, w) in got_jobs.iter().zip(want_jobs) {
        let ctx = format!("{name}: {}", w.url);
        assert_eq!(g.title, w.title, "{ctx}: title");
        assert_eq!(g.location, w.location, "{ctx}: location");
        assert_eq!(g.external_id, w.external_id, "{ctx}: external_id");
        assert_eq!(g.salary, w.salary, "{ctx}: salary");
        assert_eq!(g.posted_at, w.posted_at, "{ctx}: posted_at");
        assert_eq!(g.description, w.description, "{ctx}: description");
    }
}

/// Runs every fixture of `adapter` and returns how many passed (all must, or the test panics).
fn run_all(
    adapter: &str,
    fetch: impl Fn(&dyn HttpClient, &AdapterConfig, &FetchContext) -> Result<FetchResult>,
) -> usize {
    let dirs = fixture_dirs(adapter);
    assert!(!dirs.is_empty(), "no fixtures for {adapter}");
    for dir in &dirs {
        let f = load(dir);
        let got = fetch(&Retrying(&f.client), &f.config, &f.ctx).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        assert_same(dir, &got, &f.expected);
        assert!(
            f.client.unconsumed().is_empty(),
            "{}: unconsumed {:?}",
            dir.display(),
            f.client.unconsumed()
        );
    }
    eprintln!("{adapter}: {} fixtures passed", dirs.len());
    dirs.len()
}

#[test]
fn workday_fixtures() {
    assert_eq!(
        run_all("workday", |h, c, x| adapters::workday::Workday.fetch(h, c, x)),
        7
    );
}

#[test]
fn oracle_hcm_fixtures() {
    assert_eq!(
        run_all("oracle_hcm", |h, c, x| adapters::oracle_hcm::OracleHcm.fetch(h, c, x)),
        2
    );
}

#[test]
fn amazon_fixtures() {
    assert_eq!(run_all("amazon", |h, c, x| adapters::amazon::Amazon.fetch(h, c, x)), 1);
}

#[test]
fn eightfold_pcsx_fixtures() {
    let n = run_all("eightfold_pcsx", |h, c, x| {
        EightfoldPcsx.fetch_with_delay(h, c, x, Duration::ZERO)
    });
    assert_eq!(n, 1);
}

/// Netflix was recorded while the API rate-limited the scan: page `start=120` answered 429 five times, the
/// Python dispatcher fell back to the generic HTML page (`expected.json` has adapter `html`). That fallback
/// belongs to `scrape::fetch_company_listing`, so the adapter itself must fail with the 429, leaving only
/// the careers-page GET unconsumed.
#[test]
fn eightfold_fixtures() {
    let dirs = fixture_dirs("eightfold");
    assert_eq!(dirs.len(), 1);
    for dir in &dirs {
        let f = load(dir);
        assert_eq!(f.expected.adapter, "html");
        assert!(f.expected.notes[0].starts_with("eightfold API failed (429"));
        match adapters::eightfold::Eightfold.fetch(&Retrying(&f.client), &f.config, &f.ctx) {
            Err(Error::Http {
                status: Some(429), url, ..
            }) => assert!(url.contains("start=120"), "{url}"),
            other => panic!("expected a 429, got {other:?}"),
        }
        assert_eq!(
            f.client.unconsumed(),
            vec!["GET https://explore.jobs.netflix.net/careers".to_string()]
        );
    }
}
