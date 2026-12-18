//! One serde struct per MCP tool input and output. The outputs are byte-for-byte what the Django
//! management commands printed (field names and nesting), so the skill prompts port verbatim. Content that
//! used to be exchanged through files under `data/exchange/` is returned inline.
//!
//! Tool names, in the order the prompts use them:
//! scan:  scan_companies, get_snapshot_text, apply_scan, create_company, update_company, list_captures,
//!        get_capture_text, apply_capture, skip_capture, fetch_details, status
//! match: export_matches, apply_matches, export_skills, apply_skills, list_skills, export_profile, apply_profile
//! docs:  find_positions, export_tailor, apply_tailor, compile_latex, export_prep, apply_prep

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::{Company, Id, LatexError, QuestionAnswer, ScanSummary};
use crate::filters::ScanFilters;
use crate::scrape::Job;

fn is_false(b: &bool) -> bool {
    !*b
}

// ------------------------------------------------------------------------------------------ scan

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScanCompaniesInput {
    /// Only these company ids. Empty: every company with a careers URL whose status is untested or ok.
    #[serde(default)]
    pub company_ids: Vec<Id>,
    /// Also retry companies marked unscrapable (paused ones are always skipped).
    #[serde(default)]
    pub include_unscrapable: bool,
}

/// Counts returned by the upsert, flattened into results. Same keys as `services.upsert_jobs`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpsertCounts {
    pub found: u32,
    pub kept: u32,
    pub filtered_out: u32,
    pub new: u32,
    pub updated: u32,
    pub closed: u32,
    /// Postings the user deleted earlier: scans leave them deleted.
    #[serde(default)]
    pub skipped_deleted: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScanResultStatus {
    Auto,
    NeedsReview,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScanCompanyResult {
    pub company_id: Id,
    pub company: String,
    pub url: String,
    pub status: ScanResultStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Set for `needs_review` and `error`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<Id>,
    /// Length of the saved text rendering (`needs_review`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_chars: Option<usize>,
    #[serde(default)]
    pub notes: Vec<String>,
    /// Present for `auto`.
    #[serde(default, flatten, skip_serializing_if = "Option::is_none")]
    pub counts: Option<UpsertCounts>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScanCompaniesOutput {
    pub run_id: Id,
    pub summary: ScanSummary,
    pub filters: ScanFilters,
    pub results: Vec<ScanCompanyResult>,
    pub snapshots_to_review: Vec<ScanCompanyResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetSnapshotTextInput {
    pub snapshot_id: Id,
    /// 0-based line offset and line count, for pages too long to read at once.
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TextChunk {
    pub id: Id,
    pub company: String,
    pub url: String,
    pub text: String,
    pub total_lines: usize,
    pub offset: usize,
    pub truncated: bool,
}

/// Exactly one of `jobs`, `empty`, `illegible` must be given.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyScanInput {
    pub snapshot_id: Id,
    #[serde(default)]
    pub jobs: Option<Vec<Job>>,
    /// The list is the company's full set of open roles: positions not in it are closed.
    #[serde(default)]
    pub complete: bool,
    /// Legible page, no (matching) positions.
    #[serde(default)]
    pub empty: bool,
    /// Reason the page cannot be read for postings. Marks the company unscrapable.
    #[serde(default)]
    pub illegible: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyScanOutput {
    pub company: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrape_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, flatten, skip_serializing_if = "Option::is_none")]
    pub counts: Option<UpsertCounts>,
}

/// Only the given fields change. Setting `careers_url` resets `scrape_status` to untested.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpdateCompanyInput {
    pub company_id: Id,
    #[serde(default)]
    pub careers_url: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub scrape_status: Option<String>,
    #[serde(default)]
    pub scrape_note: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Add a company to follow. A company whose name matches case-insensitively is returned unchanged instead.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CreateCompanyInput {
    pub name: String,
    /// The page that lists the company's open positions; what scan_companies fetches.
    #[serde(default)]
    pub careers_url: String,
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCompanyOutput {
    /// False when a company with this name already existed; it is returned as it was.
    pub created: bool,
    pub company: Company,
    /// The change to pass to undo_change to revert this one. Absent when nothing changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

/// `update_company`: the company row, plus the change that reverts the edit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCompanyOutput {
    #[serde(flatten)]
    pub company: Company,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CaptureSummary {
    pub id: Id,
    pub url: String,
    pub title: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetCaptureTextInput {
    pub capture_id: Id,
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Captures are never filtered: the user chose that page deliberately.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyCaptureInput {
    pub capture_id: Id,
    /// Created if missing (case-insensitive match on name).
    pub company: String,
    #[serde(default)]
    pub careers_url: String,
    pub jobs: Vec<Job>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyCaptureOutput {
    pub company: String,
    pub company_created: bool,
    #[serde(flatten)]
    pub counts: UpsertCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkipCaptureInput {
    pub capture_id: Id,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FetchDetailsInput {
    #[serde(default)]
    pub position_ids: Vec<Id>,
    #[serde(default)]
    pub company_ids: Vec<Id>,
    /// Default 50.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Also refetch descriptions that hold no recognisable job text.
    #[serde(default)]
    pub refetch_thin: bool,
    /// Parallel downloads, default 4, at most 2 per host.
    #[serde(default)]
    pub workers: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum FetchDetailResult {
    Done {
        id: Id,
        title: String,
        chars: usize,
        job_text: bool,
        saved: bool,
    },
    Failed {
        error: String,
    },
}

/// `status` tool. Same keys as `GET /api/stats/`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StatusOutput {
    pub companies: u32,
    pub companies_unscrapable: u32,
    pub companies_untested: u32,
    pub companies_missing_url: u32,
    pub positions_open: u32,
    pub positions_new: u32,
    pub positions_unscored: u32,
    pub positions_skills_pending: u32,
    /// Prepared and still new/looking: the Apply queue.
    pub positions_ready: u32,
    pub positions_ready_closed: u32,
    pub positions_stale_score: u32,
    pub captures_pending: u32,
    pub snapshots_needing_review: u32,
    pub profile_needs_extraction: bool,
    /// status -> count over all positions.
    pub by_status: serde_json::Map<String, Value>,
    pub last_scan: Option<LastScan>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LastScan {
    pub id: Id,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

// ----------------------------------------------------------------------------------------- match

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportMatchesInput {
    /// Re-score every open position.
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub position_ids: Vec<Id>,
    /// Default 40.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Truncate descriptions to this many chars. Default 6000.
    #[serde(default)]
    pub max_desc: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MatchPosition {
    pub id: Id,
    pub company: String,
    pub title: String,
    pub location: String,
    pub url: String,
    pub salary: String,
    pub status: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportMatchesOutput {
    pub profile_version: i32,
    pub profile: Value,
    pub preferences: String,
    pub projects: String,
    /// Raw CV text, only when the structured profile is empty.
    pub cv_text: String,
    pub remaining_after_this_batch: usize,
    pub positions: Vec<MatchPosition>,
    pub count: usize,
    pub profile_empty: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MatchScore {
    pub id: Id,
    /// 0 to 100.
    pub score: i32,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyMatchesInput {
    pub matches: Vec<MatchScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyMatchesOutput {
    pub updated: usize,
    pub profile_version: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportSkillsInput {
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub include_closed: bool,
    #[serde(default)]
    pub position_ids: Vec<Id>,
    #[serde(default)]
    pub min_score: Option<i32>,
    /// Default 40.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Default 12000 (requirements often come last).
    #[serde(default)]
    pub max_desc: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkillVocabularyEntry {
    pub name: String,
    pub category: String,
    pub aliases: Vec<String>,
    pub level: String,
    pub level_set_by_user: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkillsPosition {
    pub id: Id,
    pub company: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportSkillsOutput {
    pub profile: Value,
    pub projects: String,
    pub vocabulary: Vec<SkillVocabularyEntry>,
    pub remaining_after_this_batch: usize,
    pub positions: Vec<SkillsPosition>,
    pub count: usize,
    pub vocabulary_size: usize,
    pub profile_empty: bool,
}

/// Adds or updates vocabulary entries. `level` is ignored when the user set it.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkillDeclaration {
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub level: Option<String>,
}

/// A skill reference may be a bare name (required) or an object.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum PositionSkillRef {
    Name(String),
    Full {
        name: String,
        #[serde(default = "default_true")]
        required: bool,
    },
}

fn default_true() -> bool {
    true
}

impl PositionSkillRef {
    pub fn name(&self) -> &str {
        match self {
            PositionSkillRef::Name(n) => n,
            PositionSkillRef::Full { name, .. } => name,
        }
    }
    pub fn required(&self) -> bool {
        match self {
            PositionSkillRef::Name(_) => true,
            PositionSkillRef::Full { required, .. } => *required,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PositionSkills {
    pub id: Id,
    #[serde(default)]
    pub skills: Vec<PositionSkillRef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplySkillsInput {
    #[serde(default)]
    pub skills: Vec<SkillDeclaration>,
    #[serde(default)]
    pub positions: Vec<PositionSkills>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplySkillsOutput {
    pub positions: usize,
    pub links: usize,
    pub skills_created: Vec<String>,
    pub skills_updated: usize,
}

/// `list_skills`: the Skills page numbers. Same shape as `GET /api/skills/` in the Django app.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListSkillsInput {
    /// Count closed positions too. Default false.
    #[serde(default)]
    pub include_closed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkillStats {
    pub id: Id,
    pub name: String,
    pub category: String,
    pub aliases: Vec<String>,
    pub level: String,
    pub level_set_by_user: bool,
    /// Open positions asking for it.
    pub positions: u32,
    /// Of which required (not nice-to-have).
    pub required: u32,
    /// Of which with match score >= GOOD_FIT_SCORE.
    pub good_fit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListSkillsOutput {
    pub positions_analysed: u32,
    pub good_fit_positions: u32,
    pub good_fit_score: i32,
    pub skills: Vec<SkillStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportProfileOutput {
    pub cv_file: String,
    pub cv_uploaded_at: Option<DateTime<Utc>>,
    pub cv_text: String,
    pub current_profile: Value,
    pub preferences: String,
    pub projects: String,
    pub filter_locations: Vec<String>,
    pub filter_keywords: Vec<String>,
    pub has_cv: bool,
    pub cv_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyProfileInput {
    /// The structured profile object. Replaces `Profile.data` and bumps the version.
    pub profile: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyProfileOutput {
    pub profile_version: i32,
    pub keys: Vec<String>,
    /// The change that reverts this one (see `create_company`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

// ------------------------------------------------------------------------------------------ docs

/// `find_positions`: words matched against company name and title, like `export_tailor --search`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FindPositionsInput {
    pub query: String,
    /// Default 15.
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PositionSummary {
    pub id: Id,
    pub company: String,
    pub title: String,
    pub location: String,
    pub score: Option<i32>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportTailorInput {
    pub position_id: Id,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TailorPosition {
    pub id: Id,
    pub company: String,
    pub title: String,
    pub location: String,
    pub salary: String,
    pub url: String,
    pub status: String,
    /// Truncated to 20000 chars.
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MatchInfo {
    pub score: Option<i32>,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TailoredCvInfo {
    pub exists: bool,
    pub document_id: Option<Id>,
    pub revisions: usize,
    pub sent: bool,
}

/// `context.json` of `/tailor` and `/prep`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TailorContext {
    pub position: TailorPosition,
    #[serde(rename = "match")]
    pub match_info: MatchInfo,
    pub comments: Vec<String>,
    pub profile: Value,
    pub preferences: String,
    pub projects: String,
    pub tailored_cv: TailoredCvInfo,
}

/// Everything `/tailor` used to write to `data/exchange/tailor_<id>/`, inline.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TailorBundle {
    pub context: TailorContext,
    /// The profile's base CV source.
    pub base_tex: String,
    /// The position's tailored CV so far, or the base when none exists yet.
    pub current_tex: String,
    pub company: String,
    pub title: String,
    pub tailored_cv_exists: bool,
    pub description_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyTailorInput {
    pub position_id: Id,
    /// Full LaTeX source of the tailored CV.
    pub tex: String,
    /// Stored as the revision note, prefixed with "/tailor: ".
    #[serde(default)]
    pub note: String,
}

/// Result of saving and compiling a document. Same keys the Python commands returned.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentResult {
    pub document_id: Id,
    #[serde(default, skip_serializing_if = "is_false")]
    pub created: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub changed: bool,
    pub status: String,
    pub errors: Vec<LatexError>,
    pub page_count: Option<i32>,
}

/// Compile without saving, so the agent can check a draft before `apply_tailor`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CompileLatexInput {
    pub tex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CompileLatexOutput {
    pub ok: bool,
    pub errors: Vec<LatexError>,
    pub page_count: Option<i32>,
    /// Last 4000 chars of the Tectonic log.
    pub log_tail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportPrepInput {
    /// Default 8.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Default 70.
    #[serde(default)]
    pub min_score: Option<i32>,
    /// These positions, even if already prepared.
    #[serde(default)]
    pub position_ids: Vec<Id>,
    /// Include each position's tailor bundle (base/current CV, context). Default false: the batch rows only.
    /// Subagents fetch their own bundle with `export_tailor`, so the orchestrating agent rarely needs them.
    #[serde(default)]
    pub include_bundles: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PrepPosition {
    pub id: Id,
    pub company: String,
    pub title: String,
    pub score: Option<i32>,
    pub priority: i32,
    /// Freshness date (ISO date), None when unknown.
    pub posted: Option<String>,
    pub already_prepared: bool,
    /// A CV already went out with an application: skip the CV for this one.
    pub cv_sent: bool,
    /// Present only when `include_bundles` was set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<TailorBundle>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CoverLetterExample {
    pub company: String,
    pub title: String,
    pub sent: bool,
    pub text: String,
}

/// `batch.json` plus every per-position folder, inline.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportPrepOutput {
    pub count: usize,
    pub positions: Vec<PrepPosition>,
    pub saved_answers: Vec<QuestionAnswer>,
    /// Up to 3 earlier letters, sent ones first, as style examples.
    pub cover_letter_examples: Vec<CoverLetterExample>,
}

/// One position per call (subagents call it independently). All content fields optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyPrepInput {
    pub position_id: Id,
    /// Tailored CV source. Saved as a revision noted "/prep: tailored CV".
    #[serde(default)]
    pub cv_tex: Option<String>,
    /// Plain text cover letter.
    #[serde(default)]
    pub cover_letter: Option<String>,
    #[serde(default)]
    pub answers: Option<Vec<QuestionAnswer>>,
    /// Summary and things to double-check before sending.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApplyPrepOutput {
    pub id: Id,
    pub company: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cv: Option<DocumentResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_letter: Option<DocumentResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_counts_flatten_into_scan_results_like_the_python_output() {
        let r = ScanCompanyResult {
            company_id: 1,
            company: "Acme".into(),
            url: "https://acme/jobs".into(),
            status: ScanResultStatus::Auto,
            adapter: Some("ashby".into()),
            error: None,
            snapshot_id: None,
            text_chars: None,
            notes: vec![],
            counts: Some(UpsertCounts {
                found: 3,
                kept: 2,
                filtered_out: 1,
                new: 1,
                updated: 1,
                closed: 0,
                skipped_deleted: 0,
            }),
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["status"], "auto");
        assert_eq!(v["new"], 1);
        assert!(v.get("error").is_none());
    }

    #[test]
    fn skill_refs_accept_bare_names_and_objects() {
        let p: PositionSkills =
            serde_json::from_str(r#"{"id": 1, "skills": ["Rust", {"name": "Go", "required": false}]}"#).unwrap();
        assert_eq!(p.skills[0].name(), "Rust");
        assert!(p.skills[0].required());
        assert!(!p.skills[1].required());
    }

    #[test]
    fn apply_scan_jobs_accept_the_agent_shape() {
        let i: ApplyScanInput =
            serde_json::from_str(r#"{"snapshot_id": 5, "jobs": [{"title": "Dev", "url": "https://x/1", "location": "Berlin"}], "complete": true}"#)
                .unwrap();
        assert_eq!(i.jobs.unwrap()[0].location, "Berlin");
        assert!(i.complete);
    }
}
