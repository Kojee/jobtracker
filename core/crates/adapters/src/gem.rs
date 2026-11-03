//! Gem job boards (jobs.gem.com). New in the port: replaces the Playwright fallback for Transluce.
//!
//! The board page is a JavaScript shell; the postings come from Gem's public job board API
//! `https://api.gem.com/job_board/v0/<org>/job_posts/`, a single unpaginated JSON array shaped like
//! Greenhouse's (`title`, `absolute_url`, `content` HTML, `location.name`, `offices[]`, `location_type`,
//! `first_published_at`).

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::{Error, Result};

use crate::ashby::util::{arr, dedup_join, json_of, parse_date, require_str, s, strip_html};

/// Config: `org`.
pub struct Gem;

impl Adapter for Gem {
    fn name(&self) -> &'static str {
        "gem"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, _ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let url = format!("https://api.gem.com/job_board/v0/{org}/job_posts/");
        let data = json_of(&http.get(&url)?, "gem")?;
        let posts = data.as_array().ok_or_else(|| Error::Parse {
            adapter: "gem".into(),
            message: format!("{url}: expected a JSON array of job posts"),
        })?;
        let mut jobs = Vec::new();
        for j in posts {
            let mut parts = vec![s(j.get("location").unwrap_or(&Value::Null), "name").to_string()];
            for o in arr(j, "offices") {
                match s(o.get("location").unwrap_or(&Value::Null), "name") {
                    "" => parts.push(s(o, "name").to_string()),
                    name => parts.push(name.to_string()),
                }
            }
            if s(j, "location_type") == "remote" {
                parts.push("Remote".into());
            }
            let posted = match s(j, "first_published_at") {
                "" => s(j, "created_at"),
                p => p,
            };
            let description = match strip_html(s(j, "content")) {
                d if d.is_empty() => s(j, "content_plain").to_string(),
                d => d,
            };
            let id = s(j, "id");
            let url = match s(j, "absolute_url") {
                "" => format!("https://jobs.gem.com/{org}/{id}"),
                u => u.to_string(),
            };
            jobs.push(Job {
                title: require_str(j, "title", "gem")?.trim().to_string(),
                url,
                location: dedup_join(parts),
                description,
                external_id: id.to_string(),
                salary: String::new(),
                posted_at: parse_date(posted),
            });
        }
        Ok(FetchResult::jobs("gem", jobs))
    }
}
