//! URL canonicalisation for de-duplication. Ported from `scrapers/filters.py::normalize_url`.
//! Positions are deduplicated per company by this form of their URL.

use url::Url;

pub const TRACKING_PARAMS: &[&str] = &[
    "locationid",
    "source",
    "src",
    "ref",
    "referrer",
    "gh_src",
    "lever-source",
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_content",
    "utm_term",
    "trk",
    "trackingid",
    "fbclid",
    "gclid",
];

/// Lowercase scheme and host, no fragment, no tracking params, no trailing slash. Empty stays empty.
/// Input that is not a URL is returned trimmed, so dedup still works on whatever was stored.
pub fn normalize_url(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    let Ok(mut u) = Url::parse(raw) else {
        return raw.to_string();
    };
    let query: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| {
            let k = k.to_lowercase();
            !TRACKING_PARAMS.contains(&k.as_str()) && !k.starts_with("utm_")
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    u.set_fragment(None);
    if query.is_empty() {
        u.set_query(None);
    } else {
        let mut qs = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in &query {
            qs.append_pair(k, v);
        }
        u.set_query(Some(&qs.finish()));
    }
    let path = u.path().trim_end_matches('/').to_string();
    u.set_path(if path.is_empty() { "/" } else { &path });
    if let Some(host) = u.host_str().map(|h| h.to_lowercase()) {
        let _ = u.set_host(Some(&host));
    }
    u.to_string()
}

/// Application forms live on a sub-path of the posting URL. `find_position_by_url` strips these.
pub const APPLY_SUFFIXES: &[&str] = &["/apply", "/application", "/applications/new"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tracking_fragment_and_trailing_slash() {
        assert_eq!(
            normalize_url("HTTPS://Jobs.Example.com/x/y/?utm_source=a&gh_src=b&id=7#top"),
            "https://jobs.example.com/x/y?id=7"
        );
        assert_eq!(normalize_url("https://example.com/"), "https://example.com/");
        assert_eq!(normalize_url("  "), "");
        assert_eq!(normalize_url("not a url"), "not a url");
    }

    #[test]
    fn keeps_blank_query_values() {
        assert_eq!(normalize_url("https://e.com/p?a=&b=1"), "https://e.com/p?a=&b=1");
    }
}
