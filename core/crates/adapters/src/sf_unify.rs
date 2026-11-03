//! SAP SuccessFactors "Unify" career sites
//! Ported from `fetch_sf_unify` in backend/tracker/scrapers/adapters.py (package 5).

use serde_json::{json, Value};
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::generali::text::{json_str, parse_error, unescape};

/// SuccessFactors career sites on the newer "Unify" search (results rendered by JS from a JSON endpoint).
/// Config: `host`, `locale`.
pub struct SfUnify;

impl Adapter for SfUnify {
    fn name(&self) -> &'static str {
        "sf_unify"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let host = cfg.require("host")?;
        let locale = cfg.require("locale")?;
        let url = format!("https://{host}/services/recruiting/v1/jobs");
        let mut jobs = Vec::new();
        let mut total: Option<u64> = None;
        let mut page: u64 = 0;
        while page < 100 {
            let payload = json!({
                "locale": locale, "pageNumber": page, "sortBy": "", "keywords": "", "location": "",
                "facetFilters": {}, "brand": "", "skills": [], "categoryId": 0, "alertId": "", "rcmCandidateId": "",
            });
            let data = http.post_json(&url, &payload)?.json()?;
            let empty = Vec::new();
            let results = data.get("jobSearchResult").and_then(Value::as_array).unwrap_or(&empty);
            if let Some(t) = data.get("totalJobs") {
                total = t.as_u64();
            }
            for r in results {
                let Some(j) = r.get("response") else { continue };
                let title = unescape(&json_str(j.get("unifiedStandardTitle")));
                let loc = j
                    .get("jobLocationShort")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|l| json_str(Some(l)).trim_matches([' ', ',']).to_string())
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .unwrap_or_default();
                if ctx.keep(&title, &loc) {
                    let id = match j.get("id") {
                        Some(v) if !v.is_null() => json_str(Some(v)),
                        _ => return Err(parse_error("sf_unify", "job without id")),
                    };
                    let mut slug = json_str(j.get("unifiedUrlTitle"));
                    if slug.is_empty() {
                        slug = json_str(j.get("urlTitle"));
                    }
                    jobs.push(Job {
                        title,
                        url: format!("https://{host}/job/{slug}/{id}-{locale}"),
                        location: loc,
                        external_id: id,
                        ..Default::default()
                    });
                }
            }
            page += 1;
            if results.is_empty() || total.is_some_and(|t| page * results.len() as u64 >= t) {
                break;
            }
        }
        Ok(FetchResult::jobs("sf_unify", jobs))
    }
}
