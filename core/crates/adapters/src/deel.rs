//! Deel job boards (jobs.deel.com). New in the port: replaces the Playwright fallback for Klarna and Domyn.
//!
//! Deel offers no public JSON endpoint for a board: the page at `https://jobs.deel.com/<org>`
//! (`/job-boards/<org>` redirects there) is a Next.js app-router page whose server-rendered React Flight
//! payload (`self.__next_f.push([1, "..."])` scripts) carries every published posting as `jobPostings`, with
//! the description HTML in separate text rows referenced as `"$<row id>"`. The adapter decodes that payload;
//! one GET per board, complete listing (the page's JSON-LD `ItemList` is checked against it).

use serde_json::{Deserializer, Value};
use std::collections::HashMap;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::{Error, Result};

use crate::ashby::util::{arr, parse_date, require_str, s, strip_html};

/// Config: `org` (the board slug).
pub struct Deel;

impl Adapter for Deel {
    fn name(&self) -> &'static str {
        "deel"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, _ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let url = format!("https://jobs.deel.com/{org}");
        let html = http.get(&url)?.body;
        let parse_err = |message: String| Error::Parse {
            adapter: "deel".into(),
            message: format!("{url}: {message}"),
        };
        let rows = flight_rows(&flight_payload(&html));
        let (postings, slug) =
            find_postings(&rows).ok_or_else(|| parse_err("no jobPostings in the page data".into()))?;
        let slug = slug.unwrap_or_else(|| org.to_string());
        let mut jobs = Vec::new();
        for p in &postings {
            jobs.push(job_from(p, &slug, &rows)?);
        }
        let mut result = FetchResult::jobs("deel", jobs);
        let listed = html.matches(r#""@type":"ListItem""#).count();
        if listed > 0 && listed != postings.len() {
            result.complete = false;
            result.notes.push(format!(
                "page lists {listed} postings but its data carried {}",
                postings.len()
            ));
        }
        Ok(result)
    }
}

fn job_from(p: &Value, slug: &str, rows: &HashMap<String, Row>) -> Result<Job> {
    let id = s(p, "id");
    let job = p.get("job").unwrap_or(&Value::Null);
    let mut locs = Vec::new();
    for jl in arr(job, "jobLocations") {
        let l = jl.get("location").unwrap_or(&Value::Null);
        let name = match resolve(s(l, "name"), rows) {
            "" => resolve(s(l.get("locationGroup").unwrap_or(&Value::Null), "name"), rows),
            n => n,
        };
        let country = s(l.get("country").unwrap_or(&Value::Null), "name");
        locs.push(
            if !country.is_empty() && !name.to_lowercase().contains(&country.to_lowercase()) {
                if name.is_empty() {
                    country.to_string()
                } else {
                    format!("{name}, {country}")
                }
            } else {
                name.to_string()
            },
        );
    }
    // "City, Country" per location, locations separated by "; " so multi-site postings stay readable.
    let mut seen: Vec<String> = Vec::new();
    for l in locs {
        if !l.is_empty() && !seen.contains(&l) {
            seen.push(l);
        }
    }
    let mut location = seen.join("; ");
    if s(job, "workArrangementEnum") == "REMOTE" {
        location = if location.is_empty() {
            "Remote".into()
        } else {
            format!("{location}; Remote")
        };
    }
    let salary = if p.get("isCompensationVisible").and_then(Value::as_bool).unwrap_or(false) {
        compensation(job.get("currentCompensation").unwrap_or(&Value::Null))
    } else {
        String::new()
    };
    let mut description = strip_html(resolve(s(p, "richtextDescription"), rows));
    if !salary.is_empty() {
        description = format!("Compensation: {salary}\n\n{description}");
    }
    let published = arr(p, "jobPostingPublications")
        .iter()
        .filter_map(|pub_| pub_.get("currentState"))
        .find(|st| s(st, "stateSlug").starts_with("published"))
        .map(|st| s(st, "createdAt"))
        .unwrap_or("");
    let posted = if published.is_empty() {
        s(p, "createdAt")
    } else {
        published
    };
    Ok(Job {
        title: resolve(require_str(p, "title", "deel")?, rows).trim().to_string(),
        url: format!("https://jobs.deel.com/{slug}/job-details/{id}/overview"),
        location,
        description,
        external_id: id.to_string(),
        salary,
        posted_at: parse_date(posted),
    })
}

