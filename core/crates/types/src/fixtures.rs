//! Replay recorded HTTP fixtures through `HttpClient` so adapter tests run offline.
//!
//! Layout, produced by `tools/record_fixtures.py` from the Django app:
//! ```text
//! core/fixtures/<adapter>/<company-slug>/
//!   meta.json        {"company", "careers_url", "adapter", "config": {...}, "recorded_at"}
//!   responses.json   [{"method", "url", "status", "content_type", "body": "001.json", "payload": {...}?}]
//!   001.json | 001.html ...   response bodies
//!   expected.json    the FetchResult the Python adapter produced (jobs, complete, notes; html/text omitted)
//! ```
//! `payload` is present on POST entries and must match the request body for the entry to be served.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Deserialize;
use serde_json::Value;

use crate::http::{HttpClient, HttpResponse};
use crate::scrape::{AdapterConfig, FetchResult};
use crate::{Error, Result};

#[derive(Debug, Deserialize)]
pub struct FixtureMeta {
    pub company: String,
    pub careers_url: String,
    pub adapter: String,
    #[serde(default)]
    pub config: AdapterConfig,
    /// The user's scan filters at recording time; adapters that search by keyword depend on them.
    #[serde(default)]
    pub filters: crate::filters::ScanFilters,
    #[serde(default)]
    pub recorded_at: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Recorded {
    method: String,
    url: String,
    status: u16,
    #[serde(default)]
    content_type: String,
    body: String,
    #[serde(default)]
    payload: Option<Value>,
    #[serde(default)]
    error: Option<String>,
}

/// Serves recorded responses. Each recorded entry is served at most once in order, so an adapter that
/// requests the same URL twice (pagination with identical URLs and different payloads) still works.
pub struct FixtureClient {
    dir: PathBuf,
    entries: Mutex<Vec<Option<Recorded>>>,
}

impl FixtureClient {
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        let raw = std::fs::read_to_string(dir.join("responses.json"))?;
        let entries: Vec<Recorded> = serde_json::from_str(&raw)?;
        Ok(Self {
            dir,
            entries: Mutex::new(entries.into_iter().map(Some).collect()),
        })
    }

    pub fn meta(&self) -> Result<FixtureMeta> {
        Ok(serde_json::from_str(&std::fs::read_to_string(
            self.dir.join("meta.json"),
        )?)?)
    }

    pub fn expected(&self) -> Result<FetchResult> {
        Ok(serde_json::from_str(&std::fs::read_to_string(
            self.dir.join("expected.json"),
        )?)?)
    }

    /// Recorded requests not consumed by the test, for asserting an adapter made every call it used to.
    pub fn unconsumed(&self) -> Vec<String> {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .flatten()
            .map(|e| format!("{} {}", e.method, e.url))
            .collect()
    }

    fn serve(&self, method: &str, url: &str, payload: Option<&Value>) -> Result<HttpResponse> {
        let mut entries = self.entries.lock().unwrap();
        let idx = entries.iter().position(|e| {
            e.as_ref().is_some_and(|e| {
                e.method.eq_ignore_ascii_case(method)
                    && e.url == url
                    && (payload.is_none() || e.payload.as_ref() == payload)
            })
        });
        let Some(idx) = idx else {
            return Err(Error::Http {
                url: url.to_string(),
                status: None,
                message: format!("no fixture for {method} {url}"),
            });
        };
        let e = entries[idx].take().unwrap();
        // The real client retries 429/503 internally: skip a recorded retry status when a later entry for the
        // same request exists, so adapters see what they would see live.
        if matches!(e.status, 429 | 503) {
            let again = entries.iter().any(|x| {
                x.as_ref().is_some_and(|x| {
                    x.method.eq_ignore_ascii_case(method)
                        && x.url == url
                        && (payload.is_none() || x.payload.as_ref() == payload)
                })
            });
            if again {
                drop(entries);
                return self.serve(method, url, payload);
            }
        }
        drop(entries);
        if e.status == 0 {
            // Recorded as a transport failure (timeout, reset): no body file exists.
            return Err(Error::Http {
                url: e.url,
                status: None,
                message: e.error.unwrap_or_else(|| "recorded transport error".into()),
            });
        }
        if !(200..300).contains(&e.status) {
            return Err(Error::Http {
                url: e.url,
                status: Some(e.status),
                message: format!("recorded status {}", e.status),
            });
        }
        let body = std::fs::read_to_string(self.dir.join(&e.body))?;
        Ok(HttpResponse {
            url: e.url,
            status: e.status,
            content_type: e.content_type,
            body,
        })
    }
}

