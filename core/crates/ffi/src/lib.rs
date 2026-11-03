//! UniFFI surface. CONTRACT: the UIs (wave 3 and 4) compile against these signatures; package 14 (wave 2)
//! replaces the `unimplemented!()` bodies. Records are flat and FFI-friendly: ids are i64, timestamps are
//! RFC 3339 strings, JSON blobs are strings. Anything richer goes through `*_json` calls returning the
//! `types::mcp` structs serialised, which the UIs decode with Codable / System.Text.Json.
//!
//! Generate bindings:
//!   cargo run -p jobtracker-ffi --bin uniffi-bindgen -- generate --library target/debug/libjobtracker_ffi.dylib \
//!       --language swift --out-dir apps/macos/Generated
//!   (C#: uniffi-bindgen-cs, see spikes/uniffi-cs)

uniffi::setup_scaffolding!();

use std::sync::Arc;

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CoreError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("{0}")]
    Failed(String),
}

impl From<types::Error> for CoreError {
    fn from(e: types::Error) -> Self {
        match e {
            types::Error::NotFound(m) => CoreError::NotFound(m),
            types::Error::Invalid(m) => CoreError::Invalid(m),
            other => CoreError::Failed(other.to_string()),
        }
    }
}

// ----------------------------------------------------------------------------------------- records

