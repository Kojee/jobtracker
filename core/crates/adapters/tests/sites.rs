//! Package 5 site adapters replayed against `core/fixtures/<adapter>/*`.

use std::path::Path;

use serde_json::Value;
use types::filters::ScanFilters;
use types::fixtures::{fixture_dirs, FixtureClient};
use types::scrape::{Adapter, FetchContext, FetchResult};

fn check_dir(adapter: &dyn Adapter, dir: &Path) {
    let name = dir.display();
    let client = FixtureClient::open(dir).unwrap();
    let meta = client.meta().unwrap();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
    let filters: ScanFilters = raw
        .get("filters")
        .map(|f| serde_json::from_value(f.clone()).unwrap())
        .unwrap_or_default();
    let expected = expected(dir);
    let got = adapter
        .fetch(&client, &meta.config, &FetchContext { filters })
        .unwrap_or_else(|e| panic!("{name}: {e}"));

    assert_eq!(got.adapter, expected.adapter, "{name}: adapter");
    assert_eq!(got.complete, expected.complete, "{name}: complete");
    assert_eq!(
        got.notes.is_empty(),
        expected.notes.is_empty(),
        "{name}: notes {:?}",
        got.notes
    );
    let got_jobs = got.jobs.unwrap_or_default();
    let exp_jobs = expected.jobs.unwrap_or_default();
    for (i, (g, e)) in got_jobs.iter().zip(&exp_jobs).enumerate() {
        assert_eq!(g.title, e.title, "{name}: job {i} title");
        assert_eq!(g.url, e.url, "{name}: job {i} url");
        assert_eq!(g.location, e.location, "{name}: job {i} location");
        assert_eq!(g.external_id, e.external_id, "{name}: job {i} external_id");
        assert_eq!(g.description, e.description, "{name}: job {i} description");
        assert_eq!(g.salary, e.salary, "{name}: job {i} salary");
        assert_eq!(g.posted_at, e.posted_at, "{name}: job {i} posted_at");
    }
    assert_eq!(got_jobs.len(), exp_jobs.len(), "{name}: job count");
    assert!(
        client.unconsumed().is_empty(),
        "{name}: unconsumed {:?}",
        client.unconsumed()
    );
}

/// `FixtureClient::expected()` fails on these files: `FetchResult` requires `html`/`text`, which the recorder
/// omits for ATS adapters. Fill them in before deserialising (reported as a contract problem).
fn expected(dir: &Path) -> FetchResult {
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("expected.json")).unwrap()).unwrap();
    let obj = v.as_object_mut().unwrap();
    for key in ["html", "text"] {
        obj.entry(key).or_insert_with(|| Value::String(String::new()));
    }
    serde_json::from_value(v).unwrap()
}

/// Runs every fixture directory of an adapter and returns how many passed (all must).
fn check(adapter: &dyn Adapter, expected_dirs: usize) {
    let dirs = fixture_dirs(adapter.name());
    assert!(
        dirs.len() >= expected_dirs,
        "{}: found {} fixture dirs",
        adapter.name(),
        dirs.len()
    );
    for dir in &dirs {
        check_dir(adapter, dir);
    }
    eprintln!("{}: {} fixture(s) passed", adapter.name(), dirs.len());
}

#[test]
fn reply() {
    types::skip_without_fixtures!();
    check(&adapters::reply::Reply, 1);
}

#[test]
fn generali() {
    types::skip_without_fixtures!();
    check(&adapters::generali::Generali, 1);
}

#[test]
fn allibo() {
    types::skip_without_fixtures!();
    check(&adapters::allibo::Allibo, 1);
}

#[test]
fn intervieweb() {
    types::skip_without_fixtures!();
    check(&adapters::intervieweb::Intervieweb, 2);
}

#[test]
fn bendingspoons() {
    types::skip_without_fixtures!();
    check(&adapters::bendingspoons::BendingSpoons, 1);
}

#[test]
fn sf_unify() {
    types::skip_without_fixtures!();
    check(&adapters::sf_unify::SfUnify, 1);
}