impl HttpClient for FixtureClient {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.serve("GET", url, None)
    }
    fn get_with_headers(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse> {
        self.serve("GET", url, None)
    }
    fn post_json(&self, url: &str, payload: &Value) -> Result<HttpResponse> {
        self.serve("POST", url, Some(payload))
    }
    fn post_json_with_headers(&self, url: &str, payload: &Value, _headers: &[(&str, &str)]) -> Result<HttpResponse> {
        self.serve("POST", url, Some(payload))
    }
    fn post_form(&self, url: &str, fields: &[(&str, &str)], _headers: &[(&str, &str)]) -> Result<HttpResponse> {
        let payload = Value::Object(
            fields
                .iter()
                .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
                .collect(),
        );
        self.serve("POST", url, Some(&payload))
    }
}

/// Every fixture directory under `core/fixtures/<adapter>/`.
pub fn fixture_dirs(adapter: &str) -> Vec<PathBuf> {
    let root = fixtures_root().join(adapter);
    let Ok(rd) = std::fs::read_dir(&root) else {
        return vec![];
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("responses.json").exists())
        .collect();
    dirs.sort();
    dirs
}

/// Whether the recorded fixtures are on this machine. They are copies of real companies' careers pages, so they are
/// not in the repository (`core/fixtures/` is git-ignored): CI runs without them, and the tests that replay them
/// skip. Record them again with `tools/record_fixtures.py`.
pub fn recorded() -> bool {
    fixtures_root().is_dir()
}

/// Return from the calling test when `core/fixtures/` is missing, saying so.
#[macro_export]
macro_rules! skip_without_fixtures {
    () => {
        if !$crate::fixtures::recorded() {
            eprintln!("skipped: the recorded fixtures (core/fixtures/) are not on this machine");
            return;
        }
    };
}

pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// In-memory client for unit tests that do not need recorded files.
#[derive(Default)]
pub struct StaticClient {
    pub responses: HashMap<String, String>,
}

impl StaticClient {
    pub fn with(mut self, url: &str, body: &str) -> Self {
        self.responses.insert(url.to_string(), body.to_string());
        self
    }
    fn lookup(&self, url: &str) -> Result<HttpResponse> {
        self.responses
            .get(url)
            .map(|b| HttpResponse {
                url: url.to_string(),
                status: 200,
                content_type: String::new(),
                body: b.clone(),
            })
            .ok_or_else(|| Error::Http {
                url: url.to_string(),
                status: None,
                message: "no static response".into(),
            })
    }
}

impl HttpClient for StaticClient {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.lookup(url)
    }
    fn get_with_headers(&self, url: &str, _: &[(&str, &str)]) -> Result<HttpResponse> {
        self.lookup(url)
    }
    fn post_json(&self, url: &str, _: &Value) -> Result<HttpResponse> {
        self.lookup(url)
    }
    fn post_json_with_headers(&self, url: &str, _: &Value, _: &[(&str, &str)]) -> Result<HttpResponse> {
        self.lookup(url)
    }
    fn post_form(&self, url: &str, _: &[(&str, &str)], _: &[(&str, &str)]) -> Result<HttpResponse> {
        self.lookup(url)
    }
}
