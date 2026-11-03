//! Scan filters. Ported from `scrapers/filters.py::passes_filters`. They apply to scanned listings only,
//! never to extension captures or manual entries.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScanFilters {
    /// Title must contain any of these (case-insensitive). Empty list: no title filter.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Location must contain any of these; an empty/unknown location passes. Empty list: no filter.
    #[serde(default)]
    pub locations: Vec<String>,
    /// Location must contain none of these. Checked before `locations`, so "Remote within Australia" is
    /// dropped when "australia" is excluded even though "remote" is allowed.
    #[serde(default)]
    pub exclude_locations: Vec<String>,
    /// Title must contain none of these.
    #[serde(default)]
    pub exclude_keywords: Vec<String>,
}

impl ScanFilters {
    pub fn passes(&self, title: &str, location: &str) -> bool {
        let t = title.to_lowercase();
        let loc = location.to_lowercase();
        let clean = |needles: &[String]| -> Vec<String> {
            needles
                .iter()
                .map(|n| n.trim().to_lowercase())
                .filter(|n| !n.is_empty())
                .collect()
        };
        let hit = |needles: &[String], hay: &str| needles.iter().any(|n| hay.contains(n.as_str()));
        let (keywords, locations) = (clean(&self.keywords), clean(&self.locations));
        if !loc.is_empty() && hit(&clean(&self.exclude_locations), &loc) {
            return false;
        }
        if hit(&clean(&self.exclude_keywords), &t) {
            return false;
        }
        // Deviation from Python: a list of only blank entries counts as "no filter" instead of dropping everything.
        if !keywords.is_empty() && !hit(&keywords, &t) {
            return false;
        }
        if !locations.is_empty() && !loc.is_empty() && !hit(&locations, &loc) {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(keywords: &[&str], locations: &[&str], excl_loc: &[&str], excl_kw: &[&str]) -> ScanFilters {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect();
        ScanFilters {
            keywords: v(keywords),
            locations: v(locations),
            exclude_locations: v(excl_loc),
            exclude_keywords: v(excl_kw),
        }
    }

    #[test]
    fn keyword_filter_is_case_insensitive_substring() {
        let filters = f(&["engineer"], &[], &[], &[]);
        assert!(filters.passes("Senior Software ENGINEER", ""));
        assert!(!filters.passes("Product Designer", ""));
    }

    #[test]
    fn unknown_location_passes_but_excluded_wins_over_allowed() {
        let filters = f(&[], &["remote", "italy"], &["australia"], &[]);
        assert!(filters.passes("x", ""));
        assert!(filters.passes("x", "Milan, Italy"));
        assert!(!filters.passes("x", "Remote within Australia"));
        assert!(!filters.passes("x", "Austin, TX"));
    }

    #[test]
    fn excluded_keywords_drop_titles() {
        let filters = f(&["engineer"], &[], &[], &["electrical"]);
        assert!(!filters.passes("Electrical Engineer", ""));
        assert!(filters.passes("Software Engineer", ""));
    }

    #[test]
    fn blank_entries_are_ignored() {
        let filters = f(&[" ", ""], &[""], &[""], &[" "]);
        assert!(filters.passes("anything", "anywhere"));
    }
}
