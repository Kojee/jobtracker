//! Workday CXS search API (POST /wday/cxs/<tenant>/<site>/jobs), one query per filter keyword
//! Ported from `fetch_workday` in backend/tracker/scrapers/adapters.py (package 4).
//!
//! Also holds small helpers shared by the package 4 adapters (search terms, query encoding, JSON accessors,
//! `strip_html`).

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

pub struct Workday;

const PAGE: usize = 20;
const MAX_OFFSET: usize = 200;

impl Adapter for Workday {
    fn name(&self) -> &'static str {
        "workday"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let host = cfg.require("host")?;
        let tenant = cfg.require("tenant")?;
        let site = cfg.require("site")?;
        let base = format!("https://{host}/wday/cxs/{tenant}/{site}");
        let mut seen: HashSet<String> = HashSet::new();
        let mut jobs = Vec::new();
        let mut complete = true;
        for q in search_terms(&ctx.filters.keywords, "") {
            let mut offset = 0;
            loop {
                let payload = json!({"appliedFacets": {}, "limit": PAGE, "offset": offset, "searchText": q});
                let data = json_of(http.post_json(&format!("{base}/jobs"), &payload)?, "workday")?;
                let posts = arr(&data, "jobPostings");
                for j in posts {
                    let path = s(j, "externalPath");
                    if path.is_empty() || !seen.insert(path.to_string()) {
                        continue;
                    }
                    let title = s(j, "title");
                    let listed_loc = s(j, "locationsText");
                    // "2 Locations" hides the real ones: treat as unknown here, re-check once the detail is fetched
                    let multi = multi_locations_re().is_match(listed_loc);
                    if !ctx.keep(title, if multi { "" } else { listed_loc }) {
                        continue;
                    }
                    let (description, location) = detail(http, &format!("{base}{path}"), listed_loc);
                    if multi && !ctx.keep(title, &location) {
                        continue;
                    }
                    let external_id = j
                        .get("bulletFields")
                        .and_then(Value::as_array)
                        .and_then(|b| b.first())
                        .map(value_str)
                        .unwrap_or_default();
                    jobs.push(Job {
                        title: title.to_string(),
                        url: format!("https://{host}/{site}{path}"),
                        location,
                        description,
                        external_id,
                        ..Default::default()
                    });
                }
                offset += PAGE;
                if posts.len() < PAGE || offset >= MAX_OFFSET {
                    if posts.len() >= PAGE {
                        complete = false;
                    }
                    break;
                }
            }
        }
        let mut res = FetchResult::jobs("workday", jobs);
        res.complete = complete;
        if !complete {
            res.notes
                .push("Workday listing capped at 200 results per keyword search; add keywords to narrow.".into());
        }
        Ok(res)
    }
}

/// Description and location from the posting's detail JSON (`jobPostingInfo`). Like Python, any failure
/// falls back to the listing's `locationsText`, keeping a description already extracted.
fn detail(http: &dyn HttpClient, url: &str, listed_loc: &str) -> (String, String) {
    let fallback = || (String::new(), listed_loc.to_string());
    let Ok(data) = http.get(url).and_then(|r| r.json()) else {
        return fallback();
    };
    let Some(obj) = data.as_object() else {
        return fallback();
    };
    let info = obj.get("jobPostingInfo").unwrap_or(&Value::Null);
    if !info.is_object() && !info.is_null() {
        return fallback();
    }
    let desc = strip_html(s(info, "jobDescription"));
    let mut loc = match s(info, "location") {
        "" => listed_loc.to_string(),
        l => l.to_string(),
    };
    if let Some(extra) = info.get("additionalLocations").filter(|v| truthy(v)) {
        let names: Option<Vec<&str>> = extra.as_array().and_then(|a| a.iter().map(Value::as_str).collect());
        match names {
            Some(names) => {
                loc.push_str(", ");
                loc.push_str(&names.join(", "));
            }
            None => return (desc, listed_loc.to_string()),
        }
    }
    (desc, loc)
}

fn multi_locations_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d+ Locations$").expect("static regex"))
}

// ------------------------------------------------------------------ shared helpers (package 4)

/// `[k for k in keywords if k.strip()] or [default]`: one search per non-blank keyword, as given.
pub(crate) fn search_terms(keywords: &[String], default: &str) -> Vec<String> {
    let terms: Vec<String> = keywords.iter().filter(|k| !k.trim().is_empty()).cloned().collect();
    if terms.is_empty() {
        vec![default.to_string()]
    } else {
        terms
    }
}

/// Query string encoded like Python's `urlencode` (`quote_plus`): alphanumerics and `_.-~` kept, space as
/// `+`, everything else percent-encoded in upper-case hex. Matches the URLs recorded in the fixtures.
pub(crate) fn encode_query(params: &[(&str, &str)]) -> String {
    fn enc(s: &str, out: &mut String) {
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => out.push(b as char),
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
    }
    let mut out = String::new();
    for (i, (k, v)) in params.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        enc(k, &mut out);
        out.push('=');
        enc(v, &mut out);
    }
    out
}

