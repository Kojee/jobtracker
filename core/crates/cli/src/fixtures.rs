//! `jobtracker check-fixtures`: replay every recorded fixture (`core/fixtures/<adapter>/<company>/`) through
//! `scrape::fetch_company_listing` with `adapters::resolve` and a `FixtureClient`, and compare the result with
//! `expected.json` (or expect a failure when the recording has `error.txt`). A table goes to stderr, a JSON
//! summary to stdout.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use types::filters::ScanFilters;
use types::fixtures::FixtureClient;
use types::scrape::{FetchContext, FetchResult};

pub struct Report {
    pub failed: usize,
    pub json: Value,
}

#[derive(Default)]
struct AdapterTally {
    passed: usize,
    failures: Vec<(String, String)>,
}

/// Fixture directories (those holding a `responses.json`) per adapter folder, sorted.
fn fixture_dirs(root: &Path, only: &[String]) -> anyhow::Result<BTreeMap<String, Vec<PathBuf>>> {
    let mut out = BTreeMap::new();
    let rd = std::fs::read_dir(root).map_err(|e| anyhow::anyhow!("reading {}: {e}", root.display()))?;
    for adapter_dir in rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let Some(name) = adapter_dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if !only.is_empty() && !only.contains(&name) {
            continue;
        }
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&adapter_dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.join("responses.json").is_file())
                    .collect()
            })
            .unwrap_or_default();
        if dirs.is_empty() {
            continue;
        }
        dirs.sort();
        out.insert(name, dirs);
    }
    Ok(out)
}

/// `expected.json` omits `html`/`text`, which `FetchResult` requires: fill them before deserialising.
fn expected(dir: &Path) -> anyhow::Result<FetchResult> {
    let raw = std::fs::read_to_string(dir.join("expected.json"))?;
    let mut v: Value = serde_json::from_str(&raw)?;
    if let Some(obj) = v.as_object_mut() {
        for key in ["html", "text"] {
            obj.entry(key).or_insert(Value::String(String::new()));
        }
    }
    Ok(serde_json::from_value(v)?)
}

fn filters(dir: &Path) -> ScanFilters {
    std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.get("filters").cloned())
        .and_then(|f| serde_json::from_value(f).ok())
        .unwrap_or_default()
}

fn compare(got: &FetchResult, want: &FetchResult) -> Vec<String> {
    let mut diffs = Vec::new();
    if got.adapter != want.adapter {
        diffs.push(format!("adapter {} != {}", got.adapter, want.adapter));
    }
    if want.jobs.is_some() && got.complete != want.complete {
        diffs.push(format!("complete {} != {}", got.complete, want.complete));
    }
    let (g, w) = (got.jobs.as_deref().unwrap_or(&[]), want.jobs.as_deref().unwrap_or(&[]));
    if g.len() != w.len() {
        diffs.push(format!("{} jobs != {}", g.len(), w.len()));
    }
    for (a, b) in g.iter().zip(w) {
        if a.url != b.url || a.title != b.title {
            diffs.push(format!("job {:?} <{}> != {:?} <{}>", a.title, a.url, b.title, b.url));
            break;
        }
    }
    diffs
}

/// One fixture: `Ok(())` when it matches, else the reason.
fn check_one(dir: &Path) -> Result<(), String> {
    let client = FixtureClient::open(dir).map_err(|e| format!("fixture: {e}"))?;
    let meta = client.meta().map_err(|e| format!("meta.json: {e}"))?;
    let ctx = FetchContext { filters: filters(dir) };
    let result = scrape::fetch_company_listing(&client, &meta.careers_url, &ctx, &adapters::resolve);
    if dir.join("error.txt").is_file() && !dir.join("expected.json").is_file() {
        return match result {
            Err(_) => Ok(()),
            Ok(r) => Err(format!("expected an error, got {} jobs", r.jobs.map_or(0, |j| j.len()))),
        };
    }
    let want = expected(dir).map_err(|e| format!("expected.json: {e}"))?;
    let got = result.map_err(|e| e.to_string())?;
    let diffs = compare(&got, &want);
    if diffs.is_empty() {
        Ok(())
    } else {
        Err(diffs.join("; "))
    }
}

pub fn check(root: &Path, only: &[String]) -> anyhow::Result<Report> {
    let mut tallies: BTreeMap<String, AdapterTally> = BTreeMap::new();
    for (adapter, dirs) in fixture_dirs(root, only)? {
        let tally = tallies.entry(adapter.clone()).or_default();
        for dir in dirs {
            let company = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match check_one(&dir) {
                Ok(()) => tally.passed += 1,
                Err(reason) => {
                    eprintln!("FAIL {adapter}/{company}: {reason}");
                    tally.failures.push((company, reason));
                }
            }
        }
    }

    eprintln!("\n{:<18} {:>6} {:>6}", "adapter", "pass", "fail");
    let mut failed = 0;
    let mut passed = 0;
    let mut by_adapter = serde_json::Map::new();
    for (adapter, t) in &tallies {
        eprintln!("{:<18} {:>6} {:>6}", adapter, t.passed, t.failures.len());
        failed += t.failures.len();
        passed += t.passed;
        by_adapter.insert(
            adapter.clone(),
            json!({
                "passed": t.passed,
                "failed": t.failures.len(),
                "failures": t.failures.iter().map(|(c, r)| json!({"fixture": c, "reason": r})).collect::<Vec<_>>(),
            }),
        );
    }
    eprintln!("{:<18} {:>6} {:>6}", "total", passed, failed);
    Ok(Report {
        failed,
        json: json!({"passed": passed, "failed": failed, "adapters": by_adapter}),
    })
}
