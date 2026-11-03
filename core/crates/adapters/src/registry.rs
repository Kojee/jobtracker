//! `detect_adapter`: careers URL -> (adapter name, config). Ported line by line from the Python version.
//! The `html` result means "no ATS recognised": `scrape::fetch_company_listing` then handles generic pages,
//! pagination placeholders (`{page}`, `{offset:N}`) and embedded ATS boards.

use std::collections::HashMap;

use regex::Regex;
use serde_json::Value;
use types::scrape::{Adapter, AdapterConfig};
use url::Url;

#[derive(Debug, Clone, PartialEq)]
pub struct Detected {
    pub adapter: String,
    pub config: AdapterConfig,
}

impl Detected {
    fn new(adapter: &str, config: AdapterConfig) -> Self {
        Detected {
            adapter: adapter.to_string(),
            config,
        }
    }
}

/// Oracle HCM sites that hide their API host behind a vanity domain.
pub fn oracle_hcm_sites() -> HashMap<&'static str, AdapterConfig> {
    HashMap::from([(
        "careers.oracle.com",
        AdapterConfig::new()
            .with("api_host", "eeho.fa.us2.oraclecloud.com")
            .with("site", "CX_45001")
            .with("public_host", "careers.oracle.com")
            .with("public_prefix", "/en/sites/jobsearch"),
    )])
}

/// Eightfold "explore" sites: host -> domain param.
pub const EIGHTFOLD_DOMAINS: &[(&str, &str)] = &[("explore.jobs.netflix.net", "netflix.com")];
/// Newer Eightfold "PCSX" sites (search by query + location): host -> domain param.
pub const EIGHTFOLD_PCSX: &[(&str, &str)] = &[
    ("apply.careers.microsoft.com", "microsoft.com"),
    ("jobs.careers.microsoft.com", "microsoft.com"),
];
/// SuccessFactors "Unify" sites: host -> locale.
pub const SF_UNIFY_SITES: &[(&str, &str)] = &[("jobs.pirelli.com", "en_GB")];

fn lookup(table: &[(&'static str, &'static str)], host: &str) -> Option<&'static str> {
    table.iter().find(|(h, _)| *h == host).map(|(_, v)| *v)
}

