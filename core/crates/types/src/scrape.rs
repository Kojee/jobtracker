//! Types flowing through the scrape pipeline: what an adapter returns and how the registry describes one.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::filters::ScanFilters;
use crate::http::HttpClient;

/// One posting as an adapter (or the agent, through `apply_scan`) reports it.
/// `salary` is only filled by adapters whose API exposes compensation (Ashby).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Job {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub external_id: String,
    #[serde(default)]
    pub salary: String,
    /// Publication date when the ATS exposes one.
    #[serde(default, with = "crate::scrape::opt_datetime")]
    #[schemars(with = "Option<String>")]
    pub posted_at: Option<DateTime<Utc>>,
}

/// What fetching a careers page produced.
/// `jobs: Some(..)` means the page was parsed (ATS adapters). `None` means a generic page: `html` and `text`
/// are saved as a snapshot for the agent to read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FetchResult {
    /// Adapter name as stored on `Company.adapter` and `Snapshot.adapter`.
    pub adapter: String,
    pub jobs: Option<Vec<Job>>,
    pub html: String,
    /// Readable rendering of `html` with links written as `[anchor](absolute url)`.
    pub text: String,
    /// Whether `jobs` is believed to be the company's full list of openings. When true, open positions not in
    /// the list are closed by the upsert.
    pub complete: bool,
    pub notes: Vec<String>,
}

impl FetchResult {
    pub fn jobs(adapter: &str, jobs: Vec<Job>) -> Self {
        FetchResult {
            adapter: adapter.to_string(),
            jobs: Some(jobs),
            complete: true,
            ..Default::default()
        }
    }

    pub fn page(adapter: &str, html: String, text: String) -> Self {
        FetchResult {
            adapter: adapter.to_string(),
            html,
            text,
            complete: false,
            ..Default::default()
        }
    }
}

/// Adapter configuration extracted from the careers URL by `detect_adapter`, e.g. `{"org": "acme"}` for
/// Ashby or `{"tenant": "acme", "host": "...", "site": "External"}` for Workday. Values are strings or
/// booleans; the keys each adapter expects are documented on the adapter.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdapterConfig(pub Map<String, Value>);

impl AdapterConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_string(), value.into());
        self
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }

    pub fn require(&self, key: &str) -> crate::Result<&str> {
        self.str(key)
            .ok_or_else(|| crate::Error::Invalid(format!("adapter config is missing `{key}`")))
    }

    pub fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
}

/// Everything an adapter may need besides its config: the user's scan filters (adapters that search by
/// keyword or location, such as Workday and Oracle HCM, drive their queries from these) and the keep
/// predicate used to drop postings early on paginated sites.
#[derive(Debug, Clone, Default)]
pub struct FetchContext {
    pub filters: ScanFilters,
}

impl FetchContext {
    /// Whether a (title, location) pair passes the user's filters. Adapters that page through large
    /// listings call this to stop early; the upsert applies the same filters again anyway.
    pub fn keep(&self, title: &str, location: &str) -> bool {
        self.filters.passes(title, location)
    }
}

/// An ATS or site adapter. One implementation per module in `crates/adapters`.
pub trait Adapter: Send + Sync {
    /// Name stored on companies and snapshots (`ashby`, `workday`, `html-paged`, ...).
    fn name(&self) -> &'static str;

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> crate::Result<FetchResult>;
}

/// Serde helper: `posted_at` is an RFC 3339 string or absent; the Python app also wrote `""` for unknown.
pub mod opt_datetime {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<DateTime<Utc>>, s: S) -> std::result::Result<S::Ok, S::Error> {
        match v {
            Some(dt) => s.serialize_str(&dt.to_rfc3339()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<DateTime<Utc>>, D::Error> {
        let raw: Option<String> = Option::deserialize(d)?;
        match raw.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(s) => parse_loose_datetime(s)
                .map(Some)
                .ok_or_else(|| serde::de::Error::custom(format!("bad datetime {s}"))),
        }
    }

    /// Accepts RFC 3339, `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM:SS` (naive, taken as UTC) and `YYYY-MM-DD HH:MM:SS`.
    pub fn parse_loose_datetime(s: &str) -> Option<DateTime<Utc>> {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return Some(dt.with_timezone(&Utc));
        }
        for fmt in [
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S",
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S",
        ] {
            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
                return Some(naive.and_utc());
            }
        }
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()
            .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_deserialises_from_agent_json_with_missing_fields() {
        let j: Job = serde_json::from_str(r#"{"title": "Engineer", "url": "https://x/1"}"#).unwrap();
        assert_eq!(j.location, "");
        assert!(j.posted_at.is_none());
        let j: Job = serde_json::from_str(r#"{"title": "E", "url": "u", "posted_at": "2025-10-01"}"#).unwrap();
        assert_eq!(j.posted_at.unwrap().to_rfc3339(), "2025-10-01T00:00:00+00:00");
        let j: Job = serde_json::from_str(r#"{"title": "E", "url": "u", "posted_at": ""}"#).unwrap();
        assert!(j.posted_at.is_none());
    }

    #[test]
    fn adapter_config_accessors() {
        let cfg = AdapterConfig::new().with("org", "acme").with("eu", true);
        assert_eq!(cfg.require("org").unwrap(), "acme");
        assert!(cfg.flag("eu"));
        assert!(cfg.require("missing").is_err());
    }
}
