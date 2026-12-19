//! Domain model. One struct per table, same columns as the Django app (see
//! `core/crates/model/migrations/0001_initial.sql`). Enums serialise to the same lowercase strings the
//! Python app stored, so the importer copies values verbatim.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type Id = i64;

macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $s:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $($(#[$vmeta])* #[serde(rename = $s)] $variant),+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $s),+ }
            }
            pub fn parse(s: &str) -> Option<Self> {
                match s { $($s => Some($name::$variant),)+ _ => None }
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.as_str()) }
        }
        impl std::str::FromStr for $name {
            type Err = crate::Error;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::parse(s).ok_or_else(|| crate::Error::Invalid(format!("{} is not a valid {}", s, stringify!($name))))
            }
        }
    };
}

string_enum! {
    /// What a background run does.
    RunKind {
        /// Fetch careers pages (`start_scan`).
        Scan => "scan",
        /// Download job descriptions (`start_fetch_details`).
        Details => "details",
    }
}

string_enum! {
    /// Where a background run is.
    RunStatus {
        Running => "running",
        Finished => "finished",
        /// Stopped by `cancel_run`; what was done before stays saved.
        Cancelled => "cancelled",
        /// Stopped by an error, in `error`.
        Failed => "failed",
        /// The app stopped while it ran.
        Interrupted => "interrupted",
    }
}

string_enum! {
    /// Whether a company's careers page can be scanned.
    ScrapeStatus { Untested => "untested", Ok => "ok", Unscrapable => "unscrapable", Paused => "paused" }
}

string_enum! {
    /// Application pipeline status of a position.
    PositionStatus {
        New => "new", Looking => "looking", Applied => "applied", Interviewed => "interviewed",
        Offer => "offer", Rejected => "rejected", NotInterested => "not_interested",
    }
}

string_enum! {
    /// Where a position came from.
    Source { Scan => "scan", Extension => "extension", Manual => "manual", Import => "import" }
}

string_enum! {
    /// Outcome of fetching one company during a scan run.
    SnapshotStatus {
        /// Parsed automatically by an ATS adapter.
        Auto => "auto",
        /// Generic page saved as text for the agent to read.
        NeedsReview => "needs_review",
        Legible => "legible", Illegible => "illegible", Error => "error", Superseded => "superseded",
    }
}

string_enum! {
    CaptureStatus { Pending => "pending", Processed => "processed", Skipped => "skipped" }
}

string_enum! {
    /// `Cv` sources are LaTeX. `CoverLetter` sources are plain text wrapped in a LaTeX letter at compile time.
    DocumentKind { Cv => "cv", CoverLetter => "cover_letter" }
}

string_enum! {
    DocumentStatus { Never => "never", Ok => "ok", Error => "error" }
}

