//! Generic page fetching from `scrapers/adapters.py`: plain pages, `{page}`/`{offset:N}` pagination, Google
//! multi-location searches, embedded ATS boards and the scan entry point. No Playwright: thin pages are kept
//! and annotated instead.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult};
use types::{Error, Result};

use crate::pyurl::{parse_qsl, urlencode_plus, urlencode_quote, urlsplit, urlunsplit};
use crate::text::{extract_job_text, html_to_text, visible_text_length};
use crate::{MAX_TEXT_CHARS, THIN_TEXT_CHARS};

static ATS_LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)https?://(?:jobs\.ashbyhq\.com|jobs(?:\.eu)?\.lever\.co|(?:job-)?boards(?:\.eu)?\.greenhouse\.io|apply\.workable\.com)/([A-Za-z0-9_-]+)",
    )
    .expect("static regex")
});
static OFFSET_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{offset:(\d+)\}").expect("static regex"));
static TEXT_LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\((https?://[^)\s]+)\)").expect("static regex"));
static GOOGLE_JOB_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(jobs/results/\d+)").expect("static regex"));

/// Google Careers returns "0 jobs matched" when a search has more location filters than this.
pub const GOOGLE_MAX_LOCATIONS: usize = 5;
pub const DEFAULT_MAX_PAGES: usize = 15;

/// The message of an error without the variant prefix, for notes (`requests failed: ...`).
pub(crate) fn err_message(e: &Error) -> String {
    match e {
        Error::Http { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

pub fn fetch_html(http: &dyn HttpClient, url: &str) -> Result<FetchResult> {
    let resp = http.get(url).map_err(|e| {
        let status = match &e {
            Error::Http { status, .. } => *status,
            _ => None,
        };
        Error::Http {
            url: url.to_string(),
            status,
            message: format!("requests failed: {}", err_message(&e)),
        }
    })?;
    let html = resp.body;
    if html.is_empty() {
        return Err(Error::Http {
            url: url.to_string(),
            status: Some(resp.status),
            message: "empty response".into(),
        });
    }
    let mut notes = Vec::new();
    let visible = visible_text_length(&html);
    let lower = html.to_lowercase();
    if visible < THIN_TEXT_CHARS || (!lower.contains("job") && !lower.contains("career")) {
        notes.push(format!(
            "thin page ({visible} chars): likely client-rendered; needs a better URL or an extension capture"
        ));
    }
    let text = html_to_text(&html, url, MAX_TEXT_CHARS);
    let mut res = FetchResult::page("html", html, text);
    res.notes = notes;
    Ok(res)
}

pub fn detect_embedded_ats(html: &str) -> Option<String> {
    let mut boards: HashMap<String, String> = HashMap::new();
    for m in ATS_LINK_RE.find_iter(html) {
        let board = m.as_str().trim_end_matches('/').to_string();
        boards.insert(board.to_lowercase(), board);
    }
    if boards.len() == 1 {
        return boards.into_values().next();
    }
    None
}

/// `_strip_params`: drop query parameters whose value is one of `values` (the page number echoed into nav
/// links), re-encoding the rest like `urlencode`.
pub(crate) fn strip_params(url: &str, values: &HashSet<String>) -> String {
    let Some(mut parts) = urlsplit(url, "") else {
        return url.to_string();
    };
    let query: Vec<(String, String)> = parse_qsl(&parts.query)
        .into_iter()
        .filter(|(_, v)| !values.contains(v))
        .collect();
    parts.query = urlencode_plus(&query);
    urlunsplit(&parts)
}

/// Page `n` (1-based) of a URL with `{page}` and/or `{offset:N}` placeholders.
pub fn page_url(url: &str, n: usize) -> String {
    let with_page = url.replace("{page}", &n.to_string());
    OFFSET_RE
        .replace_all(&with_page, |c: &regex::Captures| {
            let step: usize = c[1].parse().unwrap_or(0);
            (n - 1).saturating_mul(step).to_string()
        })
        .into_owned()
}

pub fn fetch_paginated_html(http: &dyn HttpClient, url: &str, max_pages: usize) -> Result<FetchResult> {
    let mut texts: Vec<String> = Vec::new();
    let mut html_parts: Vec<String> = Vec::new();
    let mut seen_links: HashSet<String> = HashSet::new();
    let mut notes: Vec<String> = Vec::new();
    let mut complete = false;
    let offset_step: Option<usize> = OFFSET_RE.captures(url).map(|c| c[1].parse().unwrap_or(0));
    for n in 1..=max_pages {
        let page = page_url(url, n);
        let res = match fetch_html(http, &page) {
            Ok(r) => r,
            Err(e) => {
                notes.push(format!("page {n} failed: {}", err_message(&e)));
                complete = n > 1;
                break;
            }
        };
        let paging_values: HashSet<String> = [
            n.to_string(),
            offset_step.map_or(n.to_string(), |step| ((n - 1).saturating_mul(step)).to_string()),
        ]
        .into_iter()
        .collect();
        let mut links: HashSet<String> = TEXT_LINK_RE
            .captures_iter(&res.text)
            .map(|c| strip_params(c[1].split('#').next().unwrap_or(""), &paging_values))
            .collect();
        links.extend(GOOGLE_JOB_RE.captures_iter(&res.text).map(|c| c[1].to_string()));
        let new_links = links.difference(&seen_links).count();
        if n > 1 && new_links < 3 {
            complete = true;
            break;
        }
        seen_links.extend(links);
        texts.push(format!("\n\n===== PAGE {n} ({page}) =====\n\n{}", res.text));
        html_parts.push(res.html);
    }
    notes.push(format!(
        "fetched {} pages{}",
        texts.len(),
        if complete {
            String::new()
        } else {
            format!(" (stopped at max {max_pages})")
        }
    ));
    Ok(FetchResult {
        adapter: "html-paged".into(),
        jobs: None,
        html: html_parts.join("\n<!-- page break -->\n"),
        text: texts.concat(),
        complete,
        notes,
    })
}

pub fn split_google_locations(url: &str) -> Vec<String> {
    if !url.contains("google.com/about/careers") {
        return vec![url.to_string()];
    }
    let Some(parts) = urlsplit(url, "") else {
        return vec![url.to_string()];
    };
    let params = parse_qsl(&parts.query);
    let locs: Vec<&String> = params.iter().filter(|(k, _)| k == "location").map(|(_, v)| v).collect();
    if locs.len() <= GOOGLE_MAX_LOCATIONS {
        return vec![url.to_string()];
    }
    let rest: Vec<(String, String)> = params.iter().filter(|(k, _)| k != "location").cloned().collect();
    locs.chunks(GOOGLE_MAX_LOCATIONS)
        .map(|chunk| {
            let mut q = rest.clone();
            q.extend(chunk.iter().map(|v| ("location".to_string(), (*v).clone())));
            let mut p = parts.clone();
            p.query = urlencode_quote(&q, "{}");
            urlunsplit(&p)
        })
        .collect()
}

/// Several paginated searches merged into one snapshot, complete only if every search reached its last page.
pub fn fetch_paginated_html_multi(http: &dyn HttpClient, urls: &[String]) -> Result<FetchResult> {
    let results = urls
        .iter()
        .map(|u| fetch_paginated_html(http, u, DEFAULT_MAX_PAGES))
        .collect::<Result<Vec<_>>>()?;
    Ok(FetchResult {
        adapter: "html-paged".into(),
        jobs: None,
        html: results
            .iter()
            .map(|r| r.html.as_str())
            .collect::<Vec<_>>()
            .join("\n<!-- search break -->\n"),
        text: results.iter().map(|r| r.text.as_str()).collect(),
        complete: results.iter().all(|r| r.complete),
        notes: results
            .iter()
            .enumerate()
            .map(|(i, r)| format!("search {}/{}: {}", i + 1, urls.len(), r.notes.join("; ")))
            .collect(),
    })
}

pub fn fetch_company_listing(
    http: &dyn HttpClient,
    url: &str,
    ctx: &FetchContext,
    adapter_for: &dyn Fn(&str) -> Option<Box<dyn Adapter>>,
    follow_embedded: bool,
) -> Result<FetchResult> {
    if url.contains("{page}") || url.contains("{offset:") {
        let urls = split_google_locations(url);
        if urls.len() > 1 {
            return fetch_paginated_html_multi(http, &urls);
        }
        return fetch_paginated_html(http, url, DEFAULT_MAX_PAGES);
    }
    let Some(adapter) = adapter_for(url) else {
        let mut res = fetch_html(http, url)?;
        if follow_embedded {
            if let Some(board) = detect_embedded_ats(&res.html) {
                match fetch_company_listing(http, &board, ctx, adapter_for, false) {
                    Ok(mut sub) if sub.jobs.is_some() => {
                        sub.notes
                            .insert(0, format!("page links to ATS board {board}; fetched it directly"));
                        return Ok(sub);
                    }
                    Ok(_) => {}
                    Err(e) => res
                        .notes
                        .push(format!("embedded board {board} failed: {}", err_message(&e))),
                }
            }
        }
        return Ok(res);
    };
    let cfg = AdapterConfig::new().with("url", url);
    match adapter.fetch(http, &cfg, ctx) {
        Ok(r) => Ok(r),
        Err(e) => {
            let mut res = fetch_html(http, url)?;
            res.notes.insert(
                0,
                format!("{} API failed ({}); fell back to HTML", adapter.name(), err_message(&e)),
            );
            Ok(res)
        }
    }
}

pub fn fetch_page_text(http: &dyn HttpClient, url: &str) -> Result<String> {
    let html = match http.get(url) {
        Ok(r) => r.body,
        Err(_) => String::new(),
    };
    let text = if html.is_empty() {
        String::new()
    } else {
        extract_job_text(&html, url, 30_000)
    };
    if text.is_empty() {
        return Err(Error::Http {
            url: url.to_string(),
            status: None,
            message: "no content".into(),
        });
    }
    Ok(text)
}

/// An adapter with its configuration bound, so a `fetch_company_listing` callback can hand back what
/// `detect_adapter` found for the URL: `Box::new(ConfiguredAdapter::new(adapter_for(&d.adapter)?, d.config))`.
/// `fetch` ignores the config it is passed and uses the bound one.
pub struct ConfiguredAdapter {
    inner: Box<dyn Adapter>,
    config: AdapterConfig,
}

impl ConfiguredAdapter {
    pub fn new(inner: Box<dyn Adapter>, config: AdapterConfig) -> Self {
        Self { inner, config }
    }

    pub fn boxed(inner: Box<dyn Adapter>, config: AdapterConfig) -> Box<dyn Adapter> {
        Box::new(Self::new(inner, config))
    }
}

impl Adapter for ConfiguredAdapter {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn fetch(&self, http: &dyn HttpClient, _cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        self.inner.fetch(http, &self.config, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::fixtures::StaticClient;

    #[test]
    fn page_urls_fill_placeholders() {
        assert_eq!(
            page_url("https://x.com/jobs?page={page}", 3),
            "https://x.com/jobs?page=3"
        );
        assert_eq!(
            page_url("https://x.com/s?startrow={offset:25}", 1),
            "https://x.com/s?startrow=0"
        );
        assert_eq!(
            page_url("https://x.com/s?startrow={offset:25}", 3),
            "https://x.com/s?startrow=50"
        );
        assert_eq!(
            page_url("https://x.com/{page}/s?o={offset:10}", 2),
            "https://x.com/2/s?o=10"
        );
    }

    #[test]
    fn strip_params_drops_page_echoes_only() {
        let values: HashSet<String> = ["2".to_string()].into_iter().collect();
        assert_eq!(
            strip_params("https://x.com/jobs?page=2&JobID=123&q=a b", &values),
            "https://x.com/jobs?JobID=123&q=a+b"
        );
        assert_eq!(strip_params("https://x.com/jobs?page=2", &values), "https://x.com/jobs");
    }

    #[test]
    fn embedded_ats_needs_exactly_one_board() {
        let one = r#"<a href="https://jobs.lever.co/acme/123">A</a> <a href="https://jobs.lever.co/acme/">all</a>
                     <iframe src="https://JOBS.LEVER.CO/acme"></iframe>"#;
        assert_eq!(detect_embedded_ats(one).as_deref(), Some("https://JOBS.LEVER.CO/acme"));
        assert_eq!(
            detect_embedded_ats(r#"<a href="https://job-boards.eu.greenhouse.io/acme">x</a>"#).as_deref(),
            Some("https://job-boards.eu.greenhouse.io/acme")
        );
        let two = r#"https://jobs.ashbyhq.com/acme https://apply.workable.com/other/"#;
        assert_eq!(detect_embedded_ats(two), None);
        assert_eq!(detect_embedded_ats("<p>no boards</p>"), None);
    }

    #[test]
    fn google_locations_split_in_fives() {
        let locs: Vec<String> = (1..=7).map(|i| format!("location=City%20{i}")).collect();
        let url = format!(
            "https://www.google.com/about/careers/applications/jobs/results?q=software%20engineer&{}&page={{page}}",
            locs.join("&")
        );
        let urls = split_google_locations(&url);
        assert_eq!(urls.len(), 2);
        assert_eq!(
            urls[0],
            "https://www.google.com/about/careers/applications/jobs/results?q=software%20engineer&page={page}&location=City%201&location=City%202&location=City%203&location=City%204&location=City%205"
        );
        assert!(urls[1].ends_with("&page={page}&location=City%206&location=City%207"));
        let few = "https://www.google.com/about/careers/applications/jobs/results?location=A&page={page}";
        assert_eq!(split_google_locations(few), vec![few.to_string()]);
        let other = "https://jobs.example.com/?location=a&location=b&location=c&location=d&location=e&location=f";
        assert_eq!(split_google_locations(other), vec![other.to_string()]);
    }

    fn listing(ids: std::ops::Range<u32>) -> String {
        let links: String = ids
            .map(|i| format!(r#"<li><a href="/job/{i}">Job {i}</a></li>"#))
            .collect();
        format!(
            "<html><body><h1>Careers</h1><p>{}</p><ul>{links}</ul><a href=\"?page=2\">next</a></body></html>",
            "Open jobs at Acme. ".repeat(50)
        )
    }

    #[test]
    fn pagination_stops_when_a_page_adds_nothing_new() {
        let http = StaticClient::default()
            .with("https://x.com/jobs?page=1", &listing(0..10))
            .with("https://x.com/jobs?page=2", &listing(10..20))
            .with("https://x.com/jobs?page=3", &listing(18..20));
        let res = fetch_paginated_html(&http, "https://x.com/jobs?page={page}", 15).expect("pages");
        assert_eq!(res.adapter, "html-paged");
        assert!(res.complete);
        assert_eq!(res.notes, vec!["fetched 2 pages".to_string()]);
        assert!(res
            .text
            .starts_with("\n\n===== PAGE 1 (https://x.com/jobs?page=1) =====\n\n# Careers"));
        assert!(res.text.contains("===== PAGE 2 (https://x.com/jobs?page=2)"));
        assert!(res.text.contains("[Job 19](https://x.com/job/19)"));
        assert_eq!(res.html.matches("<!-- page break -->").count(), 1);
    }

    #[test]
    fn pagination_notes_a_failed_page_and_max_pages() {
        let http = StaticClient::default()
            .with("https://x.com/s?o=0", &listing(0..10))
            .with("https://x.com/s?o=10", &listing(10..20));
        let res = fetch_paginated_html(&http, "https://x.com/s?o={offset:10}", 15).expect("pages");
        assert!(res.complete, "a failure after page 1 means the end was reached");
        assert!(res.notes[0].starts_with("page 3 failed: requests failed: "));
        assert_eq!(res.notes[1], "fetched 2 pages");

        let res = fetch_paginated_html(&http, "https://x.com/s?o={offset:10}", 2).expect("pages");
        assert!(!res.complete);
        assert_eq!(res.notes, vec!["fetched 2 pages (stopped at max 2)".to_string()]);

        let empty = StaticClient::default();
        let res = fetch_paginated_html(&empty, "https://x.com/s?o={offset:10}", 2).expect("pages");
        assert!(!res.complete);
        assert_eq!(res.text, "");
    }

    #[test]
    fn thin_pages_get_a_note() {
        let http = StaticClient::default()
            .with("https://x.com/a", "<html><body><div id=\"root\"></div></body></html>")
            .with("https://x.com/b", &listing(0..10));
        let res = fetch_html(&http, "https://x.com/a").expect("page");
        assert_eq!(res.adapter, "html");
        assert!(!res.complete);
        assert_eq!(
            res.notes,
            vec!["thin page (0 chars): likely client-rendered; needs a better URL or an extension capture".to_string()]
        );
        assert!(fetch_html(&http, "https://x.com/b").expect("page").notes.is_empty());
        let err = fetch_html(&http, "https://x.com/missing").expect_err("no page");
        assert!(err_message(&err).starts_with("requests failed: "));
    }

    struct Failing;
    impl Adapter for Failing {
        fn name(&self) -> &'static str {
            "workday"
        }
        fn fetch(&self, _: &dyn HttpClient, _: &AdapterConfig, _: &FetchContext) -> Result<FetchResult> {
            Err(Error::Parse {
                adapter: "workday".into(),
                message: "boom".into(),
            })
        }
    }

    #[test]
    fn failing_adapter_falls_back_to_html() {
        let http = StaticClient::default().with("https://acme.wd3.myworkdayjobs.com/Ext", &listing(0..3));
        let res = fetch_company_listing(
            &http,
            "https://acme.wd3.myworkdayjobs.com/Ext",
            &FetchContext::default(),
            &|_| Some(Box::new(Failing) as Box<dyn Adapter>),
            true,
        )
        .expect("fallback");
        assert_eq!(res.adapter, "html");
        assert_eq!(
            res.notes[0],
            "workday API failed (parse error (workday): boom); fell back to HTML"
        );
    }

    #[test]
    fn configured_adapter_uses_bound_config() {
        struct Echo;
        impl Adapter for Echo {
            fn name(&self) -> &'static str {
                "ashby"
            }
            fn fetch(&self, _: &dyn HttpClient, cfg: &AdapterConfig, _: &FetchContext) -> Result<FetchResult> {
                let mut r = FetchResult::jobs("ashby", vec![]);
                r.notes.push(cfg.str("org").unwrap_or("").to_string());
                Ok(r)
            }
        }
        let http = StaticClient::default();
        let res = fetch_company_listing(
            &http,
            "https://jobs.ashbyhq.com/acme",
            &FetchContext::default(),
            &|_| {
                Some(ConfiguredAdapter::boxed(
                    Box::new(Echo),
                    AdapterConfig::new().with("org", "acme"),
                ))
            },
            true,
        )
        .expect("jobs");
        assert_eq!(res.notes, vec!["acme".to_string()]);
    }

    #[test]
    fn page_text_from_detail_page() {
        let body = "<p>Responsibilities: build. Requirements: Rust.</p>".repeat(20);
        let http = StaticClient::default().with("https://x.com/j/1", &format!("<main>{body}</main>"));
        let t = fetch_page_text(&http, "https://x.com/j/1").expect("text");
        assert!(t.starts_with("Responsibilities"));
        assert!(fetch_page_text(&http, "https://x.com/j/2").is_err());
    }
}