#[derive(Debug, Clone, uniffi::Record)]
pub struct CompanyRow {
    pub id: i64,
    pub name: String,
    pub careers_url: String,
    pub website: String,
    pub scrape_status: String,
    pub scrape_note: String,
    pub adapter: String,
    pub last_scanned_at: Option<String>,
    pub notes: String,
    pub open_positions: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PositionRow {
    pub id: i64,
    pub company_id: i64,
    pub company_name: String,
    pub title: String,
    pub url: String,
    pub location: String,
    pub salary: String,
    pub source: String,
    pub status: String,
    pub is_open: bool,
    pub match_score: Option<i32>,
    pub priority: i32,
    pub score_stale: bool,
    pub posted_at: Option<String>,
    pub first_seen_at: String,
    pub applied_at: Option<String>,
    pub prepared_at: Option<String>,
    pub has_tailored_cv: bool,
    pub has_cover_letter: bool,
}

/// Full position for the drawer.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PositionDetail {
    pub row: PositionRow,
    pub description: String,
    pub external_id: String,
    pub match_rationale: String,
    pub next_action: String,
    pub contact: String,
    pub notes: String,
    pub interviewed_at: Option<String>,
    pub rejected_at: Option<String>,
    pub closed_at: Option<String>,
    pub prep_note: String,
    /// JSON `[{question, answer}]`.
    pub prep_answers_json: String,
    pub comments: Vec<CommentRow>,
    pub skills: Vec<PositionSkillRow>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CommentRow {
    pub id: i64,
    pub text: String,
    pub created_at: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PositionSkillRow {
    pub skill_id: i64,
    pub name: String,
    pub level: String,
    pub required: bool,
}

/// Fields the UI may change on a position. `None` leaves a field untouched.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct PositionPatch {
    #[uniffi(default = None)]
    pub status: Option<String>,
    #[uniffi(default = None)]
    pub applied_at: Option<String>,
    #[uniffi(default = None)]
    pub next_action: Option<String>,
    #[uniffi(default = None)]
    pub contact: Option<String>,
    #[uniffi(default = None)]
    pub notes: Option<String>,
    #[uniffi(default = None)]
    pub title: Option<String>,
    #[uniffi(default = None)]
    pub url: Option<String>,
    #[uniffi(default = None)]
    pub location: Option<String>,
    #[uniffi(default = None)]
    pub salary: Option<String>,
    #[uniffi(default = None)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct PositionFilter {
    #[uniffi(default = None)]
    pub status: Option<String>,
    #[uniffi(default = None)]
    pub company_id: Option<i64>,
    #[uniffi(default = false)]
    pub open_only: bool,
    #[uniffi(default = false)]
    pub prepared_only: bool,
    #[uniffi(default = None)]
    pub search: Option<String>,
    /// "priority" (default), "score", "first_seen", "company", "title".
    #[uniffi(default = None)]
    pub sort: Option<String>,
    #[uniffi(default = None)]
    pub limit: Option<u32>,
    #[uniffi(default = None)]
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProfileRow {
    pub cv_file: String,
    pub cv_uploaded_at: Option<String>,
    pub cv_text: String,
    pub data_json: String,
    pub preferences: String,
    pub projects: String,
    pub filter_locations: Vec<String>,
    pub filter_keywords: Vec<String>,
    pub filter_exclude_keywords: Vec<String>,
    pub filter_exclude_locations: Vec<String>,
    pub application_fields_json: String,
    pub version: i32,
    pub profile_extracted_at: Option<String>,
    pub needs_extraction: bool,
}

#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct ProfilePatch {
    #[uniffi(default = None)]
    pub preferences: Option<String>,
    #[uniffi(default = None)]
    pub projects: Option<String>,
    #[uniffi(default = None)]
    pub filter_locations: Option<Vec<String>>,
    #[uniffi(default = None)]
    pub filter_keywords: Option<Vec<String>>,
    #[uniffi(default = None)]
    pub filter_exclude_keywords: Option<Vec<String>>,
    #[uniffi(default = None)]
    pub filter_exclude_locations: Option<Vec<String>>,
    #[uniffi(default = None)]
    pub application_fields_json: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AnswerRow {
    pub id: i64,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DocumentRow {
    pub id: i64,
    pub kind: String,
    pub position_id: Option<i64>,
    pub is_base: bool,
    pub source: String,
    pub status: String,
    pub errors_json: String,
    pub page_count: Option<i32>,
    pub compiled_at: Option<String>,
    pub pdf_path: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RevisionRow {
    pub id: i64,
    pub document_id: i64,
    pub note: String,
    pub sent: bool,
    pub pdf_path: Option<String>,
    pub created_at: String,
    pub source_chars: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SkillRow {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub aliases: Vec<String>,
    pub level: String,
    pub level_set_by_user: bool,
    pub positions: u32,
    pub required: u32,
    pub good_fit: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SkillsSummary {
    pub positions_analysed: u32,
    pub good_fit_positions: u32,
    pub good_fit_score: i32,
    pub skills: Vec<SkillRow>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ApplicationRow {
    pub id: i64,
    pub title: String,
    pub company_name: String,
    pub status: String,
    pub applied_at: Option<String>,
    pub interviewed_at: Option<String>,
    pub rejected_at: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ScanRunRow {
    pub id: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub summary_json: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SnapshotRow {
    pub id: i64,
    pub run_id: i64,
    pub company_id: i64,
    pub company_name: String,
    pub adapter: String,
    pub status: String,
    pub error: String,
    pub jobs_found: i32,
    pub jobs_kept: i32,
    pub jobs_new: i32,
    pub created_at: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CaptureRow {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub status: String,
    pub note: String,
    pub company_name: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerStatus {
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub mcp_url: String,
}

// ------------------------------------------------------------------------------------------ object

/// The app's handle to everything. One per process.
#[derive(uniffi::Object)]
pub struct Core {
    inner: mcp::Core,
}

#[uniffi::export]
impl Core {
    /// Open (or create) the database and data folders under `data_dir`, run migrations.
    #[uniffi::constructor]
    pub fn open(data_dir: String) -> Result<Arc<Self>, CoreError> {
        let dir = std::path::PathBuf::from(data_dir);
        std::fs::create_dir_all(&dir).map_err(|e| CoreError::Failed(e.to_string()))?;
        let db = model::Db::open(dir.join("jobtracker.sqlite3"))?;
        Ok(Arc::new(Self {
            inner: mcp::Core::new(db, dir),
        }))
    }

    /// `status` tool output as JSON (`types::mcp::StatusOutput`).
    pub fn stats_json(&self) -> Result<String, CoreError> {
        let _ = &self.inner;
        unimplemented!("package 14")
    }

    // -- companies
    pub fn list_companies(&self) -> Result<Vec<CompanyRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn create_company(
        &self,
        _name: String,
        _careers_url: String,
        _website: String,
    ) -> Result<CompanyRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn update_company(
        &self,
        _id: i64,
        _name: Option<String>,
        _careers_url: Option<String>,
        _website: Option<String>,
        _scrape_status: Option<String>,
        _notes: Option<String>,
    ) -> Result<CompanyRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn delete_company(&self, _id: i64) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }
    pub fn mark_company_checked(&self, _id: i64) -> Result<CompanyRow, CoreError> {
        unimplemented!("package 14")
    }

    // -- positions
    pub fn list_positions(&self, _filter: PositionFilter) -> Result<Vec<PositionRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn count_positions(&self, _filter: PositionFilter) -> Result<u32, CoreError> {
        unimplemented!("package 14")
    }
    pub fn get_position(&self, _id: i64) -> Result<PositionDetail, CoreError> {
        unimplemented!("package 14")
    }
    pub fn create_position(
        &self,
        _company_id: i64,
        _title: String,
        _url: String,
        _location: String,
    ) -> Result<PositionDetail, CoreError> {
        unimplemented!("package 14")
    }
    /// Setting status to `applied` snapshots the position's documents as sent revisions.
    pub fn update_position(&self, _id: i64, _patch: PositionPatch) -> Result<PositionDetail, CoreError> {
        unimplemented!("package 14")
    }
    pub fn delete_position(&self, _id: i64) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }
    pub fn add_comment(&self, _position_id: i64, _text: String) -> Result<CommentRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn delete_comment(&self, _id: i64) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }
    /// Prepared positions still new/looking: the Apply queue.
    pub fn apply_queue(&self) -> Result<Vec<PositionRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn applications(&self) -> Result<Vec<ApplicationRow>, CoreError> {
        unimplemented!("package 14")
    }

    // -- profile
    pub fn profile(&self) -> Result<ProfileRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn update_profile(&self, _patch: ProfilePatch) -> Result<ProfileRow, CoreError> {
        unimplemented!("package 14")
    }
    /// Store an uploaded CV (.tex/.pdf/.txt/.docx), extract its text, and for .tex create the base CV document.
    pub fn upload_cv(&self, _path: String) -> Result<ProfileRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn list_answers(&self) -> Result<Vec<AnswerRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn save_answer(&self, _id: Option<i64>, _question: String, _answer: String) -> Result<AnswerRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn delete_answer(&self, _id: i64) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }

    // -- documents
    pub fn base_cv(&self) -> Result<Option<DocumentRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn get_document(&self, _id: i64) -> Result<DocumentRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn position_documents(&self, _position_id: i64) -> Result<Vec<DocumentRow>, CoreError> {
        unimplemented!("package 14")
    }
    /// Create the tailored CV (forked from the base) or a blank cover letter for a position.
    pub fn create_position_document(&self, _position_id: i64, _kind: String) -> Result<DocumentRow, CoreError> {
        unimplemented!("package 14")
    }
    /// Save as a new revision and compile. Returns the updated document (status, errors, page count).
    pub fn save_document(&self, _id: i64, _source: String, _note: String) -> Result<DocumentRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn compile_document(&self, _id: i64) -> Result<DocumentRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn list_revisions(&self, _document_id: i64) -> Result<Vec<RevisionRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn revision_source(&self, _revision_id: i64) -> Result<String, CoreError> {
        unimplemented!("package 14")
    }
    pub fn restore_revision(&self, _revision_id: i64) -> Result<DocumentRow, CoreError> {
        unimplemented!("package 14")
    }
    pub fn delete_document(&self, _id: i64) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }

    // -- skills
    pub fn skills(&self, _include_closed: bool) -> Result<SkillsSummary, CoreError> {
        unimplemented!("package 14")
    }
    pub fn set_skill_level(&self, _id: i64, _level: String) -> Result<SkillRow, CoreError> {
        unimplemented!("package 14")
    }

    // -- scans and captures
    pub fn list_scan_runs(&self, _limit: u32) -> Result<Vec<ScanRunRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn list_snapshots(&self, _run_id: Option<i64>, _status: Option<String>) -> Result<Vec<SnapshotRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn list_captures(&self, _status: Option<String>) -> Result<Vec<CaptureRow>, CoreError> {
        unimplemented!("package 14")
    }
    pub fn delete_capture(&self, _id: i64) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }

    // -- server (extension API + MCP)
    pub fn server_status(&self) -> Result<ServerStatus, CoreError> {
        unimplemented!("package 14")
    }
    pub fn start_server(&self) -> Result<ServerStatus, CoreError> {
        unimplemented!("package 14")
    }
    pub fn stop_server(&self) -> Result<(), CoreError> {
        unimplemented!("package 14")
    }
    pub fn regenerate_token(&self) -> Result<ServerStatus, CoreError> {
        unimplemented!("package 14")
    }
    pub fn set_server_port(&self, _port: u16) -> Result<ServerStatus, CoreError> {
        unimplemented!("package 14")
    }

    // -- import
    /// Import the Django app's `data/` folder (db.sqlite3, snapshots, documents, uploads).
    pub fn import_django(&self, _data_dir: String) -> Result<String, CoreError> {
        unimplemented!("package 14 (calls cli::import_django from package 7)")
    }
}

/// Library version for the About screen and `/health`.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
