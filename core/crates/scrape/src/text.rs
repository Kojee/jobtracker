//! Port of `scrapers/text.py`: HTML -> readable text that keeps links, job-text heuristics and job
//! description extraction. The Python version walked a BeautifulSoup (lxml) tree; this walks the html5ever
//! tree from `scraper` in the same order with the same text-node handling.

use std::collections::HashSet;
use std::sync::LazyLock;

use ego_tree::iter::Edge;
use ego_tree::NodeRef;
use regex::Regex;
use scraper::{Html, Node, Selector};
use serde_json::Value;

use crate::pyurl::urljoin;

pub const BLOCK_TAGS: &[&str] = &[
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
pub const SKIP_TAGS: &[&str] = &["script", "style", "noscript", "svg", "iframe", "head", "template"];

/// Elements `extract_job_text` removes before looking for the job text (forms, menus, footers).
const JOB_NOISE_TAGS: &[&str] = &["form", "select", "option", "nav", "footer"];

/// Python's `\s` (str patterns) = `str.isspace()`: Unicode White_Space plus the ASCII separators 0x1C-0x1F.
static WS_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\s\x1C-\x1F]+").expect("static regex"));
static SPACES_TABS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").expect("static regex"));
static SPACE_NL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" *\n *").expect("static regex"));
static MANY_NL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").expect("static regex"));

pub static JOB_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)responsibilit|qualification|requirement|what you.ll|about you|you will|you.ll|your role|about the (role|job|team)|we.re looking|experience (with|in)|minimum qualifications",
    )
    .expect("static regex")
});

fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `str.strip()`.
fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

fn collapse_ws(s: &str) -> String {
    WS_RUN.replace_all(s, " ").into_owned()
}

/// Byte offset of the `n`-th character (or the end of the string).
pub(crate) fn char_byte(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map_or(s.len(), |(i, _)| i)
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// `s[:n]` in characters.
fn char_prefix(s: &str, n: usize) -> &str {
    &s[..char_byte(s, n)]
}

fn element_name<'a>(node: &NodeRef<'a, Node>) -> Option<&'a str> {
    node.value().as_element().map(|e| e.name())
}

/// The node `walk` starts from: `soup.body or soup`.
fn body_or_root(doc: &Html) -> NodeRef<'_, Node> {
    doc.tree
        .root()
        .descendants()
        .find(|n| element_name(n) == Some("body"))
        .unwrap_or_else(|| doc.tree.root())
}

/// One entry of the Python `out` list. Links are tagged so `join_out` can apply the
/// `out[-1].endswith(")")` rule against the piece emitted just before them.
enum Piece {
    Text(String),
    Link(String),
}

struct Walker<'s> {
    base_url: &'s str,
    skip: &'s [&'s str],
    out: Vec<Piece>,
}

