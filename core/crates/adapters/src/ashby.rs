//! Ashby posting API: https://api.ashbyhq.com/posting-api/job-board/<org>?includeCompensation=true
//! Ported from `fetch_ashby` in backend/tracker/scrapers/adapters.py (package 3).
//!
//! Also hosts `util`, the small helpers shared by the package 3 JSON-API adapters (lenient JSON access and an
//! html→text rendering of job descriptions), because package 3 owns no shared module of its own.

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use util::{arr, dedup_join, json_of, parse_date, require_str, s, strip_html, truthy};

/// Config: `org`.
pub struct Ashby;

impl Adapter for Ashby {
    fn name(&self) -> &'static str {
        "ashby"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, _ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let url = format!("https://api.ashbyhq.com/posting-api/job-board/{org}?includeCompensation=true");
        let data = json_of(&http.get(&url)?, "ashby")?;
        let mut jobs = Vec::new();
        for j in arr(&data, "jobs") {
            let mut locs = vec![s(j, "location").to_string()];
            locs.extend(
                arr(j, "secondaryLocations")
                    .iter()
                    .map(|l| s(l, "location").to_string()),
            );
            if truthy(j.get("isRemote")) {
                locs.push("Remote".into());
            }
            let comp = s(j.get("compensation").unwrap_or(&Value::Null), "compensationTierSummary");
            let mut desc = strip_html(s(j, "descriptionHtml"));
            if desc.is_empty() {
                desc = s(j, "descriptionPlain").to_string();
            }
            if !comp.is_empty() {
                desc = format!("Compensation: {comp}\n\n{desc}");
            }
            let url = match s(j, "jobUrl") {
                "" => s(j, "applyUrl"),
                u => u,
            };
            jobs.push(Job {
                title: require_str(j, "title", "ashby")?.to_string(),
                url: url.to_string(),
                location: dedup_join(locs),
                description: desc,
                external_id: s(j, "id").to_string(),
                salary: comp.to_string(),
                posted_at: parse_date(s(j, "publishedAt")),
            });
        }
        Ok(FetchResult::jobs("ashby", jobs))
    }
}

pub(crate) mod util {
    use chrono::{DateTime, Utc};
    use regex::Regex;
    use scraper::{ElementRef, Html, Node};
    use serde_json::Value;
    use std::sync::OnceLock;
    use types::http::HttpResponse;
    use types::scrape::opt_datetime::parse_loose_datetime;
    use types::{Error, Result};

    /// Parse a response body as JSON, tagging errors with the adapter name.
    pub fn json_of(resp: &HttpResponse, adapter: &str) -> Result<Value> {
        serde_json::from_str(&resp.body).map_err(|e| Error::Parse {
            adapter: adapter.to_string(),
            message: format!("{}: {e}", resp.url),
        })
    }

