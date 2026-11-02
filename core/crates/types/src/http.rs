//! The HTTP abstraction every adapter is written against. The real client (reqwest, retries on 429/503,
//! browser-like headers) lives in `crates/scrape`; tests replay recorded fixtures through the same trait.

use serde_json::Value;

use crate::Result;

/// Browser-like identity used for every request. Mirrors `scrapers/http.py`.
pub const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) \
                              Chrome/130.0.0.0 Safari/537.36";
pub const ACCEPT: &str = "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8";
pub const ACCEPT_LANGUAGE: &str = "en-US,en;q=0.9";
pub const TIMEOUT_SECS: u64 = 30;
pub const RETRIES: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub url: String,
    pub status: u16,
    pub content_type: String,
    pub body: String,
}

impl HttpResponse {
    pub fn json(&self) -> Result<Value> {
        serde_json::from_str(&self.body).map_err(|e| crate::Error::Parse {
            adapter: String::new(),
            message: format!("{}: {e}", self.url),
        })
    }
}

/// Synchronous on purpose: adapters are plain code, the server wraps calls in `spawn_blocking`.
/// Implementations retry 429/503 and return `Error::Http` for other non-2xx statuses, so adapters never see
/// an error status in a successful response.
pub trait HttpClient: Send + Sync {
    fn get(&self, url: &str) -> Result<HttpResponse>;

    /// GET with extra headers (some ATS APIs need `Accept: application/json` or a tenant header).
    fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse>;

    fn post_json(&self, url: &str, payload: &Value) -> Result<HttpResponse>;

    /// POST with extra headers (Workday wants a CSRF-ish header on some tenants).
    fn post_json_with_headers(&self, url: &str, payload: &Value, headers: &[(&str, &str)]) -> Result<HttpResponse>;

    /// `application/x-www-form-urlencoded` POST (Intervieweb's AJAX pager). Implementations keep a cookie
    /// store for the life of the client, so a GET followed by a POST shares the session.
    fn post_form(&self, url: &str, fields: &[(&str, &str)], headers: &[(&str, &str)]) -> Result<HttpResponse>;
}