/// "EUR 69,786 - 78,161" from `{"currencyIsoCode", "minAmount", "maxAmount"}`.
fn compensation(c: &Value) -> String {
    let amount = |k: &str| c.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0).map(thousands);
    let range = match (amount("minAmount"), amount("maxAmount")) {
        (Some(lo), Some(hi)) if lo != hi => format!("{lo} - {hi}"),
        (Some(v), _) | (None, Some(v)) => v,
        (None, None) => return String::new(),
    };
    match s(c, "currencyIsoCode") {
        "" => range,
        cur => format!("{cur} {range}"),
    }
}

fn thousands(v: f64) -> String {
    let digits = format!("{}", v.round() as i64);
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// One React Flight row: a JSON-ish line or a length-prefixed text chunk (`<id>:T<hex len>,<text>`).
enum Row {
    Json(String),
    Text(String),
}

/// Flight strings references: `"$1a"` points at row `1a`; `"$$..."` escapes a literal leading `$`.
fn resolve<'a>(v: &'a str, rows: &'a HashMap<String, Row>) -> &'a str {
    if let Some(rest) = v.strip_prefix("$$") {
        return &v[v.len() - rest.len() - 1..];
    }
    if let Some(id) = v.strip_prefix('$') {
        if let Some(Row::Text(t)) = rows.get(id) {
            return t;
        }
    }
    v
}

/// Concatenate the string arguments of every `self.__next_f.push([1, "..."])` script.
fn flight_payload(html: &str) -> String {
    const MARK: &str = "self.__next_f.push(";
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(MARK) {
        rest = &rest[i + MARK.len()..];
        let mut stream = Deserializer::from_str(rest).into_iter::<Value>();
        if let Some(Ok(Value::Array(items))) = stream.next() {
            if items.first().and_then(Value::as_i64) == Some(1) {
                if let Some(chunk) = items.get(1).and_then(Value::as_str) {
                    out.push_str(chunk);
                }
            }
        }
    }
    out
}

/// Split a Flight payload into rows keyed by id. Text rows carry a byte length and no terminating newline.
fn flight_rows(payload: &str) -> HashMap<String, Row> {
    let mut rows = HashMap::new();
    let mut rest = payload;
    while !rest.is_empty() {
        let Some(colon) = rest.find(':') else { break };
        let id = rest[..colon].trim_start_matches('\n').to_string();
        let body = &rest[colon + 1..];
        if let Some(text) = body.strip_prefix('T') {
            let Some(comma) = text.find(',') else { break };
            let Ok(len) = usize::from_str_radix(&text[..comma], 16) else {
                break;
            };
            let start = comma + 1;
            let Some(chunk) = text.get(start..start + len) else {
                break;
            };
            rows.insert(id, Row::Text(chunk.to_string()));
            rest = &text[start + len..];
        } else {
            let end = body.find('\n').unwrap_or(body.len());
            rows.insert(id, Row::Json(body[..end].to_string()));
            rest = body.get(end + 1..).unwrap_or("");
        }
    }
    rows
}

/// The `jobPostings` array and the board slug (`orgSlug`) from whichever row carries them.
fn find_postings(rows: &HashMap<String, Row>) -> Option<(Vec<Value>, Option<String>)> {
    for row in rows.values() {
        let Row::Json(raw) = row else { continue };
        if !raw.contains("\"jobPostings\"") || !(raw.starts_with('[') || raw.starts_with('{')) {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        if let Some(obj) = find_key(&value, "jobPostings") {
            let postings = obj.get("jobPostings").and_then(Value::as_array).cloned()?;
            let slug = obj
                .get("careerPageSettings")
                .map(|c| s(c, "urlSlug"))
                .filter(|v| !v.is_empty())
                .or_else(|| obj.get("orgSlug").and_then(Value::as_str))
                .map(str::to_string);
            return Some((postings, slug));
        }
    }
    None
}

/// The first object (depth-first) that has `key`.
fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(o) if o.contains_key(key) => Some(v),
        Value::Object(o) => o.values().find_map(|x| find_key(x, key)),
        Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_text_and_json_rows() {
        let rows = flight_rows("1a:T6,héllo2:[\"$\",\"x\"]\n3:{\"a\":1}\n");
        assert!(matches!(rows.get("1a"), Some(Row::Text(t)) if t == "héllo"));
        assert!(rows.contains_key("3"));
        assert_eq!(resolve("$1a", &rows), "héllo");
        assert_eq!(resolve("$$5 off", &rows), "$5 off");
        assert_eq!(resolve("plain", &rows), "plain");
    }

    #[test]
    fn formats_compensation() {
        let c: Value =
            serde_json::from_str(r#"{"currencyIsoCode":"EUR","minAmount":69786,"maxAmount":1078161}"#).expect("json");
        assert_eq!(compensation(&c), "EUR 69,786 - 1,078,161");
        assert_eq!(compensation(&Value::Null), "");
    }
}