pub fn detect_adapter(raw: &str) -> Detected {
    let html = || Detected::new("html", AdapterConfig::new());
    let Ok(u) = Url::parse(raw.trim()) else { return html() };
    let host = u.host_str().unwrap_or("").to_lowercase();
    let path: Vec<&str> = u.path().split('/').filter(|p| !p.is_empty()).collect();
    let query: HashMap<String, String> = u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let first = path.first().copied();

    if host.ends_with("ashbyhq.com") {
        if let Some(org) = first {
            return Detected::new("ashby", AdapterConfig::new().with("org", org));
        }
    }
    if host.ends_with("lever.co") {
        if let Some(org) = first {
            return Detected::new(
                "lever",
                AdapterConfig::new()
                    .with("org", org)
                    .with("eu", host.starts_with("jobs.eu.")),
            );
        }
    }
    if [
        "boards.greenhouse.io",
        "job-boards.greenhouse.io",
        "boards.eu.greenhouse.io",
        "job-boards.eu.greenhouse.io",
    ]
    .contains(&host.as_str())
    {
        if let Some(org) = first {
            return Detected::new(
                "greenhouse",
                AdapterConfig::new().with("org", org).with("eu", host.contains(".eu")),
            );
        }
    }
    if host.ends_with("apply.workable.com") {
        if let Some(org) = first {
            return Detected::new("workable", AdapterConfig::new().with("org", org));
        }
    }
    if host.ends_with("smartrecruiters.com") && (host.starts_with("careers.") || host.starts_with("jobs.")) {
        if let Some(org) = first {
            return Detected::new("smartrecruiters", AdapterConfig::new().with("org", org));
        }
    }
    // Deel job boards: https://jobs.deel.com/<org> or https://jobs.deel.com/job-boards/<org>
    if host == "jobs.deel.com" {
        let org = match path.as_slice() {
            ["job-boards", org, ..] => Some(*org),
            [org, ..] => Some(*org),
            _ => None,
        };
        if let Some(org) = org {
            return Detected::new("deel", AdapterConfig::new().with("org", org));
        }
    }
    // Gem job boards: https://jobs.gem.com/<org>
    if host == "jobs.gem.com" {
        if let Some(org) = first {
            return Detected::new("gem", AdapterConfig::new().with("org", org));
        }
    }
    if let Some(cfg) = oracle_hcm_sites().get(host.as_str()) {
        return Detected::new("oracle_hcm", cfg.clone());
    }
    let site_re = Regex::new(r"/sites/(CX_\d+)").unwrap();
    if host.ends_with(".oraclecloud.com") {
        if let Some(m) = site_re.captures(u.path()) {
            return Detected::new(
                "oracle_hcm",
                AdapterConfig::new()
                    .with("api_host", host.as_str())
                    .with("site", &m[1])
                    .with("public_host", host.as_str()),
            );
        }
    }
    if host.ends_with("amazon.jobs") {
        return Detected::new("amazon", AdapterConfig::new());
    }
    if let Some(domain) = lookup(EIGHTFOLD_PCSX, &host) {
        let api_host = if host.contains("microsoft") {
            "apply.careers.microsoft.com"
        } else {
            host.as_str()
        };
        return Detected::new(
            "eightfold_pcsx",
            AdapterConfig::new().with("host", api_host).with("domain", domain),
        );
    }
    if host.starts_with("explore.jobs.")
        || lookup(EIGHTFOLD_DOMAINS, &host).is_some()
        || u.path().contains("/api/apply/v2/jobs")
    {
        let domain = query
            .get("domain")
            .cloned()
            .or_else(|| lookup(EIGHTFOLD_DOMAINS, &host).map(str::to_string))
            .unwrap_or_else(|| host.splitn(3, '.').nth(2).unwrap_or(&host).to_string());
        return Detected::new(
            "eightfold",
            AdapterConfig::new().with("host", host.as_str()).with("domain", domain),
        );
    }
    if host == "www.reply.com" && u.path().contains("job-search") {
        let country = query.get("country").cloned().unwrap_or_else(|| "it".into());
        return Detected::new("reply", AdapterConfig::new().with("country", country));
    }
    if host == "gogenerali.com" {
        return Detected::new("generali", AdapterConfig::new());
    }
    if host == "joblink.allibo.com" && u.path().contains("connector.aspx") {
        return Detected::new("allibo", AdapterConfig::new().with("url", raw.trim()));
    }
    if host.ends_with(".intervieweb.it") && u.path().contains("career") {
        return Detected::new("intervieweb", AdapterConfig::new().with("url", raw.trim()));
    }
    if host == "jobs.bendingspoons.com" {
        return Detected::new("bendingspoons", AdapterConfig::new());
    }
    if let Some(locale) = lookup(SF_UNIFY_SITES, &host) {
        return Detected::new(
            "sf_unify",
            AdapterConfig::new().with("host", host.as_str()).with("locale", locale),
        );
    }
    let wd_re = Regex::new(r"^([a-z0-9-]+)\.(wd\d+)\.myworkdayjobs\.com$").unwrap();
    if let Some(m) = wd_re.captures(&host) {
        if let Some(first) = first {
            let locales = ["en-us", "en-gb", "de-de", "fr-fr", "en", "de"];
            let site = if locales.contains(&first.to_lowercase().as_str()) && path.len() > 1 {
                path[1]
            } else {
                first
            };
            return Detected::new(
                "workday",
                AdapterConfig::new()
                    .with("tenant", &m[1])
                    .with("host", host.as_str())
                    .with("site", site),
            );
        }
    }
    html()
}

/// The adapter implementation for a detected name. `None` for `html` (handled by `scrape`).
pub fn adapter_for(name: &str) -> Option<Box<dyn Adapter>> {
    Some(match name {
        "ashby" => Box::new(crate::ashby::Ashby),
        "lever" => Box::new(crate::lever::Lever),
        "greenhouse" => Box::new(crate::greenhouse::Greenhouse),
        "workable" => Box::new(crate::workable::Workable),
        "smartrecruiters" => Box::new(crate::smartrecruiters::SmartRecruiters),
        "deel" => Box::new(crate::deel::Deel),
        "gem" => Box::new(crate::gem::Gem),
        "workday" => Box::new(crate::workday::Workday),
        "oracle_hcm" => Box::new(crate::oracle_hcm::OracleHcm),
        "amazon" => Box::new(crate::amazon::Amazon),
        "eightfold" => Box::new(crate::eightfold::Eightfold),
        "eightfold_pcsx" => Box::new(crate::eightfold_pcsx::EightfoldPcsx),
        "reply" => Box::new(crate::reply::Reply),
        "generali" => Box::new(crate::generali::Generali),
        "allibo" => Box::new(crate::allibo::Allibo),
        "intervieweb" => Box::new(crate::intervieweb::Intervieweb),
        "bendingspoons" => Box::new(crate::bendingspoons::BendingSpoons),
        "sf_unify" => Box::new(crate::sf_unify::SfUnify),
        _ => return None,
    })
}

/// Every adapter name `adapter_for` knows, for the CLI and tests.
pub const ADAPTER_NAMES: &[&str] = &[
    "ashby",
    "lever",
    "greenhouse",
    "workable",
    "smartrecruiters",
    "deel",
    "gem",
    "workday",
    "oracle_hcm",
    "amazon",
    "eightfold",
    "eightfold_pcsx",
    "reply",
    "generali",
    "allibo",
    "intervieweb",
    "bendingspoons",
    "sf_unify",
];

