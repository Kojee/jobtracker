//! SmartRecruiters public postings API
//! Ported from `fetch_smartrecruiters` in backend/tracker/scrapers/adapters.py (package 3).

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::ashby::util::{arr, json_of, parse_date, require_str, s, strip_html, truthy};

const PAGE: usize = 100;
const MAX_OFFSET: usize = 2000;

/// Config: `org`. Pages of 100 postings, one detail GET per kept job.
pub struct SmartRecruiters;

impl Adapter for SmartRecruiters {
    fn name(&self) -> &'static str {
        "smartrecruiters"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let org = cfg.require("org")?;
        let mut jobs = Vec::new();
        let mut offset = 0;
        while offset < MAX_OFFSET {
            let url =
                format!("https://api.smartrecruiters.com/v1/companies/{org}/postings?limit={PAGE}&offset={offset}");
            let data = json_of(&http.get(&url)?, "smartrecruiters")?;
            let content = arr(&data, "content");
            for j in content {
                let title = require_str(j, "name", "smartrecruiters")?;
                let id = require_str(j, "id", "smartrecruiters")?;
                let loc = j.get("location").unwrap_or(&Value::Null);
                let mut parts = vec![s(loc, "city"), s(loc, "country")];
                if truthy(loc.get("remote")) {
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
                // Python swallowed detail failures and left the description empty.
                let description = http
                    .get(&format!(
                        "https://api.smartrecruiters.com/v1/companies/{org}/postings/{id}"
                    ))
                    .ok()
                    .and_then(|r| json_of(&r, "smartrecruiters").ok())
                    .map(|d| sections_text(&d))
                    .unwrap_or_default();
                jobs.push(Job {
                    title: title.to_string(),
                    url: format!("https://jobs.smartrecruiters.com/{org}/{id}"),
                    location,
                    description,
                    external_id: id.to_string(),
                    salary: String::new(),
                    // Not in the Python adapter: the listing carries `releasedDate` (publication date).
                    posted_at: parse_date(s(j, "releasedDate")),
                });
            }
            offset += PAGE;
            if content.len() < PAGE {
                break;
            }
        }
        Ok(FetchResult::jobs("smartrecruiters", jobs))
    }
}

/// `jobAd.sections` values (companyDescription, jobDescription, qualifications, additionalInformation) as text.
fn sections_text(d: &Value) -> String {
    let Some(secs) = d
        .get("jobAd")
        .and_then(|a| a.get("sections"))
        .and_then(Value::as_object)
    else {
        return String::new();
    };
    // serde_json maps are sorted; restore the API's (and Python's) section order first.
    const ORDER: [&str; 4] = [
        "companyDescription",
        "jobDescription",
        "qualifications",
        "additionalInformation",
    ];
    let known = ORDER.iter().filter_map(|k| secs.get(*k));
    let rest = secs
        .iter()
        .filter(|(k, _)| !ORDER.contains(&k.as_str()))
        .map(|(_, v)| v);
    known
        .chain(rest)
        .filter(|v| v.is_object())
        .map(|v| strip_html(s(v, "text")))
        .collect::<Vec<_>>()
        .join("\n\n")
}
