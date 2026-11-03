//! Oracle Cloud HCM recruitingCEJobRequisitions REST API, one keyword search at a time
//! Ported from `fetch_oracle_hcm` in backend/tracker/scrapers/adapters.py (package 4).
//!
//! Config: `api_host`, `site` (e.g. `CX_45001`), `public_host`, optional `public_prefix` (vanity sites).

use std::collections::HashSet;

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::{Error, Result};

use crate::workday::{arr, encode_query, json_of, s, search_terms, strip_html, value_str};

pub struct OracleHcm;

const PAGE: usize = 25;
const MAX_OFFSET: usize = 400;

impl Adapter for OracleHcm {
    fn name(&self) -> &'static str {
        "oracle_hcm"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let api_host = cfg.require("api_host")?;
        let site = cfg.require("site")?;
        let public_host = cfg.require("public_host")?;
        let api = format!("https://{api_host}/hcmRestApi/resources/latest/recruitingCEJobRequisitions");
        let prefix = match cfg.str("public_prefix") {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => format!("/hcmUI/CandidateExperience/en/sites/{site}"),
        };
        let mut seen: HashSet<String> = HashSet::new();
        let mut jobs = Vec::new();
        for q in search_terms(&ctx.filters.keywords, "") {
            for offset in (0..MAX_OFFSET).step_by(PAGE) {
                let kw = if q.is_empty() {
                    String::new()
                } else {
                    format!(",keyword=\"{q}\"")
                };
                let finder =
                    format!("findReqs;siteNumber={site}{kw},limit={PAGE},offset={offset},sortBy=POSTING_DATES_DESC");
                let query = encode_query(&[
                    ("onlyData", "true"),
                    ("expand", "requisitionList.secondaryLocations"),
                    ("finder", &finder),
                ]);
                let data = json_of(http.get(&format!("{api}?{query}"))?, "oracle_hcm")?;
                // (data.get("items") or [{}])[0]
                let items = arr(&data, "items").first().unwrap_or(&Value::Null);
                let batch = arr(items, "requisitionList");
                for r in batch {
                    let id = r.get("Id").map(value_str).ok_or_else(|| Error::Parse {
                        adapter: "oracle_hcm".into(),
                        message: "requisition without Id".into(),
                    })?;
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    let mut locs: Vec<&str> = Vec::new();
                    let secondary = arr(r, "secondaryLocations").iter().map(|l| s(l, "Name"));
                    for l in std::iter::once(s(r, "PrimaryLocation")).chain(secondary) {
                        if !l.is_empty() && !locs.contains(&l) {
                            locs.push(l);
                        }
                    }
                    let mut loc = locs.join("; ");
                    if s(r, "WorkplaceType").to_lowercase().contains("remote") {
                        loc.push_str("; Remote");
                    }
                    let title = s(r, "Title");
                    if !ctx.keep(title, &loc) {
                        continue;
                    }
                    let parts: Vec<&str> = [
                        "ShortDescriptionStr",
                        "ExternalQualificationsStr",
                        "ExternalResponsibilitiesStr",
                    ]
                    .iter()
                    .map(|k| s(r, k))
                    .filter(|x| !x.is_empty())
                    .collect();
                    jobs.push(Job {
                        title: title.to_string(),
                        url: format!("https://{public_host}{prefix}/job/{id}"),
                        location: loc,
                        description: strip_html(&parts.join(" ")),
                        external_id: id,
                        ..Default::default()
                    });
                }
                if batch.len() < PAGE {
                    break;
                }
            }
        }
        let mut res = FetchResult::jobs("oracle_hcm", jobs);
        res.complete = false;
        res.notes
            .push("Oracle HCM: newest 400 per title keyword; list treated as incomplete.".into());
        Ok(res)
    }
}