/// One step of the iterative tree walk (pages can nest deeper than a recursive walk should go).
enum Step<'a> {
    Children(NodeRef<'a, Node>),
    Emit(&'static str),
    EmitOwned(String),
    Link(String),
}

impl<'s> Walker<'s> {
    fn skipped(&self, name: &str) -> bool {
        SKIP_TAGS.contains(&name) || self.skip.contains(&name)
    }

    /// `child.get_text(" ")` on a tree where skipped elements and comments were removed.
    fn get_text(&self, node: NodeRef<'_, Node>) -> String {
        let mut parts: Vec<&str> = Vec::new();
        let mut skip_depth = 0usize;
        for edge in node.traverse() {
            match edge {
                Edge::Open(n) => {
                    if let Some(name) = element_name(&n) {
                        if skip_depth > 0 || (n.id() != node.id() && self.skipped(name)) {
                            skip_depth += 1;
                        }
                    } else if skip_depth == 0 {
                        if let Some(t) = n.value().as_text() {
                            parts.push(t);
                        }
                    }
                }
                Edge::Close(n) => {
                    if n.value().is_element() && skip_depth > 0 {
                        skip_depth -= 1;
                    }
                }
            }
        }
        parts.join(" ")
    }

    /// `walk(node)` from text.py, run iteratively from the given steps.
    fn run<'a>(&mut self, initial: Vec<Step<'a>>) {
        let mut stack: Vec<Step<'a>> = initial.into_iter().rev().collect();
        while let Some(step) = stack.pop() {
            match step {
                Step::Emit(s) => self.out.push(Piece::Text(s.to_string())),
                Step::EmitOwned(s) => self.out.push(Piece::Text(s)),
                Step::Link(s) => self.out.push(Piece::Link(s)),
                Step::Children(node) => {
                    // Each child expands to its steps in document order; pushed reversed so they pop in order.
                    let mut steps = Vec::new();
                    for child in node.children() {
                        self.child_steps(child, &mut steps);
                    }
                    stack.extend(steps.into_iter().rev());
                }
            }
        }
    }

    /// Steps for one child, in document order.
    fn child_steps<'a>(&self, child: NodeRef<'a, Node>, steps: &mut Vec<Step<'a>>) {
        match child.value() {
            Node::Text(t) => {
                let s = collapse_ws(t);
                if !py_strip(&s).is_empty() {
                    steps.push(Step::EmitOwned(s));
                }
            }
            Node::Element(el) => {
                let name = el.name();
                if self.skipped(name) {
                    return;
                }
                if name == "a" {
                    let href = el.attr("href").unwrap_or("");
                    let text = py_strip(&collapse_ws(&self.get_text(child))).to_string();
                    let linkable = !(href.is_empty()
                        || href.starts_with("javascript:")
                        || href.starts_with('#')
                        || href.starts_with("mailto:"));
                    if linkable {
                        let label = if text.is_empty() { href } else { text.as_str() };
                        steps.push(Step::Link(format!("[{label}]({})", urljoin(self.base_url, href))));
                    } else if !text.is_empty() {
                        steps.push(Step::EmitOwned(text));
                    }
                    return;
                }
                let chars: Vec<char> = name.chars().collect();
                if chars.len() == 2 && chars[0] == 'h' && chars[1].is_ascii_digit() {
                    let level = chars[1].to_digit(10).unwrap_or(0) as usize;
                    steps.push(Step::EmitOwned(format!("\n\n{} ", "#".repeat(level))));
                    steps.push(Step::Children(child));
                    steps.push(Step::Emit("\n"));
                    return;
                }
                let block = BLOCK_TAGS.contains(&name);
                if block {
                    steps.push(Step::Emit("\n"));
                }
                steps.push(Step::Children(child));
                if block {
                    steps.push(Step::Emit("\n"));
                }
            }
            _ => {}
        }
    }
}

/// Joins the walk output, keeping adjacent links on separate lines as text.py does.
fn join_out(out: Vec<Piece>) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(out.len());
    for piece in out {
        match piece {
            Piece::Link(link) => {
                if parts.last().is_some_and(|p| p.ends_with(')')) {
                    parts.push("\n".to_string());
                }
                parts.push(link);
            }
            Piece::Text(t) => parts.push(t),
        }
    }
    parts.concat()
}

fn finish(text: String, max_chars: usize) -> String {
    let text = SPACES_TABS.replace_all(&text, " ");
    let text = SPACE_NL.replace_all(&text, "\n");
    let text = MANY_NL.replace_all(&text, "\n\n");
    let text = py_strip(&text);
    if char_len(text) > max_chars {
        format!("{}\n\n[TRUNCATED at {max_chars} chars]", char_prefix(text, max_chars))
    } else {
        text.to_string()
    }
}

/// Render the children of `start` (or `start` itself as the only child when `as_child`).
fn render(start: NodeRef<'_, Node>, as_child: bool, base_url: &str, max_chars: usize, skip: &[&str]) -> String {
    let mut w = Walker {
        base_url,
        skip,
        out: Vec::new(),
    };
    if as_child {
        let mut steps = Vec::new();
        w.child_steps(start, &mut steps);
        w.run(steps);
    } else {
        w.run(vec![Step::Children(start)]);
    }
    finish(join_out(w.out), max_chars)
}

pub fn html_to_text(html: &str, base_url: &str, max_chars: usize) -> String {
    let doc = crate::parse::parse_document(html);
    render(body_or_root(&doc), false, base_url, max_chars, &[])
}

pub fn visible_text_length(html: &str) -> usize {
    let doc = crate::parse::parse_document(html);
    let w = Walker {
        base_url: "",
        skip: &[],
        out: Vec::new(),
    };
    let text = w.get_text(doc.tree.root());
    char_len(py_strip(&collapse_ws(&text)))
}

pub fn strip_html(html: &str) -> String {
    html_to_text(html, "", 30_000)
}

