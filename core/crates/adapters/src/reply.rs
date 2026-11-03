//! Reply job search page
//! Ported from `fetch_reply` in backend/tracker/scrapers/adapters.py (package 5).

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::generali::text::{json_str, quote_plus};

/// Reply's job search is a React app over a JSON API (10 per page, pages from 0). Config: `country`.
pub struct Reply;

impl Adapter for Reply {
    fn name(&self) -> &'static str {
        "reply"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let country = cfg.require("country")?;
        let mut jobs = Vec::new();
        let mut total: Option<u64> = None;
        let mut page: u64 = 0;
        while page < 100 {
            let url = format!(
                "https://api.reply.com/api/search-jobpost?country={}&page={page}",
                quote_plus(country)
            );
            let data = http.get(&url)?.json()?;
            let empty = Vec::new();
            let items = data.get("items").and_then(Value::as_array).unwrap_or(&empty);
            if let Some(t) = data.get("total").and_then(|t| t.get("value")) {
                total = t.as_u64();
            }
            for j in items {
                let cities: Vec<String> = j
                    .get("city")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|c| json_str(c.get("label"))).collect())
                    .unwrap_or_default();
                let mut loc = cities.join(", ");
                if loc.is_empty() {
                    loc = json_str(j.get("country").and_then(|c| c.get("label")));
                }
                let title = json_str(j.get("title"));
                if ctx.keep(&title, &loc) {
                    jobs.push(Job {
                        url: json_str(j.get("external_job_link")),
                        title,
                        location: loc,
                        external_id: json_str(j.get("id")),
                        ..Default::default()
                    });
                }
            }
            page += 1;
            if items.is_empty() || total.is_some_and(|t| page * 10 >= t) {
                break;
            }
        }
        Ok(FetchResult::jobs("reply", jobs))
    }
}
