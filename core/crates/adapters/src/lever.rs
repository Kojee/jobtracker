//! Lever postings API (jobs.lever.co / jobs.eu.lever.co)
//! Ported from `fetch_lever` in backend/tracker/scrapers/adapters.py (package 3).

use chrono::DateTime;
use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::{Error, Result};

use crate::ashby::util::{arr, json_of, require_str, s, strip_html};

/// Config: `org`, `eu` (bool, api.eu.lever.co).
pub struct Lever;

impl Adapter for Lever {
    fn name(&self) -> &'static str {
        "lever"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, _ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let api = if cfg.flag("eu") {
            "api.eu.lever.co"
        } else {
            "api.lever.co"
        };
        let data = json_of(
            &http.get(&format!("https://{api}/v0/postings/{org}?mode=json"))?,
            "lever",
        )?;
        let postings = data.as_array().ok_or_else(|| Error::Parse {
            adapter: "lever".into(),
            message: "expected a JSON array of postings".into(),
        })?;
        let mut jobs = Vec::new();
        for j in postings {
            let cats = j.get("categories").unwrap_or(&Value::Null);
            let mut parts = vec![s(cats, "location")];
            parts.extend(arr(cats, "allLocations").iter().map(|v| v.as_str().unwrap_or("")));
            let mut loc = parts
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            if s(j, "workplaceType") == "remote" {
                loc = format!("{loc}, Remote")
                    .trim_matches(|c| c == ',' || c == ' ')
                    .to_string();
            }
            let mut desc = match s(j, "descriptionPlain") {
                "" => strip_html(s(j, "description")),
                plain => plain.to_string(),
            };
            for lst in arr(j, "lists") {
                desc.push_str(&format!("\n\n{}\n", s(lst, "text")));
                desc.push_str(&strip_html(s(lst, "content")));
            }
            let additional = s(j, "additionalPlain");
            if !additional.is_empty() {
                desc.push_str("\n\n");
                desc.push_str(additional);
            }
            let posted_at = j
                .get("createdAt")
                .and_then(Value::as_f64)
                .filter(|ms| *ms != 0.0)
                .and_then(|ms| DateTime::from_timestamp_micros((ms * 1000.0).round() as i64));
            jobs.push(Job {
                title: require_str(j, "text", "lever")?.to_string(),
                url: s(j, "hostedUrl").to_string(),
                location: loc,
                description: desc,
                external_id: s(j, "id").to_string(),
                salary: String::new(),
                posted_at,
            });
        }
        Ok(FetchResult::jobs("lever", jobs))
    }
}