pub fn has_job_text(text: &str, min_markers: usize) -> bool {
    let markers: HashSet<String> = JOB_TEXT.find_iter(text).map(|m| m.as_str().to_lowercase()).collect();
    markers.len() >= min_markers
}

/// Python `str()` of a JSON value as the f-string in `_jsonld_job_posting` would print it.
fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                n.to_string()
            } else {
                let f = n.as_f64().unwrap_or(0.0);
                if f.fract() == 0.0 && f.abs() < 1e16 {
                    format!("{f:.1}")
                } else {
                    f.to_string()
                }
            }
        }
        other => other.to_string(),
    }
}

/// Python truthiness of a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

/// schema.org JobPosting embedded as JSON-LD. Readable text or "".
fn jsonld_job_posting(doc: &Html) -> String {
    for node in doc.tree.root().descendants() {
        let Some(el) = node.value().as_element() else { continue };
        if el.name() != "script" || el.attr("type") != Some("application/ld+json") {
            continue;
        }
        // `tag.string`: the single text child, else nothing.
        let mut children = node.children();
        let raw = match (children.next(), children.next()) {
            (Some(c), None) => c.value().as_text().map(|t| t.to_string()).unwrap_or_default(),
            _ => String::new(),
        };
        let Ok(data) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let items: Vec<Value> = match &data {
            Value::Array(a) => a.clone(),
            Value::Object(o) => match o.get("@graph") {
                None => vec![data.clone()],
                Some(Value::Array(a)) => a.clone(),
                Some(_) => vec![],
            },
            _ => vec![],
        };
        for it in items {
            let Value::Object(obj) = &it else { continue };
            let ty = match obj.get("@type") {
                None => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
            };
            if !ty.contains("JobPosting") {
                continue;
            }
            let mut parts: Vec<String> = vec![obj.get("title").and_then(Value::as_str).unwrap_or("").to_string()];
            for key in [
                "description",
                "responsibilities",
                "qualifications",
                "skills",
                "experienceRequirements",
                "educationRequirements",
            ] {
                if let Some(Value::String(v)) = obj.get(key) {
                    if !py_strip(v).is_empty() {
                        parts.push(html_to_text(v, "", crate::MAX_TEXT_CHARS));
                    }
                }
            }
            if let Some(Value::Object(sal)) = obj.get("baseSalary") {
                let val = sal.get("value").filter(|v| truthy(Some(v)));
                if let Some(Value::Object(val)) = val {
                    if truthy(val.get("minValue")) || truthy(val.get("value")) {
                        let low = if truthy(val.get("minValue")) {
                            val.get("minValue")
                        } else {
                            val.get("value")
                        };
                        let high = val.get("maxValue").map(py_str).unwrap_or_default();
                        let currency = sal.get("currency").map(py_str).unwrap_or_default();
                        parts.push(format!(
                            "Salary: {} - {high} {currency}",
                            low.map(py_str).unwrap_or_default()
                        ));
                    }
                }
            }
            let text = parts
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            if char_len(&text) > 300 {
                return text;
            }
        }
    }
    String::new()
}

/// `_trim_to_job_text`: start shortly before the first job-text marker, keeping the first line (usually the
/// title) when it is cut away.
fn trim_to_job_text(text: &str, max_chars: usize) -> String {
    let mut text = text.to_string();
    if let Some(m) = JOB_TEXT.find(&text) {
        let m_start = char_len(&text[..m.start()]);
        if m_start > 800 {
            let limit = char_byte(&text, m_start.saturating_sub(600));
            let start_byte = text[..limit].rfind("\n\n").unwrap_or(0);
            let first_line = text.split('\n').next().unwrap_or("");
            let head = char_prefix(first_line, 200).to_string();
            let tail = &text[start_byte..];
            let window = char_prefix(tail, 300);
            let prefix = if !head.is_empty() && !window.contains(&head) {
                format!("{head}\n\n")
            } else {
                String::new()
            };
            text = format!("{prefix}{tail}");
        }
    }
    char_prefix(&text, max_chars).to_string()
}

fn inside_noise(node: NodeRef<'_, Node>) -> bool {
    std::iter::once(node)
        .chain(node.ancestors())
        .any(|n| element_name(&n).is_some_and(|name| JOB_NOISE_TAGS.contains(&name)))
}

