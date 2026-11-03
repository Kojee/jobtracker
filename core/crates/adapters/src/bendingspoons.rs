//! jobs.bendingspoons.com (Next.js __NEXT_DATA__)
//! Ported from `fetch_bendingspoons` and `_next_data` in backend/tracker/scrapers/adapters.py (package 5).

use regex::Regex;
use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::generali::text::{json_str, parse_error, strip_html, truthy};

/// The page's `__NEXT_DATA__` JSON, or an empty object when the script tag is missing.
fn next_data(html: &str) -> Result<Value> {
    let re = Regex::new(r#"(?s)<script id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).expect("static regex");
    match re.captures(html) {
        Some(m) => {
            serde_json::from_str(&m[1]).map_err(|e| parse_error("bendingspoons", &format!("__NEXT_DATA__: {e}")))
        }
        None => Ok(Value::Object(Default::default())),
    }
}

/// jobs.bendingspoons.com is a Next.js page with the full job list in `__NEXT_DATA__`. No config keys.
pub struct BendingSpoons;

impl Adapter for BendingSpoons {
    fn name(&self) -> &'static str {
        "bendingspoons"
    }

    fn fetch(&self, http: &dyn HttpClient, _cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let data = next_data(&http.get("https://jobs.bendingspoons.com/")?.body)?;
        let empty = Vec::new();
        let list = data
            .get("props")
            .and_then(|p| p.get("pageProps"))
            .and_then(|p| p.get("list"))
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        let mut jobs = Vec::new();
        for j in list {
            let active = match j.get("status") {
                None => true,
                Some(v) => v.as_str() == Some("active"),
            };
            if truthy(j.get("isEvent")) || !active {
                continue;
            }
            let mut locs: Vec<String> = j
                .get("officeLocations")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|o| json_str(o.get("title"))).collect())
                .unwrap_or_default();
            if truthy(j.get("availableAsRemoteInDefaultCountries")) {
                locs.push("Remote".into());
            }
            let loc = locs
                .into_iter()
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            let title = json_str(j.get("jobTitle"));
            if !ctx.keep(&title, &loc) {
                continue;
            }
            let mut parts = vec![json_str(j.get("highLevelDescription"))];
            if let Some(a) = j.get("responsibilities").and_then(Value::as_array) {
                parts.extend(a.iter().map(|r| json_str(Some(r))));
            }
            if let Some(a) = j.get("requirements").and_then(Value::as_array) {
                parts.extend(
                    a.iter()
                        .filter(|r| r.is_object())
                        .map(|r| format!("{}: {}", json_str(r.get("title")), json_str(r.get("description")))),
                );
            }
            let id = match j.get("id") {
                Some(v) if !v.is_null() => json_str(Some(v)),
                _ => return Err(parse_error("bendingspoons", "job without id")),
            };
            jobs.push(Job {
                title,
                url: format!("https://jobs.bendingspoons.com/positions/{id}"),
                location: loc,
                description: strip_html(&parts.join("\n")),
                external_id: id,
                ..Default::default()
            });
        }
        Ok(FetchResult::jobs("bendingspoons", jobs))
    }
}
