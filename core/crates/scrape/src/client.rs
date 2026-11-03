//! Port of `scrapers/http.py`: browser-like headers, 30 s timeout, retries on 429/503.

use std::time::Duration;

use reqwest::blocking::{RequestBuilder, Response};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, RETRY_AFTER};
use types::http::HttpResponse;
use types::{Error, Result};

/// Longest `Retry-After` honoured, in seconds.
pub const MAX_RETRY_AFTER_SECS: u64 = 60;

pub(crate) fn browser_headers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(ACCEPT, HeaderValue::from_static(types::http::ACCEPT));
    h.insert(ACCEPT_LANGUAGE, HeaderValue::from_static(types::http::ACCEPT_LANGUAGE));
    h
}

/// Headers for one request: `base` overridden by the caller's extra headers (later wins, no duplicates).
pub(crate) fn merge_headers(base: HeaderMap, extra: &[(&str, &str)], url: &str) -> Result<HeaderMap> {
    let mut h = base;
    for (k, v) in extra {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| Error::Invalid(format!("header name {k:?} for {url}: {e}")))?;
        let value = HeaderValue::from_str(v).map_err(|e| Error::Invalid(format!("header {k} for {url}: {e}")))?;
        h.insert(name, value);
    }
    Ok(h)
}

/// How long to wait before retry number `attempt` (0-based): `Retry-After` seconds when it is all digits
/// (capped at 60), else 2, 4, 8, 16 `unit`s.
pub(crate) fn retry_wait(retry_after: Option<&str>, attempt: u32, unit: Duration) -> Duration {
    match retry_after {
        Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
            let secs = v
                .parse::<u64>()
                .unwrap_or(MAX_RETRY_AFTER_SECS)
                .min(MAX_RETRY_AFTER_SECS);
            Duration::from_secs(secs)
        }
        _ => unit * 2u32.saturating_pow(attempt + 1),
    }
}

/// Sends the request built by `build`, retrying 429/503 up to `types::http::RETRIES` times.
pub(crate) fn send_with_retry(url: &str, unit: Duration, build: impl Fn() -> RequestBuilder) -> Result<HttpResponse> {
    let mut attempt = 0;
    loop {
        let resp = build().send().map_err(|e| Error::Http {
            url: url.to_string(),
            status: e.status().map(|s| s.as_u16()),
            message: error_chain(&e),
        })?;
        let status = resp.status().as_u16();
        if (status == 429 || status == 503) && attempt < types::http::RETRIES {
            let retry_after = resp
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .map(str::trim);
            let wait = retry_wait(retry_after, attempt, unit);
            drop(resp);
            std::thread::sleep(wait);
            attempt += 1;
            continue;
        }
        return into_response(url, resp);
    }
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut msg = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }
    msg
}

fn into_response(url: &str, resp: Response) -> Result<HttpResponse> {
    let status = resp.status();
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !status.is_success() {
        return Err(Error::Http {
            url: final_url,
            status: Some(status.as_u16()),
            message: format!(
                "{} {} for url: {url}",
                status.as_u16(),
                status.canonical_reason().unwrap_or("error")
            ),
        });
    }
    let body = resp.text().map_err(|e| Error::Http {
        url: final_url.clone(),
        status: Some(status.as_u16()),
        message: format!("reading body: {}", error_chain(&e)),
    })?;
    Ok(HttpResponse {
        url: final_url,
        status: status.as_u16(),
        content_type,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_wait_honours_retry_after_and_backs_off() {
        let s = Duration::from_secs(1);
        assert_eq!(retry_wait(Some("5"), 0, s), Duration::from_secs(5));
        assert_eq!(retry_wait(Some("600"), 0, s), Duration::from_secs(60));
        assert_eq!(
            retry_wait(Some("Wed, 21 Oct 2015 07:28:00 GMT"), 0, s),
            Duration::from_secs(2)
        );
        assert_eq!(retry_wait(None, 0, s), Duration::from_secs(2));
        assert_eq!(retry_wait(None, 3, s), Duration::from_secs(16));
    }
}
