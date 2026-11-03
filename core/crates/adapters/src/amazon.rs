//! amazon.jobs search API
//! Ported from `fetch_amazon` in backend/tracker/scrapers/adapters.py (package 4).
//!
//! No config. One search per title keyword ("software engineer" without keywords), newest 500 each.

use std::collections::HashSet;

use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::workday::{arr, encode_query, json_of, s, search_terms, strip_html, truthy, value_str};

pub struct Amazon;

const PAGE: usize = 100;
const MAX_OFFSET: usize = 500;

/// ISO 3166 alpha-3 country codes the job APIs return, expanded so location filters can match names.
pub const ISO3: &[(&str, &str)] = &[
    ("DEU", "Germany"),
    ("IRL", "Ireland"),
    ("POL", "Poland"),
    ("NLD", "Netherlands"),
    ("SWE", "Sweden"),
    ("GBR", "United Kingdom"),
    ("CHE", "Switzerland"),
    ("FRA", "France"),
    ("ESP", "Spain"),
    ("ITA", "Italy"),
    ("AUT", "Austria"),
    ("BEL", "Belgium"),
    ("DNK", "Denmark"),
    ("FIN", "Finland"),
    ("NOR", "Norway"),
    ("PRT", "Portugal"),
    ("CZE", "Czech Republic"),
    ("ROU", "Romania"),
    ("LUX", "Luxembourg"),
    ("USA", "United States"),
    ("CAN", "Canada"),
    ("AUS", "Australia"),
    ("IND", "India"),
    ("JPN", "Japan"),
    ("SGP", "Singapore"),
    ("CHN", "China"),
    ("BRA", "Brazil"),
    ("MEX", "Mexico"),
    ("ISR", "Israel"),
    ("ZAF", "South Africa"),
    ("KOR", "South Korea"),
    ("ARE", "United Arab Emirates"),
    ("SAU", "Saudi Arabia"),
    ("NZL", "New Zealand"),
    ("CRI", "Costa Rica"),
];

/// `ISO3.get(code, code)`.
pub fn country_name(code: &str) -> &str {
    ISO3.iter().find(|(c, _)| *c == code).map(|(_, n)| *n).unwrap_or(code)
}

impl Adapter for Amazon {
    fn name(&self) -> &'static str {
        "amazon"
    }

    fn fetch(&self, http: &dyn HttpClient, _cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut jobs = Vec::new();
        for q in search_terms(&ctx.filters.keywords, "software engineer") {
            for offset in (0..MAX_OFFSET).step_by(PAGE) {
                let (limit, off) = (PAGE.to_string(), offset.to_string());
                let query = encode_query(&[
                    ("base_query", &q),
                    ("result_limit", &limit),
                    ("offset", &off),
                    ("sort", "recent"),
                ]);
                let url = format!("https://www.amazon.jobs/en/search.json?{query}");
                let data = json_of(http.get(&url)?, "amazon")?;
                let batch = arr(&data, "jobs");
                for j in batch {
                    let jid = match j.get("id_icims").filter(|v| truthy(v)) {
                        Some(v) => value_str(v),
                        None => value_str(j.get("job_path").unwrap_or(&Value::Null)),
                    };
                    if !seen.insert(jid.clone()) {
                        continue;
                    }
                    let country = country_name(s(j, "country_code"));
                    let place = match s(j, "normalized_location") {
                        "" => s(j, "location"),
                        l => l,
                    };
                    let loc = [place, country]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let title = s(j, "title");
                    if !ctx.keep(title, &loc) {
                        continue;
                    }
                    let parts = [
                        s(j, "description").to_string(),
                        format!("Basic qualifications:\n{}", s(j, "basic_qualifications")),
                        format!("Preferred qualifications:\n{}", s(j, "preferred_qualifications")),
                    ];
                    let desc = parts
                        .iter()
                        .filter(|x| !x.trim().is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    jobs.push(Job {
                        title: title.to_string(),
                        url: format!("https://www.amazon.jobs{}", s(j, "job_path")),
                        location: loc,
                        description: strip_html(&desc),
                        external_id: jid,
                        ..Default::default()
                    });
                }
                if batch.len() < PAGE {
                    break;
                }
            }
        }
        let mut res = FetchResult::jobs("amazon", jobs);
        res.complete = false;
        res.notes
            .push("Amazon: searched per title keyword, newest 500 per keyword; list treated as incomplete.".into());
        Ok(res)
    }
}
