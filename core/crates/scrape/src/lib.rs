//! Scrape runtime. Package 2 (wave 1).
//!
//! Ports: `scrapers/http.py` (client), `scrapers/text.py` (html→text, has_job_text, extract_job_text),
//! the generic parts of `scrapers/adapters.py` (fetch_html without the Playwright branch, pagination with
//! `{page}` / `{offset:N}` placeholders, Google-style multi-location URLs, detect_embedded_ats,
//! fetch_page_text). Filters and URL normalisation already live in `types`.

mod client;
mod fetch;
mod parse;
pub mod pyurl;
mod text;

use std::time::Duration;

use reqwest::header::CONTENT_TYPE;
use types::http::{HttpClient, HttpResponse};
use types::scrape::FetchResult;
use types::Result;

pub use fetch::{fetch_paginated_html_multi, page_url, ConfiguredAdapter, DEFAULT_MAX_PAGES, GOOGLE_MAX_LOCATIONS};
pub use text::{strip_html, BLOCK_TAGS, SKIP_TAGS};

/// reqwest-backed client: browser headers from `types::http`, 30 s timeout, retries 429/503 honouring
/// `Retry-After` else backing off 2, 4, 8, 16 s, gzip, redirects, cookie store. Non-2xx after retries ->
/// `Error::Http`.
pub struct ReqwestClient {
    inner: reqwest::blocking::Client,
    /// Unit of the 2, 4, 8, 16 backoff (one second; shortened in tests).
    backoff_unit: Duration,
}

impl ReqwestClient {
    pub fn new() -> Result<Self> {
        let inner = reqwest::blocking::Client::builder()
            .user_agent(types::http::USER_AGENT)
            .default_headers(client::browser_headers())
            .timeout(std::time::Duration::from_secs(types::http::TIMEOUT_SECS))
            .gzip(true)
            .deflate(true)
            .cookie_store(true)
            // Cloudflare fingerprints HTTP/2 clients; Python requests (HTTP/1.1) passed where h2 got 403.
            .http1_only()
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .map_err(|e| types::Error::Other(e.to_string()))?;
        Ok(Self {
            inner,
            backoff_unit: Duration::from_secs(1),
        })
    }

    #[cfg(test)]
    fn with_backoff_unit(mut self, unit: Duration) -> Self {
        self.backoff_unit = unit;
        self
    }
}

impl HttpClient for ReqwestClient {
    fn get(&self, url: &str) -> Result<HttpResponse> {
        self.get_with_headers(url, &[])
    }
    fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse> {
        let h = client::merge_headers(client::browser_headers(), headers, url)?;
        client::send_with_retry(url, self.backoff_unit, || self.inner.get(url).headers(h.clone()))
    }
    fn post_json(&self, url: &str, payload: &serde_json::Value) -> Result<HttpResponse> {
        self.post_json_with_headers(url, payload, &[])
    }
    fn post_json_with_headers(
        &self,
        url: &str,
        payload: &serde_json::Value,
        headers: &[(&str, &str)],
    ) -> Result<HttpResponse> {
        let base = client::merge_headers(
            client::browser_headers(),
            &[("content-type", "application/json"), ("accept", "application/json")],
            url,
        )?;
        let h = client::merge_headers(base, headers, url)?;
        let body = serde_json::to_vec(payload)?;
        client::send_with_retry(url, self.backoff_unit, || {
            self.inner.post(url).headers(h.clone()).body(body.clone())
        })
    }
    fn post_form(&self, url: &str, fields: &[(&str, &str)], headers: &[(&str, &str)]) -> Result<HttpResponse> {
        let base = client::merge_headers(
            client::browser_headers(),
            &[(CONTENT_TYPE.as_str(), "application/x-www-form-urlencoded")],
            url,
        )?;
        let h = client::merge_headers(base, headers, url)?;
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields.iter())
            .finish();
        client::send_with_retry(url, self.backoff_unit, || {
            self.inner.post(url).headers(h.clone()).body(body.clone())
        })
    }
}

