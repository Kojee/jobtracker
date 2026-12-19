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

use crate::domain::{Company, Id, LatexError, QuestionAnswer};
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetRunInput {
    pub run_id: Id,
    /// Hold the answer up to this many seconds (at most 25) until a new result arrives or the run ends.
    #[serde(default)]
    pub wait_seconds: Option<u64>,
    /// Only results with a `seq` above this: the `next_after` of the previous answer.
    #[serde(default)]
    pub after: Option<Id>,
    /// At most this many results. Default 200.
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListRunsInput {
    /// scan or details.
    #[serde(default)]
    pub kind: Option<String>,
    /// running, finished, cancelled, failed or interrupted.
    #[serde(default)]
    pub status: Option<String>,
    /// Default 20.
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CancelRunInput {
    pub run_id: Id,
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
    /// The user checked this (unscrapable) company's site by hand today.
    #[serde(default)]
    pub checked_today: bool,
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
        id: Id,
        title: String,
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
    /// Leave out `decisions` (already read with an earlier batch).
    #[serde(default)]
    pub skip_decisions: bool,
}

/// A position the user decided on: passed on (`not_interested`, with their `reason` when they gave one), or
/// looking at, applied to, interviewed for, offered or rejected after applying.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MatchDecision {
    pub id: Id,
    pub company: String,
    pub title: String,
    pub location: String,
    pub status: String,
    pub score: Option<i32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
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
    /// The user's own decisions, most recent first (empty with `skip_decisions`).
    pub decisions: Vec<MatchDecision>,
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
    pub filter_exclude_keywords: Vec<String>,
    pub filter_exclude_locations: Vec<String>,
    /// Only with `include_application_fields`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_fields: Option<Value>,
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

// --------------------------------------------------------------------------------------- records
// Reading and editing everything the app shows: companies, positions, comments, saved answers, the profile, and the
// change log that undoes what agents changed (docs/mcp-full-control.md).

/// Statuses a position can have, for error messages and descriptions.
pub const POSITION_STATUSES: &str = "new, looking, applied, interviewed, offer, rejected, not_interested";

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListCompaniesInput {
    /// Words matched against the name (every word must match, case-insensitive).
    #[serde(default)]
    pub search: Option<String>,
    /// untested, ok, unscrapable or paused.
    #[serde(default)]
    pub scrape_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyListItem {
    #[serde(flatten)]
    pub company: Company,
    pub open_positions: u32,
    pub new_positions: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListPositionsInput {
    /// One of new, looking, applied, interviewed, offer, rejected, not_interested.
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub company_id: Option<Id>,
    /// Only postings still online.
    #[serde(default)]
    pub open_only: bool,
    /// Only positions prepared by /prep.
    #[serde(default)]
    pub prepared_only: bool,
    /// Hide positions applied to (applied, interviewed, offer, rejected, or with an application date). Ignored with
    /// `status`.
    #[serde(default)]
    pub hide_applied: bool,
    /// Ignored with `status`.
    #[serde(default)]
    pub hide_not_interested: bool,
    #[serde(default)]
    pub min_score: Option<i32>,
    /// Only positions without a match score.
    #[serde(default)]
    pub unscored: bool,
    /// Positions asking for this skill (ids from list_skills).
    #[serde(default)]
    pub skill_id: Option<Id>,
    /// Words matched against title, company and location.
    #[serde(default)]
    pub search: Option<String>,
    /// priority (default), score, first_seen, company or title.
    #[serde(default)]
    pub sort: Option<String>,
    /// Default 50, at most 500.
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub offset: Option<usize>,
}

/// A position as lists show it: no description, notes or comments (get_position has them).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionListItem {
    pub id: Id,
    pub company_id: Id,
    pub company: String,
    pub title: String,
    pub location: String,
    pub url: String,
    pub salary: String,
    pub status: String,
    pub is_open: bool,
    pub score: Option<i32>,
    /// Scored against an older profile version.
    pub score_stale: bool,
    /// Score plus freshness: the default order.
    pub priority: i32,
    pub source: String,
    pub first_seen_at: DateTime<Utc>,
    pub posted_at: Option<DateTime<Utc>>,
    pub applied_at: Option<chrono::NaiveDate>,
    pub prepared_at: Option<DateTime<Utc>>,
    pub next_action: String,
    pub comment_count: u32,
    pub has_tailored_cv: bool,
    pub has_cover_letter: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListPositionsOutput {
    /// Positions matching the filters, all pages.
    pub total: usize,
    pub offset: usize,
    pub positions: Vec<PositionListItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetPositionInput {
    pub position_id: Id,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionSkillInfo {
    pub skill_id: Id,
    pub name: String,
    /// The user's level: unknown, learning or known.
    pub level: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDocumentInfo {
    pub id: Id,
    /// cv or cover_letter.
    pub kind: String,
    /// Compile status: never, ok or error.
    pub status: String,
    pub page_count: Option<i32>,
    pub updated_at: DateTime<Utc>,
    /// A revision went out with the application.
    pub sent: bool,
}

/// Everything the app's position drawer shows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDetail {
    #[serde(flatten)]
    pub position: crate::domain::Position,
    pub company: String,
    pub priority: i32,
    pub score_stale: bool,
    /// Newest first.
    pub comments: Vec<crate::domain::Comment>,
    pub skills: Vec<PositionSkillInfo>,
    pub documents: Vec<PositionDocumentInfo>,
}

/// Fields of a position to change. Omitted fields are left alone; an empty string clears a text field or a date.
/// Moving to applied, interviewed or rejected stamps that date with today unless given or already set; moving to
/// applied also freezes the CV and cover letter as sent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PositionFields {
    /// new, looking, applied, interviewed, offer, rejected or not_interested.
    #[serde(default)]
    pub status: Option<String>,
    /// YYYY-MM-DD.
    #[serde(default)]
    pub applied_at: Option<String>,
    #[serde(default)]
    pub interviewed_at: Option<String>,
    #[serde(default)]
    pub rejected_at: Option<String>,
    #[serde(default)]
    pub next_action: Option<String>,
    #[serde(default)]
    pub contact: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    /// Why the user passed on it, in their words; give it with status not_interested when they say why.
    #[serde(default)]
    pub pass_reason: Option<String>,
    /// False: the posting is no longer online.
    #[serde(default)]
    pub is_open: Option<bool>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub salary: Option<String>,
    /// Only when updating a single position.
    #[serde(default)]
    pub title: Option<String>,
    /// Only when updating a single position.
    #[serde(default)]
    pub url: Option<String>,
    /// Only when updating a single position.
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpdatePositionsInput {
    pub position_ids: Vec<Id>,
    pub fields: PositionFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatePositionsOutput {
    pub updated: usize,
    pub positions: Vec<PositionListItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

/// Add a position by hand. A position of the company with the same URL is returned instead (`created: false`); one
/// deleted earlier is restored.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CreatePositionInput {
    /// The company, by id...
    #[serde(default)]
    pub company_id: Option<Id>,
    /// ...or by name (created if missing, matched case-insensitively).
    #[serde(default)]
    pub company: Option<String>,
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub salary: String,
    /// Default new. applied, interviewed and rejected stamp their date with today unless given.
    #[serde(default)]
    pub status: Option<String>,
    /// YYYY-MM-DD.
    #[serde(default)]
    pub applied_at: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePositionOutput {
    pub created: bool,
    pub position: PositionDetail,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AddCommentInput {
    pub position_id: Id,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpdateCommentInput {
    pub comment_id: Id,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentOutput {
    #[serde(flatten)]
    pub comment: crate::domain::Comment,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

/// Save an answer to an application-form question. Without `answer_id` a new one is added.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SaveAnswerInput {
    #[serde(default)]
    pub answer_id: Option<Id>,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnswerOutput {
    #[serde(flatten)]
    pub answer: crate::domain::Answer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

/// Change the profile settings. Lists replace the stored ones; `application_fields` is merged key by key (an empty
/// string removes a key). The structured profile is apply_profile's.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpdateProfileInput {
    /// Free text: locations, seniority, salary floor, kinds of company...
    #[serde(default)]
    pub preferences: Option<String>,
    /// Markdown list of projects beyond the CV.
    #[serde(default)]
    pub projects: Option<String>,
    /// Scan filters: a position is kept when its location contains one of these (empty: any).
    #[serde(default)]
    pub filter_locations: Option<Vec<String>>,
    /// ...and its title contains one of these (empty: any)...
    #[serde(default)]
    pub filter_keywords: Option<Vec<String>>,
    /// ...and none of these...
    #[serde(default)]
    pub filter_exclude_keywords: Option<Vec<String>>,
    /// ...and its location none of these.
    #[serde(default)]
    pub filter_exclude_locations: Option<Vec<String>>,
    /// Contact details the browser extension types into application forms (first_name, email, linkedin, ...).
    #[serde(default)]
    pub application_fields: Option<serde_json::Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSettingsOutput {
    pub version: i32,
    pub preferences: String,
    pub projects: String,
    pub filter_locations: Vec<String>,
    pub filter_keywords: Vec<String>,
    pub filter_exclude_keywords: Vec<String>,
    pub filter_exclude_locations: Vec<String>,
    pub application_fields: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DeleteItemInput {
    /// company, position, comment or answer.
    pub kind: String,
    pub id: Id,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteItemOutput {
    /// What was deleted, in words.
    pub deleted: String,
    /// For a company: positions hidden with it, and how many of those had an application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positions_hidden: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applications_hidden: Option<usize>,
    /// Pass to undo_change to bring it back.
    pub change_id: Option<Id>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListChangesInput {
    /// Default 20.
    #[serde(default)]
    pub limit: Option<usize>,
    /// agent or app.
    #[serde(default)]
    pub actor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeInfo {
    pub id: Id,
    pub at: DateTime<Utc>,
    pub actor: String,
    pub tool: String,
    pub summary: String,
    /// Rows written.
    pub rows: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UndoChangeInput {
    pub change_id: Id,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoChangeOutput {
    pub undone: ChangeInfo,
    /// The undo itself: undo it to redo the change.
    pub change_id: Option<Id>,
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
