//! Greenhouse job board API (boards-api.greenhouse.io, .eu variant)
//! Ported from `fetch_greenhouse` in backend/tracker/scrapers/adapters.py (package 3).

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::ashby::util::{arr, dedup_join, json_of, parse_date, require_str, s, strip_html, unescape};

/// Config: `org`, `eu` (bool, boards-api.eu.greenhouse.io).
pub struct Greenhouse;

impl Adapter for Greenhouse {
    fn name(&self) -> &'static str {
        "greenhouse"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, _ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let base = if cfg.flag("eu") {
            "https://boards-api.eu.greenhouse.io"
        } else {
            "https://boards-api.greenhouse.io"
        };
        let data = json_of(
            &http.get(&format!("{base}/v1/boards/{org}/jobs?content=true"))?,
            "greenhouse",
        )?;
        let mut jobs = Vec::new();
        for j in arr(&data, "jobs") {
            // Greenhouse boards often put the work mode in `location` ("Hybrid") and the city in `offices`.
            let mut parts = vec![s(j.get("location").unwrap_or(&Value::Null), "name").to_string()];
            parts.extend(arr(j, "offices").iter().map(|o| s(o, "name").to_string()));
            let external_id = match j.get("id") {
                Some(Value::String(id)) => id.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            jobs.push(Job {
                title: require_str(j, "title", "greenhouse")?.to_string(),
                url: s(j, "absolute_url").to_string(),
                location: dedup_join(parts),
                description: strip_html(&unescape(s(j, "content"))),
                external_id,
                salary: String::new(),
                posted_at: parse_date(s(j, "first_published")),
            });
        }
        Ok(FetchResult::jobs("greenhouse", jobs))
    }
}
