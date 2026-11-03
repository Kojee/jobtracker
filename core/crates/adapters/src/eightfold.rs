//! Eightfold explore sites (/api/apply/v2/jobs)
//! Ported from `fetch_eightfold` in backend/tracker/scrapers/adapters.py (package 4).
//!
//! Config: `host` (careers host) and `domain` (the API's `domain` parameter). 10 positions per page.

use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::workday::{arr, encode_query, json_of, s, truthy, value_str};

pub struct Eightfold;

const MAX_START: u64 = 3000;

impl Adapter for Eightfold {
    fn name(&self) -> &'static str {
        "eightfold"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let host = cfg.require("host")?;
        let domain = cfg.require("domain")?;
        let mut jobs = Vec::new();
        let mut start: u64 = 0;
        let mut total: Option<u64> = None;
        while start < MAX_START {
            let st = start.to_string();
            let query = encode_query(&[("domain", domain), ("start", &st), ("num", "10")]);
            let data = json_of(
                http.get(&format!("https://{host}/api/apply/v2/jobs?{query}"))?,
                "eightfold",
            )?;
            let total_count = *total.get_or_insert_with(|| data.get("count").and_then(|c| c.as_u64()).unwrap_or(0));
            let batch = arr(&data, "positions");
            for p in batch {
                let locs: Vec<&str> = match p.get("locations").filter(|v| truthy(v)).and_then(|v| v.as_array()) {
                    Some(a) => a.iter().filter_map(|l| l.as_str()).collect(),
                    None => vec![s(p, "location")],
                };
                let mut loc = locs
                    .into_iter()
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("; ");
                if s(p, "work_location_option") == "remote" {
                    loc.push_str("; Remote");
                }
                let title = s(p, "name");
                if !ctx.keep(title, &loc) {
                    continue;
                }
                let url = match s(p, "canonicalPositionUrl") {
                    "" => format!(
                        "https://{host}/careers/job/{}",
                        value_str(p.get("id").unwrap_or(&serde_json::Value::Null))
                    ),
                    u => u.to_string(),
                };
                jobs.push(Job {
                    title: title.to_string(),
                    url,
                    location: loc,
                    external_id: p.get("id").map(value_str).unwrap_or_default(),
                    ..Default::default()
                });
            }
            start += batch.len() as u64;
            if batch.is_empty() || start >= total_count {
                break;
            }
        }
        let total = total.unwrap_or(0);
        let mut res = FetchResult::jobs("eightfold", jobs);
        res.complete = total > 0 && start >= total;
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use types::filters::ScanFilters;
    use types::fixtures::StaticClient;

    /// The only recorded fixture (Netflix) hit a 429, so the happy path is pinned here: paging by `start`,
    /// `count` read from the first page, location joining, the job URL fallback and the `complete` flag.
    #[test]
    fn pages_until_count_and_marks_complete() {
        let page = |start: u32| {
            format!("https://explore.jobs.acme.com/api/apply/v2/jobs?domain=acme.com&start={start}&num=10")
        };
        let first: Vec<_> = (0..10)
            .map(|i| {
                json!({"id": i, "name": format!("Engineer {i}"), "locations": ["Berlin, Germany"],
                            "canonicalPositionUrl": format!("https://explore.jobs.acme.com/careers/job/{i}?x=1")})
            })
            .collect();
        let client = StaticClient::default()
            .with(&page(0), &json!({"count": 12, "positions": first}).to_string())
            .with(
                &page(10),
                &json!({"count": 99, "positions": [
                    {"id": 10, "name": "Designer", "location": "Rome"},
                    {"id": 11, "name": "Remote Engineer", "locations": [], "location": "Dublin, Ireland",
                     "work_location_option": "remote"}
                ]})
                .to_string(),
            );
        let cfg = AdapterConfig::new()
            .with("host", "explore.jobs.acme.com")
            .with("domain", "acme.com");
        let ctx = FetchContext {
            filters: ScanFilters {
                keywords: vec!["engineer".into()],
                ..Default::default()
            },
        };
        let res = Eightfold.fetch(&client, &cfg, &ctx).unwrap();
        assert_eq!(res.adapter, "eightfold");
        assert!(res.complete);
        let jobs = res.jobs.unwrap();
        assert_eq!(jobs.len(), 11);
        assert_eq!(jobs[0].url, "https://explore.jobs.acme.com/careers/job/0?x=1");
        assert_eq!(jobs[0].location, "Berlin, Germany");
        assert_eq!(jobs[0].external_id, "0");
        assert_eq!(jobs[10].url, "https://explore.jobs.acme.com/careers/job/11");
        assert_eq!(jobs[10].location, "Dublin, Ireland; Remote");
    }
}