    /// `obj.get(key)` as a string; missing, null or non-string values read as "" (Python's `.get(k) or ""`).
    pub fn s<'a>(v: &'a Value, key: &str) -> &'a str {
        v.get(key).and_then(Value::as_str).unwrap_or("")
    }

    /// A required string field (Python's `j["title"]`, which raises when missing).
    pub fn require_str<'a>(v: &'a Value, key: &str, adapter: &str) -> Result<&'a str> {
        v.get(key).and_then(Value::as_str).ok_or_else(|| Error::Parse {
            adapter: adapter.to_string(),
            message: format!("posting without `{key}`"),
        })
    }

    /// `obj.get(key) or []` as a slice.
    pub fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
        v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Python truthiness for an optional JSON value.
    pub fn truthy(v: Option<&Value>) -> bool {
        match v {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Array(a)) => !a.is_empty(),
            Some(Value::Object(o)) => !o.is_empty(),
        }
    }

    /// `", ".join(dict.fromkeys(x for x in parts if x))`: drop empties and duplicates, keep order.
    pub fn dedup_join<I: IntoIterator<Item = String>>(parts: I) -> String {
        let mut seen: Vec<String> = Vec::new();
        for p in parts {
            if !p.is_empty() && !seen.contains(&p) {
                seen.push(p);
            }
        }
        seen.join(", ")
    }

    pub fn parse_date(raw: &str) -> Option<DateTime<Utc>> {
        let raw = raw.trim();
        if raw.is_empty() {
            None
        } else {
            parse_loose_datetime(raw)
        }
    }

    /// `html.unescape`: decode entities in text that is itself escaped HTML (Greenhouse `content`).
    /// Parsed as the content of a `<textarea>` (RCDATA), where the HTML5 parser decodes entities but keeps
    /// tags as text. The leading newline is the one a textarea swallows.
    pub fn unescape(text: &str) -> String {
        if !text.contains('&') {
            return text.to_string();
        }
        let doc = Html::parse_fragment(&format!("<textarea>\n{text}</textarea>"));
        let decoded = doc
            .root_element()
            .descendent_elements()
            .find(|e| e.value().name() == "textarea")
            .map(|e| e.text().collect::<String>());
        decoded.unwrap_or_else(|| text.to_string())
    }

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

    fn ws(s: &str) -> String {
        static WS: OnceLock<Regex> = OnceLock::new();
        re(&WS, r"\s+").replace_all(s, " ").into_owned()
    }

    /// Plain text for job descriptions coming from ATS APIs: Python's `strip_html` (`html_to_text` without a
    /// base URL, capped at 30 000 chars). Links are written as `[anchor](href)`, headings as `#` lines.
    // TODO: replace with scrape::html_to_text after package 2 merges.
    pub fn strip_html(html: &str) -> String {
        html_to_text(html, 30_000)
    }

    pub fn html_to_text(html: &str, max_chars: usize) -> String {
        if html.trim().is_empty() {
            return String::new();
        }
        let doc = Html::parse_document(html);
        let root = doc.root_element();
        let body = root
            .descendent_elements()
            .find(|e| e.value().name() == "body")
            .unwrap_or(root);
        let mut out: Vec<String> = Vec::new();
        walk(body, &mut out);
        let text = out.concat();
        static SP: OnceLock<Regex> = OnceLock::new();
        static NL: OnceLock<Regex> = OnceLock::new();
        static NL3: OnceLock<Regex> = OnceLock::new();
        let text = re(&SP, r"[ \t]+").replace_all(&text, " ");
        let text = re(&NL, r" *\n *").replace_all(&text, "\n");
        let text = re(&NL3, r"\n{3,}").replace_all(&text, "\n\n");
        let text = text.trim();
        if text.chars().count() > max_chars {
            let cut: String = text.chars().take(max_chars).collect();
            return format!("{cut}\n\n[TRUNCATED at {max_chars} chars]");
        }
        text.to_string()
    }

    /// Text of an element's descendants (BeautifulSoup `get_text`), skipped tags excluded.
    fn joined_text(el: ElementRef, parts: &mut Vec<String>) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => parts.push(t.to_string()),
                Node::Element(e) if !SKIP_TAGS.contains(&e.name()) => {
                    if let Some(c) = ElementRef::wrap(child) {
                        joined_text(c, parts);
                    }
                }
                _ => {}
            }
        }
    }

    fn walk(node: ElementRef, out: &mut Vec<String>) {
        for child in node.children() {
            let el = match child.value() {
                Node::Text(t) => {
                    let s = ws(t);
                    if !s.trim().is_empty() {
                        out.push(s);
                    }
                    continue;
                }
                Node::Element(_) => match ElementRef::wrap(child) {
                    Some(el) => el,
                    None => continue,
                },
                _ => continue,
            };
            let name = el.value().name();
            if SKIP_TAGS.contains(&name) {
                continue;
            }
            if name == "a" {
                let href = el.value().attr("href").unwrap_or("");
                let mut parts = Vec::new();
                joined_text(el, &mut parts);
                let text = ws(&parts.join(" ")).trim().to_string();
                if !href.is_empty() && !["javascript:", "#", "mailto:"].iter().any(|p| href.starts_with(p)) {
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
            let bytes = name.as_bytes();
            if bytes.len() == 2 && bytes[0] == b'h' && bytes[1].is_ascii_digit() {
                let level = (bytes[1] - b'0') as usize;
                out.push(format!("\n\n{} ", "#".repeat(level)));
                walk(el, out);
                out.push("\n".into());
                continue;
            }
            let block = BLOCK_TAGS.contains(&name);
            if block {
                out.push("\n".into());
            }
            walk(el, out);
            if block {
                out.push("\n".into());
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn renders_blocks_links_and_headings() {
            let t = strip_html(
                "<h2>About</h2><p>Hello&nbsp;<b>world</b> &amp; co</p><ul><li>a</li><li>b</li></ul>\
                 <script>x()</script><a href=\"https://x.y/z\">link</a>",
            );
            assert_eq!(t, "## About\n\nHello world & co\n\na\n\nb\n\n[link](https://x.y/z)");
        }

        #[test]
        fn unescapes_escaped_html() {
            assert_eq!(unescape("&lt;p&gt;a &amp;amp; b&lt;/p&gt;"), "<p>a &amp; b</p>");
            assert_eq!(unescape("plain"), "plain");
        }
    }
}
