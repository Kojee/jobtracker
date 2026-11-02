//! Scrape runtime. Package 2 (wave 1) fills this crate. Signatures below are contract; bodies are stubs.
//!
//! Ports: `scrapers/http.py` (client), `scrapers/text.py` (html→text, has_job_text, extract_job_text),
//! the generic parts of `scrapers/adapters.py` (fetch_html without the Playwright branch, pagination with
//! `{page}` / `{offset:N}` placeholders, Google-style multi-location URLs, detect_embedded_ats,
//! fetch_page_text). Filters and URL normalisation already live in `types`.

use types::http::{HttpClient, HttpResponse};
use types::scrape::FetchResult;
use types::Result;

/// reqwest-backed client: browser headers from `types::http`, 30 s timeout, retries 429/503 honouring
/// `Retry-After` else backing off 2, 4, 8, 16 s, gzip, redirects. Non-2xx after retries -> `Error::Http`.
pub struct ReqwestClient {
    inner: reqwest::blocking::Client,
}

impl ReqwestClient {
    pub fn new() -> Result<Self> {
        let inner = reqwest::blocking::Client::builder()
            .user_agent(types::http::USER_AGENT)
            .timeout(std::time::Duration::from_secs(types::http::TIMEOUT_SECS))
            .build()
            .map_err(|e| types::Error::Other(e.to_string()))?;
        Ok(Self { inner })
    }
}

impl HttpClient for ReqwestClient {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.get_with_headers(url, &[])
    }
    fn get_with_headers(&self, _url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse> {
        let _ = &self.inner;
        unimplemented!("package 2")
    }
    fn post_json(&self, url: &str, payload: &serde_json::Value) -> Result<HttpResponse> {
        self.post_json_with_headers(url, payload, &[])
    }
    fn post_json_with_headers(
        &self,
        _url: &str,
        _payload: &serde_json::Value,
        _headers: &[(&str, &str)],
    ) -> Result<HttpResponse> {
        unimplemented!("package 2")
    }
    fn post_form(&self, _url: &str, _fields: &[(&str, &str)], _headers: &[(&str, &str)]) -> Result<HttpResponse> {
        unimplemented!("package 2")
    }
}

/// Readable text with links as `[anchor](absolute url)`, block tags separated by newlines, scripts and
/// styles dropped, capped at `max_chars` (default 250 000). Mirrors `text.html_to_text`.
pub fn html_to_text(_html: &str, _base_url: &str, _max_chars: usize) -> String {
    unimplemented!("package 2")
}

pub const MAX_TEXT_CHARS: usize = 250_000;

/// Length of the visible text, used by the thin-page heuristic.
pub fn visible_text_length(_html: &str) -> usize {
    unimplemented!("package 2")
}

/// Whether text looks like a job description (at least `min_markers` of: responsibilit, qualification,
/// requirement, "what you'll", "about you", "you will", ...). Mirrors `text.has_job_text`.
pub fn has_job_text(_text: &str, _min_markers: usize) -> bool {
    unimplemented!("package 2")
}

/// Job description text from a posting page: JSON-LD JobPosting when present, else the main content
/// trimmed to the job text. Mirrors `text.extract_job_text`.
pub fn extract_job_text(_html: &str, _base_url: &str, _max_chars: usize) -> String {
    unimplemented!("package 2")
}

/// Generic page: GET, and keep the HTML + text rendering for the agent. The Playwright fallback is gone;
/// a page whose visible text is under `THIN_TEXT_CHARS` or never mentions jobs/careers gets a note so the
/// agent can mark it illegible or point the company at a better URL.
pub fn fetch_html(_http: &dyn HttpClient, _url: &str) -> Result<FetchResult> {
    unimplemented!("package 2")
}

pub const THIN_TEXT_CHARS: usize = 800;

/// Careers URL with `{page}` or `{offset:N}` placeholders: fetch pages until a page repeats or is empty, at
/// most `max_pages`, concatenating text into one snapshot and noting whether pagination ended.
pub fn fetch_paginated_html(_http: &dyn HttpClient, _url: &str, _max_pages: usize) -> Result<FetchResult> {
    unimplemented!("package 2")
}

/// If a generic careers page links or embeds exactly one ATS board (Ashby, Lever, Greenhouse, Workable),
/// return that board URL so the scan can switch to the structured adapter.
pub fn detect_embedded_ats(_html: &str) -> Option<String> {
    unimplemented!("package 2")
}

/// Google-style URLs listing several locations expand into one URL per location.
pub fn split_google_locations(_url: &str) -> Vec<String> {
    unimplemented!("package 2")
}

/// Entry point used by the scan: detect the adapter, run it (ATS) or fetch the generic page, follow an
/// embedded ATS board once, and return the result. `keep` is applied by adapters that page through large
/// listings. Mirrors `adapters.fetch_company_listing`.
pub fn fetch_company_listing(
    _http: &dyn HttpClient,
    _url: &str,
    _ctx: &types::scrape::FetchContext,
    _adapter_for: &dyn Fn(&str) -> Option<Box<dyn types::scrape::Adapter>>,
) -> Result<FetchResult> {
    unimplemented!("package 2")
}

/// Detail page of one posting as job text. Mirrors `adapters.fetch_page_text` minus Playwright.
pub fn fetch_page_text(_http: &dyn HttpClient, _url: &str) -> Result<String> {
    unimplemented!("package 2")
}