pub fn config_value<'a>(cfg: &'a AdapterConfig, key: &str) -> Option<&'a Value> {
    cfg.0.get(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(url: &str) -> (String, AdapterConfig) {
        let r = detect_adapter(url);
        (r.adapter, r.config)
    }

    #[test]
    fn classic_ats_boards() {
        let (a, c) = d("https://jobs.ashbyhq.com/acme");
        assert_eq!((a.as_str(), c.str("org")), ("ashby", Some("acme")));
        let (a, c) = d("https://jobs.eu.lever.co/acme/");
        assert_eq!(a, "lever");
        assert!(c.flag("eu"));
        let (a, c) = d("https://job-boards.eu.greenhouse.io/acme");
        assert_eq!(a, "greenhouse");
        assert!(c.flag("eu"));
        assert_eq!(d("https://apply.workable.com/acme/").0, "workable");
        assert_eq!(d("https://careers.smartrecruiters.com/Acme").0, "smartrecruiters");
        assert_eq!(d("https://www.smartrecruiters.com/Acme").0, "html");
    }

    #[test]
    fn deel_and_gem_boards() {
        let (a, c) = d("https://jobs.deel.com/job-boards/klarna");
        assert_eq!((a.as_str(), c.str("org")), ("deel", Some("klarna")));
        let (a, c) = d("https://jobs.deel.com/domyn-spa");
        assert_eq!((a.as_str(), c.str("org")), ("deel", Some("domyn-spa")));
        let (a, c) = d("https://jobs.gem.com/transluce");
        assert_eq!((a.as_str(), c.str("org")), ("gem", Some("transluce")));
    }

    #[test]
    fn enterprise_sites() {
        let (a, c) = d("https://acme.wd3.myworkdayjobs.com/en-US/External");
        assert_eq!(a, "workday");
        assert_eq!(c.str("tenant"), Some("acme"));
        assert_eq!(c.str("site"), Some("External"));
        let (a, c) = d("https://acme.wd3.myworkdayjobs.com/Careers");
        assert_eq!((a.as_str(), c.str("site")), ("workday", Some("Careers")));
        let (a, c) = d("https://careers.oracle.com/en/sites/jobsearch");
        assert_eq!((a.as_str(), c.str("site")), ("oracle_hcm", Some("CX_45001")));
        let (a, c) = d("https://xyz.fa.em2.oraclecloud.com/hcmUI/CandidateExperience/en/sites/CX_1/requisitions");
        assert_eq!((a.as_str(), c.str("site")), ("oracle_hcm", Some("CX_1")));
        assert_eq!(d("https://www.amazon.jobs/en/search?base_query=rust").0, "amazon");
        let (a, c) = d("https://jobs.careers.microsoft.com/global/en/search");
        assert_eq!(
            (a.as_str(), c.str("host")),
            ("eightfold_pcsx", Some("apply.careers.microsoft.com"))
        );
        let (a, c) = d("https://explore.jobs.netflix.net/careers?query=engineer");
        assert_eq!((a.as_str(), c.str("domain")), ("eightfold", Some("netflix.com")));
        let (a, c) = d("https://explore.jobs.acme.com/careers?domain=acme.com");
        assert_eq!((a.as_str(), c.str("domain")), ("eightfold", Some("acme.com")));
    }

    #[test]
    fn site_adapters_and_fallback() {
        assert_eq!(
            d("https://www.reply.com/en/job-search?country=de").1.str("country"),
            Some("de")
        );
        assert_eq!(d("https://www.reply.com/en/job-search").1.str("country"), Some("it"));
        assert_eq!(d("https://gogenerali.com/jobs").0, "generali");
        assert_eq!(d("https://joblink.allibo.com/ats/connector.aspx?x=1").0, "allibo");
        assert_eq!(d("https://acme.intervieweb.it/acme/jobs/career").0, "intervieweb");
        assert_eq!(d("https://jobs.bendingspoons.com/").0, "bendingspoons");
        assert_eq!(d("https://jobs.pirelli.com/").1.str("locale"), Some("en_GB"));
        assert_eq!(d("https://www.example.com/careers").0, "html");
        assert_eq!(d("not a url").0, "html");
    }

    #[test]
    fn every_registered_name_resolves() {
        for name in ADAPTER_NAMES {
            assert!(adapter_for(name).is_some(), "{name}");
            assert_eq!(adapter_for(name).unwrap().name(), *name);
        }
        assert!(adapter_for("html").is_none());
    }
}

/// Detect the adapter for a careers URL and return it with its config bound, ready for
/// `scrape::fetch_company_listing`'s callback. `None` for generic (`html`) pages.
pub fn resolve(url: &str) -> Option<Box<dyn Adapter>> {
    let d = detect_adapter(url);
    adapter_for(&d.adapter).map(|a| scrape::ConfiguredAdapter::boxed(a, d.config))
}