/// Readable text with links as `[anchor](absolute url)`, block tags separated by newlines, scripts and
/// styles dropped, capped at `max_chars` (default 250 000). Mirrors `text.html_to_text`.
pub fn html_to_text(html: &str, base_url: &str, max_chars: usize) -> String {
    text::html_to_text(html, base_url, max_chars)
}

pub const MAX_TEXT_CHARS: usize = 250_000;

/// Length of the visible text, used by the thin-page heuristic.
pub fn visible_text_length(html: &str) -> usize {
    text::visible_text_length(html)
}

/// Whether text looks like a job description (at least `min_markers` of: responsibilit, qualification,
/// requirement, "what you'll", "about you", "you will", ...). Mirrors `text.has_job_text`.
pub fn has_job_text(text: &str, min_markers: usize) -> bool {
    text::has_job_text(text, min_markers)
}

/// Job description text from a posting page: JSON-LD JobPosting when present, else the main content
/// trimmed to the job text. Mirrors `text.extract_job_text`.
pub fn extract_job_text(html: &str, base_url: &str, max_chars: usize) -> String {
    text::extract_job_text(html, base_url, max_chars)
}

/// Generic page: GET, and keep the HTML + text rendering for the agent. The Playwright fallback is gone;
/// a page whose visible text is under `THIN_TEXT_CHARS` or never mentions jobs/careers gets a note so the
/// agent can mark it illegible or point the company at a better URL.
pub fn fetch_html(http: &dyn HttpClient, url: &str) -> Result<FetchResult> {
    fetch::fetch_html(http, url)
}

pub const THIN_TEXT_CHARS: usize = 800;

/// Careers URL with `{page}` or `{offset:N}` placeholders: fetch pages until a page repeats or is empty, at
/// most `max_pages`, concatenating text into one snapshot and noting whether pagination ended.
pub fn fetch_paginated_html(http: &dyn HttpClient, url: &str, max_pages: usize) -> Result<FetchResult> {
    fetch::fetch_paginated_html(http, url, max_pages)
}

/// If a generic careers page links or embeds exactly one ATS board (Ashby, Lever, Greenhouse, Workable),
/// return that board URL so the scan can switch to the structured adapter.
pub fn detect_embedded_ats(html: &str) -> Option<String> {
    fetch::detect_embedded_ats(html)
}

/// Google-style URLs listing several locations expand into one URL per location.
pub fn split_google_locations(url: &str) -> Vec<String> {
    fetch::split_google_locations(url)
}

/// Entry point used by the scan: detect the adapter, run it (ATS) or fetch the generic page, follow an
/// embedded ATS board once, and return the result. `keep` is applied by adapters that page through large
/// listings. Mirrors `adapters.fetch_company_listing`.
///
/// `adapter_for` is called with a careers URL and returns the adapter for it with its configuration bound
/// (wrap the registry's result in [`ConfiguredAdapter`]), or `None` for a generic page:
/// `|u| { let d = detect_adapter(u); adapter_for(&d.adapter).map(|a| ConfiguredAdapter::boxed(a, d.config)) }`.
/// The config passed to `Adapter::fetch` from here is only `{"url": <careers url>}`.
pub fn fetch_company_listing(
    http: &dyn HttpClient,
    url: &str,
    ctx: &types::scrape::FetchContext,
    adapter_for: &dyn Fn(&str) -> Option<Box<dyn types::scrape::Adapter>>,
) -> Result<FetchResult> {
    fetch::fetch_company_listing(http, url, ctx, adapter_for, true)
}