pub fn extract_job_text(html: &str, base_url: &str, max_chars: usize) -> String {
    let doc = crate::parse::parse_document(html);
    let text = jsonld_job_posting(&doc);
    if !text.is_empty() && has_job_text(&text, 2) {
        return trim_to_job_text(&text, max_chars);
    }
    for sel in [
        "main",
        "article",
        "[role=main]",
        "#content",
        ".job-description",
        "[class*=description]",
    ] {
        let Ok(selector) = Selector::parse(sel) else { continue };
        let found = doc.select(&selector).find(|el| {
            let n = doc.tree.get(el.id());
            n.is_some_and(|n| !inside_noise(n))
        });
        if let Some(el) = found {
            if let Some(node) = doc.tree.get(el.id()) {
                let t = render(node, true, base_url, max_chars, JOB_NOISE_TAGS);
                if char_len(&t) > 500 && has_job_text(&t, 2) {
                    return trim_to_job_text(&t, max_chars);
                }
            }
        }
    }
    let whole = render(body_or_root(&doc), false, base_url, max_chars, JOB_NOISE_TAGS);
    trim_to_job_text(&whole, max_chars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_blocks_and_headings() {
        let html = r#"<html><head><title>x</title></head><body>
            <nav><a href="/jobs">Jobs</a><a href="https://other.com">Other</a></nav>
            <h2>Open  roles</h2><p>Hello&nbsp;world <a href="javascript:void(0)">js</a></p>
            <script>var x = 1;</script><a href="mailto:a@b.c"></a><a href="rel/1"> </a></body></html>"#;
        let t = html_to_text(html, "https://acme.com/careers/", 250_000);
        assert_eq!(
            t,
            "[Jobs](https://acme.com/jobs)\n[Other](https://other.com)\n\n## Open roles\n\nHello world js\n[rel/1](https://acme.com/careers/rel/1)"
        );
    }

    #[test]
    fn truncates_by_characters() {
        let t = html_to_text("<p>àèìòù àèìòù</p>", "", 5);
        assert_eq!(t, "àèìòù\n\n[TRUNCATED at 5 chars]");
    }

    #[test]
    fn job_text_markers() {
        assert!(!has_job_text("About you: nothing", 2));
        assert!(has_job_text("Responsibilities ... Qualifications ...", 2));
        assert!(!has_job_text("you'll YOU'LL", 2), "same marker modulo case counts once");
        assert!(has_job_text("You will build. Requirements: Rust", 2));
        assert!(has_job_text("Requirements", 1));
    }

    #[test]
    fn visible_length_ignores_scripts_and_head() {
        let html = "<html><head><title>Title</title></head><body><script>abc</script> a  b <!-- c --></body></html>";
        assert_eq!(visible_text_length(html), 3);
    }

    #[test]
    fn jsonld_job_posting_wins() {
        let desc = "<p>You will build things. Requirements: Rust.</p>".repeat(10);
        let ld = serde_json::json!({
            "@context": "https://schema.org",
            "@graph": [{"@type": "Organization"}, {
                "@type": "JobPosting", "title": "Rust Engineer", "description": desc,
                "baseSalary": {"currency": "EUR", "value": {"minValue": 50000, "maxValue": 70000.0}}
            }]
        });
        let html = format!(
            r#"<html><head><script type="application/ld+json">{ld}</script></head><body><main>nav only</main></body></html>"#
        );
        let t = extract_job_text(&html, "https://x.com/j/1", 30_000);
        assert!(t.starts_with("Rust Engineer\n\nYou will build things."), "{t}");
        assert!(t.ends_with("Salary: 50000 - 70000.0 EUR"), "{t}");
    }

    #[test]
    fn main_region_without_forms() {
        let body = "<p>Responsibilities: build. Qualifications: Rust experience with systems.</p>".repeat(8);
        let html = format!(
            "<html><body><nav>Menu</nav><main><h1>Engineer</h1>{body}<form><select><option>Italy</option></select></form></main><footer>F</footer></body></html>"
        );
        let t = extract_job_text(&html, "https://x.com", 30_000);
        assert!(t.starts_with("# Engineer\n\nResponsibilities"), "{t}");
        assert!(!t.contains("Italy") && !t.contains("Menu"));
    }

    #[test]
    fn trim_keeps_title() {
        let text = format!("Title line\n\n{}\n\nResponsibilities here", "filler ".repeat(300));
        let t = trim_to_job_text(&text, 30_000);
        assert!(t.starts_with("Title line\n\n"));
        assert!(t.contains("Responsibilities here"));
    }
}