/// Parse a response as JSON, tagging parse errors with the adapter name.
pub(crate) fn json_of(resp: types::http::HttpResponse, adapter: &str) -> Result<Value> {
    resp.json().map_err(|e| match e {
        types::Error::Parse { message, .. } => types::Error::Parse {
            adapter: adapter.to_string(),
            message,
        },
        other => other,
    })
}

/// `obj.get(key, "")` for string fields; anything that is not a string reads as empty.
pub(crate) fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `obj.get(key) or []` for array fields.
pub(crate) fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// Python `str(value)` for ids: strings as is, numbers in decimal, null as `None`.
pub(crate) fn value_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        other => other.to_string(),
    }
}

/// Python truthiness of a JSON value.
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

const STRIP_HTML_MAX_CHARS: usize = 30_000;

const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "li",
    "tr",
    "br",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "section",
    "article",
    "header",
    "footer",
    "ul",
    "ol",
    "table",
    "dd",
    "dt",
    "blockquote",
    "pre",
];
const SKIP_TAGS: &[&str] = &["script", "style", "noscript", "svg", "iframe", "head", "template"];

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

fn ws_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\s+")
}

/// Plain text for job descriptions coming from ATS APIs: a port of Python's `strip_html`, i.e.
/// `html_to_text(html, max_chars=30_000)` (block tags on their own lines, headings as `#`, links as
/// `[text](href)`, scripts/styles dropped, entities decoded, whitespace collapsed).
// TODO: replace with scrape::html_to_text(html, "", 30_000) (Python's strip_html) after package 2 merges.
pub(crate) fn strip_html(html: &str) -> String {
    use scraper::{ElementRef, Html, Node};

    fn collect_text(el: ElementRef, buf: &mut Vec<String>) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => buf.push(t.to_string()),
                Node::Element(e) if !SKIP_TAGS.contains(&e.name()) => {
                    if let Some(c) = ElementRef::wrap(child) {
                        collect_text(c, buf);
                    }
                }
                _ => {}
            }
        }
    }

    fn walk(el: ElementRef, out: &mut Vec<String>) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => {
                    let s = ws_re().replace_all(t, " ");
                    if !s.trim().is_empty() {
                        out.push(s.into_owned());
                    }
                }
                Node::Element(e) => {
                    let Some(child) = ElementRef::wrap(child) else { continue };
                    let name = e.name();
                    if SKIP_TAGS.contains(&name) {
                        continue;
                    }
                    if name == "a" {
                        let href = e.attr("href").unwrap_or("");
                        let mut parts = Vec::new();
                        collect_text(child, &mut parts);
                        let text = ws_re().replace_all(&parts.join(" "), " ").trim().to_string();
                        let ignored =
                            href.is_empty() || ["javascript:", "#", "mailto:"].iter().any(|p| href.starts_with(p));
                        if !ignored {
                            if out.last().is_some_and(|l| l.ends_with(')')) {
                                out.push("\n".into());
                            }
                            let anchor = if text.is_empty() { href } else { text.as_str() };
                            out.push(format!("[{anchor}]({href})"));
                        } else if !text.is_empty() {
                            out.push(text);
                        }
                        continue;
                    }
                    let b = name.as_bytes();
                    if b.len() == 2 && b[0] == b'h' && b[1].is_ascii_digit() {
                        let level = usize::from(b[1] - b'0');
                        out.push(format!("\n\n{} ", "#".repeat(level)));
                        walk(child, out);
                        out.push("\n".into());
                        continue;
                    }
                    let block = BLOCK_TAGS.contains(&name);
                    if block {
                        out.push("\n".into());
                    }
                    walk(child, out);
                    if block {
                        out.push("\n".into());
                    }
                }
                _ => {}
            }
        }
    }

    static SPACES: OnceLock<Regex> = OnceLock::new();
    static AROUND_NL: OnceLock<Regex> = OnceLock::new();
    static MANY_NL: OnceLock<Regex> = OnceLock::new();

    let doc = Html::parse_document(html);
    let root = doc.root_element();
    let start = root
        .descendants()
        .filter_map(ElementRef::wrap)
        .find(|e| e.value().name() == "body")
        .unwrap_or(root);
    let mut out = Vec::new();
    walk(start, &mut out);
    let text = out.concat();
    let text = re(&SPACES, r"[ \t]+").replace_all(&text, " ");
    let text = re(&AROUND_NL, r" *\n *").replace_all(&text, "\n");
    let text = re(&MANY_NL, r"\n{3,}").replace_all(&text, "\n\n");
    let text = text.trim();
    if text.chars().count() > STRIP_HTML_MAX_CHARS {
        let cut: String = text.chars().take(STRIP_HTML_MAX_CHARS).collect();
        return format!("{cut}\n\n[TRUNCATED at {STRIP_HTML_MAX_CHARS} chars]");
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::filters::ScanFilters;
    use types::fixtures::StaticClient;

    #[test]
    fn strip_html_blocks_headings_links_entities() {
        let html = "<h2>About&nbsp;us</h2><p>We  build <b>things</b>.</p><script>x()</script>\
                    <ul><li>One</li><li>Two &amp; three</li></ul><a href=\"https://x/a\">A</a><a href=\"/b\"></a>";
        assert_eq!(
            strip_html(html),
            "## About us\n\nWe build things.\n\nOne\n\nTwo & three\n\n[A](https://x/a)\n[/b](/b)"
        );
        assert_eq!(strip_html(""), "");
        assert_eq!(strip_html("plain\n\ntext"), "plain text");
    }

    #[test]
    fn query_encoding_matches_python_urlencode() {
        assert_eq!(
            encode_query(&[("finder", "findReqs;siteNumber=CX_1,keyword=\"a b\""), ("x", "~*")]),
            "finder=findReqs%3BsiteNumber%3DCX_1%2Ckeyword%3D%22a+b%22&x=~%2A"
        );
    }

    fn listing(posts: Value) -> String {
        json!({"total": 2, "jobPostings": posts}).to_string()
    }

    /// Detail merge (`jobPostingInfo`), "N Locations" handling and a locale-prefixed careers URL: the
    /// locale is dropped by `detect_adapter`, so the API base and the public URL carry only the site.
    #[test]
    fn detail_merge_and_locale() {
        let detected = crate::registry::detect_adapter("https://acme.wd3.myworkdayjobs.com/en-US/External");
        assert_eq!(detected.adapter, "workday");
        let base = "https://acme.wd3.myworkdayjobs.com/wday/cxs/acme/External";
        let posts = json!([
            {"title": "Backend Engineer", "externalPath": "/job/Berlin/Backend-Engineer_R1",
             "locationsText": "2 Locations", "bulletFields": ["R1"]},
            {"title": "Data Engineer", "externalPath": "/job/Austin/Data-Engineer_R2",
             "locationsText": "2 Locations", "bulletFields": ["R2"]},
            {"title": "Platform Engineer", "externalPath": "/job/Milan/Platform-Engineer_R3",
             "locationsText": "Milan, Italy"},
            {"title": "Backend Engineer", "externalPath": "/job/Berlin/Backend-Engineer_R1",
             "locationsText": "2 Locations"},
            {"title": "Accountant", "externalPath": "/job/Milan/Accountant_R4", "locationsText": "Milan, Italy"}
        ]);
        let client = StaticClient::default()
            .with(&format!("{base}/jobs"), &listing(posts))
            .with(
                &format!("{base}/job/Berlin/Backend-Engineer_R1"),
                &json!({"jobPostingInfo": {"jobDescription": "<p>Build <b>APIs</b></p><p>Rust</p>",
                        "location": "Berlin, Germany", "additionalLocations": ["Remote, Germany"]}})
                .to_string(),
            )
            .with(
                &format!("{base}/job/Austin/Data-Engineer_R2"),
                &json!({"jobPostingInfo": {"jobDescription": "x", "location": "Austin, TX",
                        "additionalLocations": ["Denver, CO"]}})
                .to_string(),
            );
        // No detail for R3: the listing location is kept and the description stays empty.
        let ctx = FetchContext {
            filters: ScanFilters {
                keywords: vec!["engineer".into()],
                locations: vec!["germany".into(), "italy".into()],
                ..Default::default()
            },
        };
        let res = Workday.fetch(&client, &detected.config, &ctx).unwrap();
        assert!(res.complete);
        assert!(res.notes.is_empty());
        let jobs = res.jobs.unwrap();
        assert_eq!(jobs.len(), 2, "{jobs:?}");
        assert_eq!(jobs[0].title, "Backend Engineer");
        assert_eq!(
            jobs[0].url,
            "https://acme.wd3.myworkdayjobs.com/External/job/Berlin/Backend-Engineer_R1"
        );
        assert_eq!(jobs[0].location, "Berlin, Germany, Remote, Germany");
        assert_eq!(jobs[0].description, "Build APIs\n\nRust");
        assert_eq!(jobs[0].external_id, "R1");
        assert!(jobs[0].posted_at.is_none());
        assert_eq!(jobs[1].location, "Milan, Italy");
        assert_eq!(jobs[1].description, "");
        assert_eq!(jobs[1].external_id, "");
    }

    #[test]
    fn full_pages_cap_the_search_and_mark_incomplete() {
        let posts: Vec<Value> = (0..20)
            .map(|i| {
                json!({"title": format!("Engineer {i}"), "externalPath": format!("/job/x/E_{i}"),
                       "locationsText": "Remote"})
            })
            .collect();
        // StaticClient answers every POST with the same full page: the loop stops at offset 200.
        let client = StaticClient::default().with(
            "https://t.wd1.myworkdayjobs.com/wday/cxs/t/S/jobs",
            &listing(Value::Array(posts)),
        );
        let cfg = AdapterConfig::new()
            .with("tenant", "t")
            .with("host", "t.wd1.myworkdayjobs.com")
            .with("site", "S");
        let res = Workday.fetch(&client, &cfg, &FetchContext::default()).unwrap();
        assert!(!res.complete);
        assert_eq!(res.jobs.unwrap().len(), 20);
        assert_eq!(res.notes.len(), 1);
    }
}