/// Detail page of one posting as job text. Mirrors `adapters.fetch_page_text` minus Playwright.
pub fn fetch_page_text(http: &dyn HttpClient, url: &str) -> Result<String> {
    fetch::fetch_page_text(http, url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Serves the canned responses in order, one per connection, and records each raw request.
    fn serve(responses: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        std::thread::spawn(move || {
            for resp in responses {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                // Read headers, then a Content-Length body if any.
                loop {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().to_string())
                            })
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                log.lock().expect("log").push(String::from_utf8_lossy(&buf).to_string());
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), seen)
    }

    fn response(status: &str, headers: &[&str], body: &str) -> String {
        let mut r = format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        for h in headers {
            r.push_str(h);
            r.push_str("\r\n");
        }
        r.push_str("\r\n");
        r.push_str(body);
        r
    }

    fn client() -> ReqwestClient {
        ReqwestClient::new()
            .expect("client")
            .with_backoff_unit(Duration::from_millis(1))
    }

    #[test]
    fn retries_503_and_429_then_succeeds() {
        let (base, seen) = serve(vec![
            response("503 Service Unavailable", &["Retry-After: 0"], ""),
            response("429 Too Many Requests", &[], ""),
            response("200 OK", &["Content-Type: text/html; charset=utf-8"], "<p>ok</p>"),
        ]);
        let r = client().get(&format!("{base}/jobs")).expect("eventually 200");
        assert_eq!(r.status, 200);
        assert_eq!(r.body, "<p>ok</p>");
        assert_eq!(r.content_type, "text/html; charset=utf-8");
        assert_eq!(r.url, format!("{base}/jobs"));
        let seen = seen.lock().expect("log");
        assert_eq!(seen.len(), 3);
        let first = seen[0].to_ascii_lowercase();
        assert!(first.contains(&format!("user-agent: {}", types::http::USER_AGENT.to_ascii_lowercase())));
        assert!(first.contains("accept-language: en-us,en;q=0.9"));
    }

    #[test]
    fn gives_up_after_four_retries() {
        let (base, seen) = serve((0..5).map(|_| response("503 Service Unavailable", &[], "")).collect());
        match client().get(&format!("{base}/x")) {
            Err(types::Error::Http { status, .. }) => assert_eq!(status, Some(503)),
            other => panic!("expected http error, got {other:?}"),
        }
        assert_eq!(seen.lock().expect("log").len(), 5);
    }

    #[test]
    fn other_errors_are_not_retried() {
        let (base, seen) = serve(vec![response("404 Not Found", &[], "nope")]);
        match client().get(&format!("{base}/x")) {
            Err(types::Error::Http { status, .. }) => assert_eq!(status, Some(404)),
            other => panic!("expected http error, got {other:?}"),
        }
        assert_eq!(seen.lock().expect("log").len(), 1);
    }

    #[test]
    fn follows_redirects_keeps_cookies_and_posts() {
        let (base, seen) = serve(vec![
            response("302 Found", &["Location: /final", "Set-Cookie: sid=abc; Path=/"], ""),
            response("200 OK", &["Content-Type: text/html"], "final"),
            response("200 OK", &["Content-Type: application/json"], "{\"ok\": true}"),
            response("200 OK", &["Content-Type: text/html"], "form"),
        ]);
        let c = client();
        let r = c.get(&format!("{base}/start")).expect("redirected");
        assert_eq!(r.url, format!("{base}/final"));
        let j = c
            .post_json_with_headers(
                &format!("{base}/api"),
                &serde_json::json!({"q": 1}),
                &[("X-Tenant", "acme")],
            )
            .expect("json");
        assert_eq!(j.json().expect("json body")["ok"], true);
        c.post_form(&format!("{base}/form"), &[("page", "2"), ("q", "a b")], &[])
            .expect("form");
        let seen = seen.lock().expect("log");
        let api = seen[2].to_ascii_lowercase();
        assert!(api.starts_with("post /api"));
        assert!(api.contains("content-type: application/json"));
        assert!(api.contains("accept: application/json"));
        assert!(api.contains("x-tenant: acme"));
        assert!(api.contains("cookie: sid=abc"));
        assert!(api.ends_with("{\"q\":1}"));
        let form = seen[3].to_ascii_lowercase();
        assert!(form.contains("content-type: application/x-www-form-urlencoded"));
        assert!(form.contains("cookie: sid=abc"));
        assert!(form.ends_with("page=2&q=a+b"));
    }
}
