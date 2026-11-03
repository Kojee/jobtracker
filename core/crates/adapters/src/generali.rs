//! gogenerali.com listing
//! Ported from `fetch_generali` in backend/tracker/scrapers/adapters.py (package 5).
//!
//! Also hosts `text`, the small HTML helpers the package 5 site adapters share (see the TODO there).

use regex::Regex;
use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use self::text::{json_str, parse_posted_at, strip_html};

const API: &str = "https://gogenerali.com/rest-api/talent-farm-mediator/get-available-jobs-from-ats";

/// Go Generali (Angular) exposes every published job, with descriptions, in one JSON call. No config keys.
pub struct Generali;

impl Adapter for Generali {
    fn name(&self) -> &'static str {
        "generali"
    }

    fn fetch(&self, http: &dyn HttpClient, _cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let data = http.get(&format!("{API}?allData=true"))?.json()?;
        let quoted = Regex::new(r"'([^']+)'").expect("static regex");
        let mut jobs = Vec::new();
        let empty = Vec::new();
        let items = data.get("response").and_then(Value::as_array).unwrap_or(&empty);
        for j in items {
            let secondary: Vec<String> = match j.get("secondaryLocations") {
                Some(Value::String(s)) => quoted.captures_iter(s).map(|c| c[1].to_string()).collect(),
                Some(Value::Array(a)) => a.iter().map(|v| json_str(Some(v))).collect(),
                _ => vec![],
            };
            let mut locs: Vec<String> = Vec::new();
            for l in std::iter::once(json_str(j.get("primaryLocation"))).chain(secondary) {
                if !l.is_empty() && !locs.contains(&l) {
                    locs.push(l);
                }
            }
            let loc = locs.join(", ");
            let title = json_str(j.get("title"));
            if !ctx.keep(&title, &loc) {
                continue;
            }
            let html = ["descriptionInternalHTML", "internalQualificationHTML"]
                .iter()
                .map(|k| json_str(j.get(*k)))
                .collect::<Vec<_>>()
                .join(" ");
            let desc = strip_html(&html);
            let contest_id = match j.get("contestId") {
                Some(v) if !v.is_null() => json_str(Some(v)),
                _ => return Err(text::parse_error("generali", "job without contestId")),
            };
            let company = json_str(j.get("companyName"));
            jobs.push(Job {
                url: format!("https://gogenerali.com/home/job/{contest_id}/{}", text::quote(&title)),
                title,
                location: loc,
                description: format!("{company}\n\n{desc}").trim().to_string(),
                external_id: contest_id,
                posted_at: parse_posted_at(j.get("currentStatusDate")),
                ..Default::default()
            });
        }
        Ok(FetchResult::jobs("generali", jobs))
    }
}

/// HTML and JSON helpers shared by the site adapters (reply, generali, allibo, intervieweb, bendingspoons,
/// sf_unify).
///
/// TODO: replace `html_to_text`/`strip_html`/`unescape` with the scrape helpers after package 2 merges.
/// This is a port of `scrapers/text.py::html_to_text` over a tolerant tokenizer instead of lxml, good enough
/// for the HTML fragments ATS APIs return.
pub(crate) mod text {
    use std::sync::OnceLock;

    use chrono::{DateTime, Utc};
    use regex::Regex;
    use serde_json::Value;
    use types::scrape::opt_datetime::parse_loose_datetime;
    use types::Error;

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
    const RAW_TAGS: &[&str] = &["script", "style", "noscript", "iframe"];
    const VOID_TAGS: &[&str] = &[
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
    ];

    pub(crate) fn parse_error(adapter: &str, message: &str) -> Error {
        Error::Parse {
            adapter: adapter.to_string(),
            message: message.to_string(),
        }
    }

    /// Python's `str(x)` for the JSON scalars adapters read; missing and null become "".
    pub(crate) fn json_str(v: Option<&Value>) -> String {
        match v {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(Value::Bool(b)) => if *b { "True" } else { "False" }.to_string(),
            Some(other) => other.to_string(),
        }
    }

