//! The Python `html_to_text` output recorded in `core/fixtures/html/*/expected.json` must be reproduced exactly,
//! both directly and through `fetch_company_listing` replaying the recorded responses.

use std::path::Path;

use serde_json::Value;
use types::fixtures::{fixture_dirs, FixtureClient};
use types::http::{HttpClient, HttpResponse};
use types::scrape::{Adapter, FetchContext, FetchResult};
use types::Result;

fn read_json(path: &Path) -> Value {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn first_diff(a: &str, b: &str) -> String {
    let i = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let ctx = |s: &str| s.chars().skip(i.saturating_sub(80)).take(200).collect::<String>();
    format!(
        "first difference at char {i}\n--- rust\n{:?}\n--- python\n{:?}",
        ctx(a),
        ctx(b)
    )
}

/// Writes the Rust rendering next to the scratch directory named by `SCRAPE_DUMP` for manual diffing.
fn dump(name: &str, text: &str) {
    if let Ok(dir) = std::env::var("SCRAPE_DUMP") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(Path::new(&dir).join(format!("{name}.txt")), text);
    }
}

#[test]
fn html_to_text_matches_python_on_single_page_fixtures() {
    types::skip_without_fixtures!();
    let mut checked = 0;
    let mut failures = Vec::new();
    for dir in fixture_dirs("html") {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let expected = read_json(&dir.join("expected.json"));
        let Some(want) = expected.get("text").and_then(Value::as_str) else {
            continue;
        };
        if expected.get("adapter").and_then(Value::as_str) != Some("html") {
            continue; // paginated: covered by the end-to-end test
        }
        let meta = read_json(&dir.join("meta.json"));
        let responses = read_json(&dir.join("responses.json"));
        let careers_url = meta["careers_url"].as_str().unwrap_or("");
        let body_file = responses[0]["body"].as_str().unwrap_or("");
        let html = std::fs::read_to_string(dir.join(body_file)).unwrap_or_default();
        let got = scrape::html_to_text(&html, careers_url, scrape::MAX_TEXT_CHARS);
        dump(&name, &got);
        checked += 1;
        if got != want {
            failures.push(format!("{name}: {}", first_diff(&got, want)));
        }
    }
    assert!(checked >= 5, "only {checked} fixtures checked");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Serves the recorded responses; a first request for the careers URL that was recorded under its redirect
/// target (trailing slash, moved page) is served from the recorded entry instead.
struct Redirecting {
    inner: FixtureClient,
    from: String,
    to: String,
}

impl Redirecting {
    fn map<'a>(&'a self, url: &'a str) -> &'a str {
        if url == self.from {
            &self.to
        } else {
            url
        }
    }
}

impl HttpClient for Redirecting {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.inner.get(self.map(url))
    }
    fn get_with_headers(&self, url: &str, h: &[(&str, &str)]) -> Result<HttpResponse> {
        self.inner.get_with_headers(self.map(url), h)
    }
    fn post_json(&self, url: &str, p: &Value) -> Result<HttpResponse> {
        self.inner.post_json(url, p)
    }
    fn post_json_with_headers(&self, url: &str, p: &Value, h: &[(&str, &str)]) -> Result<HttpResponse> {
        self.inner.post_json_with_headers(url, p, h)
    }
    fn post_form(&self, url: &str, f: &[(&str, &str)], h: &[(&str, &str)]) -> Result<HttpResponse> {
        self.inner.post_form(url, f, h)
    }
}

/// Stands in for the ATS adapters (package 3): any board URL gets an adapter returning one job.
struct FakeAts;

impl Adapter for FakeAts {
    fn name(&self) -> &'static str {
        "fake-ats"
    }
    fn fetch(
        &self,
        _http: &dyn HttpClient,
        _cfg: &types::scrape::AdapterConfig,
        _ctx: &FetchContext,
    ) -> Result<FetchResult> {
        Ok(FetchResult::jobs("fake-ats", vec![]))
    }
}

fn is_thin_note(n: &str) -> bool {
    n.starts_with("thin page (")
}

#[test]
fn fetch_company_listing_reproduces_recorded_results() {
    types::skip_without_fixtures!();
    let ctx = FetchContext::default();
    let mut failures = Vec::new();
    let mut checked = 0;
    for dir in fixture_dirs("html") {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let expected = read_json(&dir.join("expected.json"));
        let meta = read_json(&dir.join("meta.json"));
        let responses = read_json(&dir.join("responses.json"));
        let careers_url = meta["careers_url"].as_str().unwrap_or("").to_string();
        let recorded_first = responses[0]["url"].as_str().unwrap_or("").to_string();
        let http = Redirecting {
            inner: FixtureClient::open(&dir).expect("fixture"),
            from: careers_url.clone(),
            to: recorded_first,
        };
        let want_adapter = expected["adapter"].as_str().unwrap_or("");
        let res = if want_adapter == "html" || want_adapter == "html-paged" {
            // Generic pages: no adapter recognised.
            scrape::fetch_company_listing(&http, &careers_url, &ctx, &|_| None)
        } else {
            // Embedded board: only the board URL gets an adapter.
            scrape::fetch_company_listing(&http, &careers_url, &ctx, &|u: &str| {
                (u != careers_url).then(|| Box::new(FakeAts) as Box<dyn Adapter>)
            })
        };
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{name}: error {e}"));
                continue;
            }
        };
        checked += 1;
        let want_notes: Vec<&str> = expected["notes"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let got_notes: Vec<&str> = res
            .notes
            .iter()
            .map(String::as_str)
            .filter(|n| !is_thin_note(n))
            .collect();
        // Network failures recorded as status 0 carry Python exception text; compare up to the cause.
        let cut = |n: &str| n.split("requests failed:").next().unwrap_or("").to_string();
        let want_cut: Vec<String> = want_notes.iter().map(|n| cut(n)).collect();
        let got_cut: Vec<String> = got_notes.iter().map(|n| cut(n)).collect();
        if want_cut != got_cut {
            failures.push(format!("{name}: notes {got_cut:?} != {want_cut:?}"));
        }
        if want_adapter == "html" || want_adapter == "html-paged" {
            if res.adapter != want_adapter {
                failures.push(format!("{name}: adapter {} != {want_adapter}", res.adapter));
            }
            if res.complete != expected["complete"].as_bool().unwrap_or(false) {
                failures.push(format!("{name}: complete {} differs", res.complete));
            }
            let want = expected["text"].as_str().unwrap_or("");
            dump(&format!("{name}.listing"), &res.text);
            if res.text != want {
                failures.push(format!("{name}: text {}", first_diff(&res.text, want)));
            }
        } else if res.jobs.is_none() {
            failures.push(format!("{name}: embedded board was not followed"));
        }
    }
    assert!(checked >= 20, "only {checked} fixtures ran");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
