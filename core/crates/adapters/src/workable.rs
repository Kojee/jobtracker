//! Workable public job board API
//! Ported from `fetch_workable` in backend/tracker/scrapers/adapters.py (package 3).

use serde_json::{json, Value};
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::ashby::util::{arr, json_of, parse_date, require_str, s, strip_html, truthy};

const MAX_PAGES: usize = 50;

/// Config: `org`. One listing POST per page (token pagination), one detail GET per kept job.
pub struct Workable;

impl Adapter for Workable {
    fn name(&self) -> &'static str {
        "workable"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let list_url = format!("https://apply.workable.com/api/v3/accounts/{org}/jobs");
        let mut jobs = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut payload = json!({"query": "", "location": [], "department": [], "worktype": [], "remote": []});
            if let Some(t) = &token {
                payload["token"] = Value::String(t.clone());
            }
            let data = json_of(&http.post_json(&list_url, &payload)?, "workable")?;
            for j in arr(&data, "results") {
                let title = require_str(j, "title", "workable")?;
                let loc = j.get("location").unwrap_or(&Value::Null);
                let mut parts = vec![s(loc, "city"), s(loc, "country")];
                if truthy(j.get("remote")) {
                    parts.push("Remote");
                }
                let location = parts
                    .into_iter()
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                if !ctx.keep(title, &location) {
                    continue;
                }
                let code = s(j, "shortcode");
                let detail_url = format!("https://apply.workable.com/api/v2/accounts/{org}/jobs/{code}");
                // Python swallowed any failure here (request, JSON, a null field) and left the description empty.
                let description = http
                    .get(&detail_url)
                    .ok()
                    .and_then(|r| json_of(&r, "workable").ok())
                    .and_then(|d| detail_text(&d))
                    .unwrap_or_default();
                jobs.push(Job {
                    title: title.to_string(),
                    url: format!("https://apply.workable.com/{org}/j/{code}/"),
                    location,
                    description,
                    external_id: code.to_string(),
                    salary: String::new(),
                    posted_at: parse_date(s(j, "published")),
                });
            }
            token = match data.get("nextPage") {
                Some(Value::String(t)) if !t.is_empty() => Some(t.clone()),
                Some(v) if truthy(Some(v)) => Some(v.to_string()),
                _ => None,
            };
            if token.is_none() {
                break;
            }
        }
        Ok(FetchResult::jobs("workable", jobs))
    }
}

/// `strip_html(description + "\n" + requirements + "\n" + benefits)`; `None` where Python raised (a field
/// present but not a string).
fn detail_text(d: &Value) -> Option<String> {
    let mut parts = Vec::new();
    for key in ["description", "requirements", "benefits"] {
        match d.get(key) {
            None => parts.push(""),
            Some(Value::String(v)) => parts.push(v.as_str()),
            Some(_) => return None,
        }
    }
    Some(strip_html(&parts.join("\n")))
}