    /// Python truthiness of a JSON value.
    pub(crate) fn truthy(v: Option<&Value>) -> bool {
        match v {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Array(a)) => !a.is_empty(),
            Some(Value::Object(o)) => !o.is_empty(),
        }
    }

    pub(crate) fn parse_posted_at(v: Option<&Value>) -> Option<DateTime<Utc>> {
        let s = json_str(v);
        let s = s.trim();
        if s.is_empty() {
            None
        } else {
            parse_loose_datetime(s)
        }
    }

    /// `urllib.parse.quote(s)` (safe = "/").
    pub(crate) fn quote(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    /// `urllib.parse.quote_plus` for query values, as `requests` encodes `params`.
    pub(crate) fn quote_plus(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) {
                out.push(b as char);
            } else if b == b' ' {
                out.push('+');
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    /// Plain text for job descriptions coming from ATS APIs (`strip_html` in text.py).
    pub(crate) fn strip_html(html: &str) -> String {
        html_to_text(html, 30_000)
    }

    fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
        cell.get_or_init(|| Regex::new(pat).expect("static regex"))
    }

    fn collapse_ws(s: &str) -> String {
        static WS: OnceLock<Regex> = OnceLock::new();
        re(&WS, r"\s+").replace_all(s, " ").into_owned()
    }

    struct Tag {
        name: String,
        end: bool,
        self_closing: bool,
        href: Option<String>,
    }

    /// Parses a tag starting at `s[0] == '<'`. Returns the tag and its length, or `None` when the `<` does
    /// not open a tag (then it is text).
    fn parse_tag(s: &str) -> Option<(Tag, usize)> {
        let bytes = s.as_bytes();
        let mut i = 1;
        let end = bytes.get(1) == Some(&b'/');
        if end {
            i += 1;
        }
        if !bytes.get(i).is_some_and(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let name = s[start..i].to_ascii_lowercase();
        let mut tag = Tag {
            name,
            end,
            self_closing: false,
            href: None,
        };
        loop {
            while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
                if bytes[i] == b'/' {
                    tag.self_closing = true;
                }
                i += 1;
            }
            if i >= bytes.len() {
                return Some((tag, i));
            }
            if bytes[i] == b'>' {
                return Some((tag, i + 1));
            }
            tag.self_closing = false;
            let a_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'=' {
                i += 1;
            }
            let attr = s[a_start..i].to_ascii_lowercase();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let mut value = String::new();
            if bytes.get(i) == Some(&b'=') {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                match bytes.get(i) {
                    Some(&q) if q == b'"' || q == b'\'' => {
                        let v_start = i + 1;
                        let v_end = s[v_start..].find(q as char).map_or(s.len(), |p| v_start + p);
                        value = s[v_start..v_end].to_string();
                        i = (v_end + 1).min(s.len());
                    }
                    _ => {
                        let v_start = i;
                        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                            i += 1;
                        }
                        value = s[v_start..i].to_string();
                    }
                }
            }
            if attr == "href" && tag.href.is_none() {
                tag.href = Some(unescape(&value));
            }
        }
    }

    type Link = Option<(String, Vec<String>)>;

    fn flush_text(raw: &str, out: &mut Vec<String>, link: &mut Link) {
        if raw.is_empty() {
            return;
        }
        let decoded = unescape(raw);
        if let Some((_, parts)) = link.as_mut() {
            parts.push(decoded);
            return;
        }
        let s = collapse_ws(&decoded);
        if !s.trim().is_empty() {
            out.push(s);
        }
    }

    fn close_link(out: &mut Vec<String>, link: &mut Link) {
        if let Some((href, parts)) = link.take() {
            let text = collapse_ws(&parts.join(" ")).trim().to_string();
            let bad = href.is_empty() || ["javascript:", "#", "mailto:"].iter().any(|p| href.starts_with(p));
            let good = !bad;
            if good {
                if out.last().is_some_and(|l| l.ends_with(')')) {
                    out.push("\n".into());
                }
                let anchor = if text.is_empty() { href.clone() } else { text };
                out.push(format!("[{anchor}]({href})"));
            } else if !text.is_empty() {
                out.push(text);
            }
        }
    }

    /// Skips an element dropped with its content (script, svg, ...). `i` points after its start tag.
    fn skip_element(html: &str, name: &str, mut i: usize) -> usize {
        if RAW_TAGS.contains(&name) {
            let close = format!("</{name}");
            let lower = html[i..].to_ascii_lowercase();
            return match lower.find(&close) {
                Some(p) => html[i + p..].find('>').map_or(html.len(), |q| i + p + q + 1),
                None => html.len(),
            };
        }
        let mut depth = 1;
        while depth > 0 && i < html.len() {
            let Some(p) = html[i..].find('<') else {
                return html.len();
            };
            i += p;
            match parse_tag(&html[i..]) {
                Some((t, l)) => {
                    if t.name == name {
                        if t.end {
                            depth -= 1;
                        } else if !t.self_closing {
                            depth += 1;
                        }
                    }
                    i += l;
                }
                None => i += 1,
            }
        }
        i
    }

    /// HTML -> readable text that keeps links as `[anchor](href)` (`html_to_text` in text.py, no base URL).
    pub(crate) fn html_to_text(html: &str, max_chars: usize) -> String {
        let mut out: Vec<String> = Vec::new();
        // Inside an <a>: its href and text nodes (BeautifulSoup's get_text(" ")).
        let mut link: Link = None;
        let mut i = 0;
        let mut text_start = 0;

        while i < html.len() {
            let rest = &html[i..];
            if !rest.starts_with('<') {
                i += rest.find('<').unwrap_or(rest.len());
                continue;
            }
            if let Some(after) = rest.strip_prefix("<!--") {
                flush_text(&html[text_start..i], &mut out, &mut link);
                i = after.find("-->").map_or(html.len(), |p| i + 4 + p + 3);
                text_start = i;
                continue;
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                flush_text(&html[text_start..i], &mut out, &mut link);
                i = rest.find('>').map_or(html.len(), |p| i + p + 1);
                text_start = i;
                continue;
            }
            let Some((tag, len)) = parse_tag(rest) else {
                i += 1;
                continue;
            };
            flush_text(&html[text_start..i], &mut out, &mut link);
            i += len;
            let name = tag.name.as_str();
            if SKIP_TAGS.contains(&name) {
                if !tag.end && !tag.self_closing {
                    i = skip_element(html, name, i);
                }
            } else if name == "a" {
                close_link(&mut out, &mut link);
                if !tag.end {
                    link = Some((tag.href.unwrap_or_default(), Vec::new()));
                }
            } else if link.is_some() {
                // Python does not walk into links; only their text counts.
            } else if let Some(level) = heading_level(name) {
                if tag.end {
                    out.push("\n".into());
                } else {
                    out.push(format!("\n\n{} ", "#".repeat(level)));
                }
            } else if BLOCK_TAGS.contains(&name) {
                out.push("\n".into());
                if !tag.end && VOID_TAGS.contains(&name) {
                    out.push("\n".into());
                }
            }
            text_start = i;
        }
        flush_text(&html[text_start..], &mut out, &mut link);
        close_link(&mut out, &mut link);

        static SPACES: OnceLock<Regex> = OnceLock::new();
        static NL_SPACES: OnceLock<Regex> = OnceLock::new();
        static NL3: OnceLock<Regex> = OnceLock::new();
        let text = out.concat();
        let text = re(&SPACES, r"[ \t]+").replace_all(&text, " ");
        let text = re(&NL_SPACES, r" *\n *").replace_all(&text, "\n");
        let text = re(&NL3, r"\n{3,}").replace_all(&text, "\n\n");
        let text = text.trim();
        if text.chars().count() > max_chars {
            let cut: String = text.chars().take(max_chars).collect();
            return format!("{cut}\n\n[TRUNCATED at {max_chars} chars]");
        }
        text.to_string()
    }

    fn heading_level(name: &str) -> Option<usize> {
        match name.as_bytes() {
            [b'h', d] if d.is_ascii_digit() => Some((d - b'0') as usize),
            _ => None,
        }
    }

    /// `html.unescape`: named (HTML5 subset), decimal and hex character references, with Python's handling
    /// of legacy names without a semicolon (longest prefix wins).
    pub(crate) fn unescape(s: &str) -> String {
        if !s.contains('&') {
            return s.to_string();
        }
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(p) = rest.find('&') {
            out.push_str(&rest[..p]);
            rest = &rest[p..];
            let (replacement, consumed) = decode_ref(rest);
            out.push_str(&replacement);
            rest = &rest[consumed..];
        }
        out.push_str(rest);
        out
    }

    /// `s` starts with '&'. Returns the replacement and how many bytes it consumed.
    fn decode_ref(s: &str) -> (String, usize) {
        let b = s.as_bytes();
        if b.get(1) == Some(&b'#') {
            let (hex, start) = match b.get(2) {
                Some(b'x') | Some(b'X') => (true, 3),
                _ => (false, 2),
            };
            let mut end = start;
            while end < b.len()
                && (if hex {
                    b[end].is_ascii_hexdigit()
                } else {
                    b[end].is_ascii_digit()
                })
            {
                end += 1;
            }
            if end == start {
                return ("&".into(), 1);
            }
            let num = u32::from_str_radix(&s[start..end], if hex { 16 } else { 10 }).unwrap_or(u32::MAX);
            let consumed = if b.get(end) == Some(&b';') { end + 1 } else { end };
            return (numeric_char(num), consumed);
        }
        // Python: &([^\t\n\f <&#;]{1,32};?)
        let mut end = 1;
        for (count, (idx, c)) in s[1..].char_indices().enumerate() {
            if matches!(c, '\t' | '\n' | '\x0c' | ' ' | '<' | '&' | '#' | ';') || count == 32 {
                break;
            }
            end = 1 + idx + c.len_utf8();
        }
        if end == 1 {
            return ("&".into(), 1);
        }
        let name = &s[1..end];
        if b.get(end) == Some(&b';') {
            if let Some(c) = entity(name) {
                return (c.to_string(), end + 1);
            }
        }
        // Legacy entities without a semicolon: longest prefix of at least two characters.
        let bounds: Vec<usize> = name.char_indices().map(|(i, _)| i).chain([name.len()]).collect();
        for &cut in bounds.iter().skip(2).rev() {
            if let Some(c) = legacy_entity(&name[..cut]) {
                return (c.to_string(), 1 + cut);
            }
        }
        ("&".into(), 1)
    }

    fn numeric_char(num: u32) -> String {
        const CP1252: [char; 32] = [
            '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}',
            '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}', '\u{90}', '\u{2018}',
            '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}',
            '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
        ];
        if num == 0 || (0xD800..=0xDFFF).contains(&num) || num > 0x10FFFF {
            return '\u{fffd}'.to_string();
        }
        if (0x80..=0x9F).contains(&num) {
            return CP1252[(num - 0x80) as usize].to_string();
        }
        char::from_u32(num).map_or_else(|| '\u{fffd}'.to_string(), |c| c.to_string())
    }

    /// Latin-1 entities (U+00A0..U+00FF in order), which HTML5 also accepts without a trailing semicolon.
    const LATIN1: [&str; 96] = [
        "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf", "laquo", "not",
        "shy", "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro", "para", "middot", "cedil", "sup1",
        "ordm", "raquo", "frac14", "frac12", "frac34", "iquest", "Agrave", "Aacute", "Acirc", "Atilde", "Auml",
        "Aring", "AElig", "Ccedil", "Egrave", "Eacute", "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH",
        "Ntilde", "Ograve", "Oacute", "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc",
        "Uuml", "Yacute", "THORN", "szlig", "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
        "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde", "ograve", "oacute",
        "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc", "uuml", "yacute", "thorn", "yuml",
    ];

    fn legacy_entity(name: &str) -> Option<char> {
        match name {
            "amp" | "AMP" => Some('&'),
            "lt" | "LT" => Some('<'),
            "gt" | "GT" => Some('>'),
            "quot" | "QUOT" => Some('"'),
            "COPY" => Some('\u{a9}'),
            "REG" => Some('\u{ae}'),
            _ => LATIN1
                .iter()
                .position(|n| *n == name)
                .and_then(|p| char::from_u32(0xA0 + p as u32)),
        }
    }

    fn entity(name: &str) -> Option<char> {
        if let Some(c) = legacy_entity(name) {
            return Some(c);
        }
        let c = match name {
            "apos" => '\'',
            "lsquo" => '\u{2018}',
            "rsquo" => '\u{2019}',
            "sbquo" => '\u{201a}',
            "ldquo" => '\u{201c}',
            "rdquo" => '\u{201d}',
            "bdquo" => '\u{201e}',
            "ndash" => '\u{2013}',
            "mdash" => '\u{2014}',
            "hellip" => '\u{2026}',
            "euro" => '\u{20ac}',
            "bull" => '\u{2022}',
            "trade" => '\u{2122}',
            "dagger" => '\u{2020}',
            "Dagger" => '\u{2021}',
            "permil" => '\u{2030}',
            "lsaquo" => '\u{2039}',
            "rsaquo" => '\u{203a}',
            "OElig" => '\u{152}',
            "oelig" => '\u{153}',
            "Scaron" => '\u{160}',
            "scaron" => '\u{161}',
            "Yuml" => '\u{178}',
            "fnof" => '\u{192}',
            "circ" => '\u{2c6}',
            "tilde" => '\u{2dc}',
            "ensp" => '\u{2002}',
            "emsp" => '\u{2003}',
            "thinsp" => '\u{2009}',
            "zwnj" => '\u{200c}',
            "zwj" => '\u{200d}',
            "lrm" => '\u{200e}',
            "rlm" => '\u{200f}',
            "prime" => '\u{2032}',
            "Prime" => '\u{2033}',
            "larr" => '\u{2190}',
            "uarr" => '\u{2191}',
            "rarr" => '\u{2192}',
            "darr" => '\u{2193}',
            "harr" => '\u{2194}',
            "rArr" => '\u{21d2}',
            "check" => '\u{2713}',
            "hearts" => '\u{2665}',
            "star" => '\u{2606}',
            "minus" => '\u{2212}',
            "le" => '\u{2264}',
            "ge" => '\u{2265}',
            "ne" => '\u{2260}',
            "infin" => '\u{221e}',
            "asymp" => '\u{2248}',
            _ => return None,
        };
        Some(c)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn unescape_matches_python() {
            assert_eq!(
                unescape("a &amp; b &rsquo; &#39; &#x41; &#146;"),
                "a & b \u{2019} ' A \u{2019}"
            );
            assert_eq!(unescape("x?a=1&amp;module=2&lang=en"), "x?a=1&module=2&lang=en");
            assert_eq!(unescape("&notit; &ampx &copy2 &bogus;"), "\u{ac}it; &x \u{a9}2 &bogus;");
        }

        #[test]
        fn html_to_text_basics() {
            assert_eq!(
                strip_html("<span>One.<br><br></span>\n<span>Two <b>bold</b></span>"),
                "One.\n\nTwo bold"
            );
            assert_eq!(strip_html("<ul><li>a</li>\n<li>b</li></ul>"), "a\n\nb");
            assert_eq!(
                strip_html("<h2>Title</h2><p>x <a href=\"/j\">go  here</a></p>"),
                "## Title\n\nx [go here](/j)"
            );
            assert_eq!(strip_html("<script>var a = '<p>';</script><p>ok</p><!-- c -->"), "ok");
            assert_eq!(strip_html("plain\n\ntext"), "plain text");
        }
    }
}