string_enum! {
    SkillLevel { Unknown => "unknown", Learning => "learning", Known => "known" }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Company {
    pub id: Id,
    pub name: String,
    pub careers_url: String,
    pub website: String,
    pub scrape_status: ScrapeStatus,
    /// Why the site is unscrapable, or other scan notes.
    pub scrape_note: String,
    /// Auto-detected fetch adapter name (`ashby`, `lever`, `html`, ...). Empty until first scan.
    pub adapter: String,
    pub last_scanned_at: Option<DateTime<Utc>>,
    pub last_checked_manually_at: Option<DateTime<Utc>>,
    pub notes: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub id: Id,
    pub company_id: Id,
    pub title: String,
    pub url: String,
    pub location: String,
    pub description: String,
    pub salary: String,
    /// ID in the source ATS, when known.
    pub external_id: String,
    pub source: Source,
    pub status: PositionStatus,
    pub applied_at: Option<NaiveDate>,
    /// When the status first became `interviewed`.
    pub interviewed_at: Option<NaiveDate>,
    /// When the status first became `rejected`.
    pub rejected_at: Option<NaiveDate>,
    pub next_action: String,
    pub contact: String,
    /// Free-form scratchpad (interview prep, stories, questions to ask).
    pub notes: String,
    /// False once the posting disappears from a complete listing. Positions are never deleted by scans.
    pub is_open: bool,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub match_score: Option<i32>,
    pub match_rationale: String,
    /// `Profile.version` used for the score; older than the current version means "stale".
    pub match_profile_version: Option<i32>,
    pub matched_at: Option<DateTime<Utc>>,
    pub skills_extracted_at: Option<DateTime<Utc>>,
    /// Publication date from the ATS when it exposes one. Freshness falls back to `first_seen_at`.
    pub posted_at: Option<DateTime<Utc>>,
    pub prepared_at: Option<DateTime<Utc>>,
    /// `/prep` summary: what was tailored, what to double-check before sending.
    pub prep_note: String,
    /// Answers drafted by `/prep` for this posting.
    pub prep_answers: Vec<QuestionAnswer>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Why the user passed on it (status not_interested), in their words; read by /match.
    #[serde(default)]
    pub pass_reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct QuestionAnswer {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: Id,
    pub position_id: Id,
    pub text: String,
    pub created_at: DateTime<Utc>,
}

/// Single row. The app has exactly one profile (id 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Id,
    /// Path of the uploaded CV, relative to the uploads directory. Empty when none.
    pub cv_file: String,
    /// Raw text extracted from the CV (tex/pdf/txt). Kept in sync with the base CV document.
    pub cv_text: String,
    pub cv_uploaded_at: Option<DateTime<Utc>>,
    /// Structured profile extracted by `/profile`. Free-form JSON object; empty object when not extracted.
    pub data: Value,
    /// Free text: locations, seniority, salary floor, company types...
    pub preferences: String,
    /// Markdown list of projects beyond the CV, evidence for `/tailor` and `/match`.
    pub projects: String,
    pub filter_locations: Vec<String>,
    pub filter_keywords: Vec<String>,
    pub filter_exclude_keywords: Vec<String>,
    pub filter_exclude_locations: Vec<String>,
    /// Contact details the extension types into forms (first_name, email, linkedin, ...). String values.
    pub application_fields: Value,
    /// Bumped whenever `data`, `preferences` or `projects` change.
    pub version: i32,
    pub profile_extracted_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

impl Profile {
    /// Mirrors `Profile.needs_extraction` in Django: a CV was uploaded after the last extraction.
    pub fn needs_extraction(&self) -> bool {
        !self.cv_text.is_empty()
            && match self.profile_extracted_at {
                None => true,
                Some(ex) => self.cv_uploaded_at.is_some_and(|up| up > ex),
            }
    }
}

/// Saved answer to a common application-form question, edited on the Profile page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub id: Id,
    pub question: String,
    pub answer: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanRun {
    pub id: Id,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub summary: ScanSummary,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScanSummary {
    pub companies: u32,
    pub auto: u32,
    pub needs_review: u32,
    pub errors: u32,
    pub new_positions_auto: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: Id,
    pub run_id: Id,
    pub company_id: Id,
    pub adapter: String,
    pub status: SnapshotStatus,
    /// Absolute paths of the saved page, empty for `auto` snapshots.
    pub html_path: String,
    pub text_path: String,
    pub error: String,
    pub jobs_found: i32,
    /// After location/keyword filters.
    pub jobs_kept: i32,
    pub jobs_new: i32,
    pub created_at: DateTime<Utc>,
}

/// A page sent by the Chrome extension, waiting for the agent to turn it into positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capture {
    pub id: Id,
    pub url: String,
    pub title: String,
    pub html_path: String,
    pub text_path: String,
    pub company_id: Option<Id>,
    pub status: CaptureStatus,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub id: Id,
    pub kind: DocumentKind,
    /// None for the base CV.
    pub position_id: Option<Id>,
    pub is_base: bool,
    /// The base CV a tailored CV was forked from.
    pub based_on_id: Option<Id>,
    /// Current source (LaTeX for `cv`, plain text for `cover_letter`).
    pub source: String,
    pub status: DocumentStatus,
    pub compile_log: String,
    pub errors: Vec<LatexError>,
    pub page_count: Option<i32>,
    pub compiled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One entry parsed from the Tectonic log. Same shape the Django app stored in `Document.errors`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LatexError {
    pub line: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentRevision {
    pub id: Id,
    pub document_id: Id,
    pub source: String,
    pub note: String,
    /// Snapshot of what was sent with the application; has its own PDF copy.
    pub sent: bool,
    pub pdf_path: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub id: Id,
    pub name: String,
    /// language, framework, database, cloud, infra, ai_ml, data, tool, practice, other. Empty when unknown.
    pub category: String,
    /// Other spellings mapped to this skill (e.g. `k8s`).
    pub aliases: Vec<String>,
    pub level: SkillLevel,
    /// When true, `/skills` never overwrites `level`.
    pub level_set_by_user: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionSkill {
    pub id: Id,
    pub position_id: Id,
    pub skill_id: Id,
    /// False when the posting lists it as nice-to-have.
    pub required: bool,
}

/// Priority = match score + freshness bonus. Ported from `services.annotate_priority`.
pub const FRESHNESS_BONUS: &[(i64, i32)] = &[(3, 10), (7, 5), (21, 0)];
pub const STALE_PENALTY: i32 = -10;

impl Position {
    /// Age reference: ATS publication date, else when the scan first saw the posting.
    pub fn freshness(&self) -> DateTime<Utc> {
        self.posted_at.unwrap_or(self.first_seen_at)
    }

    pub fn priority_at(&self, now: DateTime<Utc>) -> i32 {
        // Exact comparison like Django's `freshness >= now - timedelta(days=n)`: a 3.9-day-old posting is not "3 days".
        let age = now - self.freshness();
        let bonus = FRESHNESS_BONUS
            .iter()
            .find(|(max_days, _)| age <= chrono::Duration::days(*max_days))
            .map(|(_, points)| *points)
            .unwrap_or(STALE_PENALTY);
        self.match_score.unwrap_or(0) + bonus
    }
}

/// `/match`: 45+ is "worth a look". Used by the Skills page counts.
pub const GOOD_FIT_SCORE: i32 = 45;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip_through_the_django_strings() {
        assert_eq!(PositionStatus::NotInterested.as_str(), "not_interested");
        assert_eq!(
            PositionStatus::parse("not_interested"),
            Some(PositionStatus::NotInterested)
        );
        assert_eq!(
            serde_json::to_string(&DocumentKind::CoverLetter).unwrap(),
            "\"cover_letter\""
        );
        assert!(PositionStatus::parse("bogus").is_none());
    }

    #[test]
    fn priority_adds_freshness_bonus_and_stale_penalty() {
        let now = Utc::now();
        let mut p = sample_position(now);
        p.match_score = Some(80);
        assert_eq!(p.priority_at(now), 90);
        p.posted_at = Some(now - chrono::Duration::days(5));
        assert_eq!(p.priority_at(now), 85);
        p.posted_at = Some(now - chrono::Duration::days(10));
        assert_eq!(p.priority_at(now), 80);
        p.posted_at = Some(now - chrono::Duration::days(30));
        assert_eq!(p.priority_at(now), 70);
        p.match_score = None;
        assert_eq!(p.priority_at(now), -10);
    }

    fn sample_position(now: DateTime<Utc>) -> Position {
        Position {
            id: 1,
            company_id: 1,
            title: "x".into(),
            url: String::new(),
            location: String::new(),
            description: String::new(),
            salary: String::new(),
            external_id: String::new(),
            source: Source::Scan,
            status: PositionStatus::New,
            applied_at: None,
            interviewed_at: None,
            rejected_at: None,
            next_action: String::new(),
            contact: String::new(),
            notes: String::new(),
            is_open: true,
            first_seen_at: now,
            last_seen_at: now,
            closed_at: None,
            match_score: None,
            match_rationale: String::new(),
            match_profile_version: None,
            matched_at: None,
            skills_extracted_at: None,
            posted_at: None,
            prepared_at: None,
            prep_note: String::new(),
            prep_answers: vec![],
            created_at: now,
            updated_at: now,
            pass_reason: String::new(),
        }
    }
}
