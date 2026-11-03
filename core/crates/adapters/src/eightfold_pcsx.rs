//! Eightfold PCSX sites (Microsoft): search by query and location
//! Ported from `fetch_eightfold_pcsx` in backend/tracker/scrapers/adapters.py (package 4).
//!
//! Config: `host` (API host) and `domain`. One search for "engineer" per scan-filter location (except the
//! broad "remote"/"europe"/"emea"), 10 results per page, at most 400 per location.

use std::collections::HashSet;
use std::time::Duration;

use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::{Error, Result};

use crate::workday::{arr, encode_query, json_of, s, value_str};

pub struct EightfoldPcsx;

const QUERY: &str = "engineer";
const MAX_START: u64 = 400;
/// Microsoft rate-limits bursts: pause before every request.
pub const REQUEST_DELAY: Duration = Duration::from_millis(700);

impl Adapter for EightfoldPcsx {
    fn name(&self) -> &'static str {
        "eightfold_pcsx"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        self.fetch_with_delay(http, cfg, ctx, REQUEST_DELAY)
    }
}

impl EightfoldPcsx {
    /// `fetch` with a configurable pause between requests (tests replaying fixtures pass `Duration::ZERO`).
    pub fn fetch_with_delay(
        &self,
        http: &dyn HttpClient,
        cfg: &AdapterConfig,
        ctx: &FetchContext,
        delay: Duration,
    ) -> Result<FetchResult> {
        let host = cfg.require("host")?;
        let domain = cfg.require("domain")?;
        let mut places: Vec<&str> = ctx
            .filters
            .locations
            .iter()
            .map(String::as_str)
            .filter(|l| {
                let t = l.trim().to_lowercase();
                !t.is_empty() && !["remote", "europe", "emea"].contains(&t.as_str())
            })
            .collect();
        if places.is_empty() {
            places.push("");
        }
        let mut seen: std::collections::HashSet<String> = HashSet::new();
        let mut jobs = Vec::new();
        for place in &places {
            let mut start: u64 = 0;
            while start < MAX_START {
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                }
                let st = start.to_string();
                let query = encode_query(&[
                    ("domain", domain),
                    ("query", QUERY),
                    ("location", place),
                    ("start", &st),
                ]);
                let raw = json_of(
                    http.get(&format!("https://{host}/api/pcsx/search?{query}"))?,
                    "eightfold_pcsx",
                )?;
                let data = raw.get("data").unwrap_or(&raw);
                let batch = arr(data, "positions");
                for p in batch {
                    let id = p.get("id").map(value_str).ok_or_else(|| Error::Parse {
                        adapter: "eightfold_pcsx".into(),
                        message: "position without id".into(),
                    })?;
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    let mut loc = arr(p, "locations")
                        .iter()
                        .map(|l| l.as_str().unwrap_or(""))
                        .collect::<Vec<_>>()
                        .join("; ");
                    if s(p, "workLocationOption") == "remote" {
                        loc.push_str("; Remote");
                    }
                    let title = s(p, "name");
                    if !ctx.keep(title, &loc) {
                        continue;
                    }
                    let path = match s(p, "positionUrl") {
                        "" => format!("/careers/job/{id}"),
                        u => u.to_string(),
                    };
                    jobs.push(Job {
                        title: title.to_string(),
                        url: format!("https://{host}{path}"),
                        location: loc,
                        external_id: id,
                        ..Default::default()
                    });
                }
                start += batch.len() as u64;
                let count = data.get("count").and_then(|c| c.as_u64()).unwrap_or(0);
                if batch.is_empty() || start >= count {
                    break;
                }
            }
        }
        let mut res = FetchResult::jobs("eightfold_pcsx", jobs);
        res.complete = false;
        res.notes.push(format!(
            "Eightfold PCSX: query '{QUERY}' per location ({} searches).",
            places.len()
        ));
        Ok(res)
    }
}
