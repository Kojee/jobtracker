//! Allibo joblink connector widget
//! Ported from `fetch_allibo` in backend/tracker/scrapers/adapters.py (package 5).

use regex::Regex;
use serde_json::Value;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::generali::text::{json_str, strip_html};

/// Allibo ATS widget: the connector URL embedded in the careers page returns every ad as JSON. Config: `url`.
pub struct Allibo;

impl Adapter for Allibo {
    fn name(&self) -> &'static str {
        "allibo"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let data = http.get(cfg.require("url")?)?.json()?;
        let ws = Regex::new(r"\s+").expect("static regex");
        let id_re = Regex::new(r"[?&]ID=(\d+)").expect("static regex");
        let empty = Vec::new();
        let ads = data
            .get("Content")
            .and_then(|c| c.get("WidgetData"))
            .and_then(|w| w.get("AdsList"))
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        let mut jobs = Vec::new();
        for j in ads {
            let loc = ws
                .replace_all(&strip_html(&json_str(j.get("JobLocation"))), " ")
                .trim()
                .to_string();
            let title = json_str(j.get("Title"));
            if ctx.keep(&title, &loc) {
                let link = json_str(j.get("DetailLink"));
                let external_id = id_re.captures(&link).map(|m| m[1].to_string()).unwrap_or_default();
                jobs.push(Job {
                    title,
                    url: link,
                    location: loc,
                    external_id,
                    ..Default::default()
                });
            }
        }
        Ok(FetchResult::jobs("allibo", jobs))
    }
}
