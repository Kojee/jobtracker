//! Intervieweb / InRecruiting (Zucchetti) career pages
//! Ported from `fetch_intervieweb` in backend/tracker/scrapers/adapters.py (package 5).

use std::collections::HashSet;

use regex::Regex;
use types::http::HttpClient;
use types::scrape::{Adapter, AdapterConfig, FetchContext, FetchResult, Job};
use types::Result;

use crate::generali::text::{json_str, unescape};

/// Page 1 is in the HTML; later pages come from an AJAX POST that needs the page's CSRF URL, section id and
/// session cookie (the `HttpClient` keeps cookies). Config: `url`.
pub struct Intervieweb;

struct Parser {
    block: Regex,
    location: Regex,
    ext: Regex,
    seen: HashSet<String>,
}

impl Parser {
    fn new() -> Self {
        Parser {
            block: Regex::new(r#"(?s)<a href="(https://[^"]+/jobs/[^"]+)">\s*<h3>\s*(.*?)\s*</h3>"#)
                .expect("static regex"),
            location: Regex::new(r#"<span class="sr-only">[^<]*</span>([^<]+)</span>"#).expect("static regex"),
            ext: Regex::new(r"-(\d+)/[a-z]{2}/?$").expect("static regex"),
            seen: HashSet::new(),
        }
    }

    fn parse(&mut self, fragment: &str, ctx: &FetchContext, jobs: &mut Vec<Job>) {
        for block in fragment.split("vacancy__render").skip(1) {
            let Some(m) = self.block.captures(block) else { continue };
            let url = m[1].to_string();
            if !self.seen.insert(url.clone()) {
                continue;
            }
            let title = unescape(&m[2]).trim().to_string();
            let location = self
                .location
                .captures(block)
                .map(|l| unescape(&l[1]).trim().to_string())
                .unwrap_or_default();
            if ctx.keep(&title, &location) {
                let external_id = self.ext.captures(&url).map(|e| e[1].to_string()).unwrap_or_default();
                jobs.push(Job {
                    title,
                    url,
                    location,
                    external_id,
                    ..Default::default()
                });
            }
        }
    }
}

impl Adapter for Intervieweb {
    fn name(&self) -> &'static str {
        "intervieweb"
    }

    fn fetch(&self, http: &dyn HttpClient, cfg: &AdapterConfig, ctx: &FetchContext) -> Result<FetchResult> {
        let page_html = http.get(cfg.require("url")?)?.body;
        let ajax_re = Regex::new(r#"id="url-for-announces" value="([^"]+)""#).expect("static regex");
        let section_re = Regex::new(r"'section':\s*'([A-Za-z0-9]+)'").expect("static regex");
        let pages_re = Regex::new(r"Page \d+ (?:of|di) (\d+)|Pagina \d+ di (\d+)").expect("static regex");
        let ajax = ajax_re.captures(&page_html).map(|m| unescape(&m[1]));
        let section = section_re.captures(&page_html).map(|m| m[1].to_string());
        let n_pages: u32 = pages_re
            .captures(&page_html)
            .and_then(|m| m.iter().skip(1).flatten().next().and_then(|g| g.as_str().parse().ok()))
            .unwrap_or(1);

        let mut parser = Parser::new();
        let mut jobs = Vec::new();
        let mut complete = true;
        parser.parse(&page_html, ctx, &mut jobs);
        for n in 2..=n_pages {
            let (Some(ajax), Some(section)) = (ajax.as_deref(), section.as_deref()) else {
                complete = false;
                break;
            };
            let page = n.to_string();
            let data = http
                .post_form(
                    ajax,
                    &[
                        ("act1", "vacancyListCareer"),
                        ("section", section),
                        ("order", "name"),
                        ("page", &page),
                    ],
                    &[("X-Requested-With", "XMLHttpRequest")],
                )?
                .json()?;
            parser.parse(&json_str(data.get("data")), ctx, &mut jobs);
        }
        let mut res = FetchResult::jobs("intervieweb", jobs);
        res.complete = complete;
        if !complete {
            res.notes
                .push("could not find the AJAX pager; only page 1 was read".into());
        }
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::fixtures::StaticClient;

    #[test]
    fn missing_pager_marks_incomplete() {
        let html = r#"<div class="vacancy__render"><a href="https://x.intervieweb.it/jobs/dev-12/en/">
            <h3> Dev &amp; Ops </h3></a><span><span class="sr-only">Location</span>Milan</span></div>
            <p>Page 1 of 3</p>"#;
        let client = StaticClient::default().with("https://x.intervieweb.it/en/career", html);
        let cfg = AdapterConfig::new().with("url", "https://x.intervieweb.it/en/career");
        let res = Intervieweb.fetch(&client, &cfg, &FetchContext::default()).unwrap();
        assert!(!res.complete);
        assert_eq!(res.notes, vec!["could not find the AJAX pager; only page 1 was read"]);
        let jobs = res.jobs.unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            (jobs[0].title.as_str(), jobs[0].location.as_str()),
            ("Dev & Ops", "Milan")
        );
        assert_eq!(jobs[0].external_id, "12");
    }
}
