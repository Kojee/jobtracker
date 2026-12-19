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

mod convert;
mod extract;

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use jobtracker_cli::server_settings;
use mcp::ops::Actor;
use types::domain::{CaptureStatus, DocumentKind, PositionStatus, ScrapeStatus, SkillLevel, SnapshotStatus, Source};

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
    pub last_checked_manually_at: Option<String>,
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
    /// Why the user passed on it (status not_interested).
    pub pass_reason: String,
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
    /// `YYYY-MM-DD`, empty string clears. Same rules as `applied_at`.
    #[uniffi(default = None)]
    pub interviewed_at: Option<String>,
    #[uniffi(default = None)]
    pub rejected_at: Option<String>,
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
    /// Why the user passed on it; set with status not_interested. Empty string clears.
    #[uniffi(default = None)]
    pub pass_reason: Option<String>,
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
    /// Drop applied/interviewed/offer positions unless `status` asks for them explicitly.
    #[uniffi(default = false)]
    pub hide_applied: bool,
    #[uniffi(default = false)]
    pub hide_not_interested: bool,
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
    /// A revision of this document went out with an application.
    pub sent: bool,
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
    /// running, finished, cancelled, failed or interrupted.
    pub status: String,
    /// Companies to fetch, and how many are done (failed ones included).
    pub total: i64,
    pub done: i64,
    pub failed: i64,
    pub error: String,
}

/// A background run (a scan or a description fetch) while or after it goes.
#[derive(Debug, Clone, uniffi::Record)]
pub struct RunRow {
    pub id: i64,
    /// scan or details.
    pub kind: String,
    /// running, finished, cancelled, failed or interrupted.
    pub status: String,
    pub total: i64,
    pub done: i64,
    pub failed: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    /// Stop was asked; the items in flight still finish.
    pub cancel_requested: bool,
    pub error: String,
    pub summary_json: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StartedRun {
    pub run: RunRow,
    /// A run of this kind was already going: this is that one.
    pub already_running: bool,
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
    /// The running extension/MCP server, if started from this process.
    server: Mutex<Option<server::ServerHandle>>,
}

impl Core {
    fn db(&self) -> &model::Db {
        &self.inner.db
    }

    fn data_dir(&self) -> &Path {
        &self.inner.data_dir
    }

    fn company(&self, id: i64) -> Result<CompanyRow, CoreError> {
        model::companies::list(self.db())?
            .into_iter()
            .find(|c| c.company.id == id)
            .map(convert::company_row)
            .ok_or_else(|| convert::not_found("company", id))
    }

    fn position_detail(&self, id: i64) -> Result<PositionDetail, CoreError> {
        let item = model::positions::get_item(self.db(), id)?;
        let comments = model::comments::list(self.db(), id)?
            .into_iter()
            .map(convert::comment_row)
            .collect();
        let skills = model::skills::position_skills(self.db(), id)?
            .into_iter()
            .map(convert::position_skill_row)
            .collect();
        let row = convert::position_row(&item);
        let p = item.position;
        Ok(PositionDetail {
            row,
            prep_answers_json: convert::json_string(&p.prep_answers)?,
            description: p.description,
            external_id: p.external_id,
            match_rationale: p.match_rationale,
            next_action: p.next_action,
            contact: p.contact,
            notes: p.notes,
            interviewed_at: p.interviewed_at.map(model::fmt_date),
            rejected_at: p.rejected_at.map(model::fmt_date),
            closed_at: p.closed_at.map(model::fmt_dt),
            prep_note: p.prep_note,
            pass_reason: p.pass_reason,
            comments,
            skills,
        })
    }

    fn document_row(&self, doc: types::domain::Document) -> Result<DocumentRow, CoreError> {
        let sent = model::documents::list_revisions(self.db(), doc.id)?
            .iter()
            .any(|r| r.sent);
        convert::document_row(self.data_dir(), doc, sent)
    }

    fn lock_server(&self) -> MutexGuard<'_, Option<server::ServerHandle>> {
        self.server.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn status_with(&self, running: Option<&server::ServerHandle>) -> Result<ServerStatus, CoreError> {
        let port = match running {
            Some(h) => h.addr.port(),
            None => server_settings::port(self.db())?,
        };
        Ok(ServerStatus {
            running: running.is_some(),
            port,
            token: server_settings::token(self.db())?,
            mcp_url: format!("{}/mcp", server_settings::base_url(port)),
        })
    }

    /// Start with the stored port and token. A panic in the server (its stub before package 13) becomes an error.
    fn spawn_server(&self) -> Result<server::ServerHandle, CoreError> {
        let port = server_settings::port(self.db())?;
        let token = server_settings::token(self.db())?;
        let core = self.inner.clone();
        std::panic::catch_unwind(AssertUnwindSafe(move || server::Server::start(core, port, token)))
            .map_err(|_| CoreError::Failed("the server panicked while starting".into()))?
            .map_err(CoreError::from)
    }

    fn halt_server(handle: server::ServerHandle) -> Result<(), CoreError> {
        std::panic::catch_unwind(AssertUnwindSafe(move || server::Server::stop(handle)))
            .map_err(|_| CoreError::Failed("the server panicked while stopping".into()))
    }

    /// After a port or token change: restart a running server so it picks the new setting up.
    fn restart_if_running(&self) -> Result<ServerStatus, CoreError> {
        let mut guard = self.lock_server();
        if let Some(handle) = guard.take() {
            Self::halt_server(handle)?;
            *guard = Some(self.spawn_server()?);
        }
        self.status_with(guard.as_ref())
    }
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
            server: Mutex::new(None),
        }))
    }

    /// Changes whenever the data changes (the app, its server and agents, or another process). Poll it and reload
    /// what is shown when it moves.
    pub fn change_counter(&self) -> Result<u64, CoreError> {
        Ok(self.db().change_counter()?)
    }

    /// `status` tool output as JSON (`types::mcp::StatusOutput`).
    pub fn stats_json(&self) -> Result<String, CoreError> {
        let value = match mcp::call_tool(&self.inner, "status", serde_json::json!({})) {
            // Until the scan package registers `status`, compute the same struct directly.
            Err(types::Error::NotFound(m)) if m == "tool status" => {
                serde_json::to_value(model::services::stats(self.db())?)
                    .map_err(|e| CoreError::Failed(e.to_string()))?
            }
            other => other?,
        };
        convert::json_string(&value)
    }

    // -- companies
    pub fn list_companies(&self) -> Result<Vec<CompanyRow>, CoreError> {
        Ok(model::companies::list(self.db())?
            .into_iter()
            .map(convert::company_row)
            .collect())
    }
    /// Fails when a company with this name exists; one deleted earlier is restored.
    pub fn create_company(&self, name: String, careers_url: String, website: String) -> Result<CompanyRow, CoreError> {
        let new = model::companies::NewCompany {
            name,
            careers_url,
            website,
            notes: String::new(),
        };
        let ((c, created), _) = mcp::ops::create_company(&self.inner, Actor::App, new)?;
        if !created {
            return Err(CoreError::Invalid(format!(
                "a company called {} already exists",
                c.name
            )));
        }
        self.company(c.id)
    }
    pub fn update_company(
        &self,
        id: i64,
        name: Option<String>,
        careers_url: Option<String>,
        website: Option<String>,
        scrape_status: Option<String>,
        notes: Option<String>,
    ) -> Result<CompanyRow, CoreError> {
        let patch = model::companies::CompanyPatch {
            name,
            careers_url,
            website,
            scrape_status: convert::opt_enum("scrape_status", scrape_status.as_deref(), ScrapeStatus::parse)?,
            scrape_note: None,
            notes,
        };
        model::companies::update(self.db(), id, &patch)?;
        self.company(id)
    }
    pub fn delete_company(&self, id: i64) -> Result<(), CoreError> {
        mcp::ops::delete_company(&self.inner, Actor::App, id)?;
        Ok(())
    }
    pub fn mark_company_checked(&self, id: i64) -> Result<CompanyRow, CoreError> {
        let patch = model::companies::CompanyPatch::default();
        mcp::ops::update_company(&self.inner, Actor::App, id, patch, true)?;
        self.company(id)
    }

    // -- positions
    pub fn list_positions(&self, filter: PositionFilter) -> Result<Vec<PositionRow>, CoreError> {
        let f = model_filter(&filter)?;
        Ok(model::positions::list(self.db(), &f)?
            .iter()
            .map(convert::position_row)
            .collect())
    }
    pub fn count_positions(&self, filter: PositionFilter) -> Result<u32, CoreError> {
        let mut f = model_filter(&filter)?;
        f.limit = None;
        f.offset = None;
        let n = model::positions::count(self.db(), &f)?;
        Ok(u32::try_from(n).unwrap_or(u32::MAX))
    }
    pub fn get_position(&self, id: i64) -> Result<PositionDetail, CoreError> {
        self.position_detail(id)
    }
    pub fn create_position(
        &self,
        company_id: i64,
        title: String,
        url: String,
        location: String,
    ) -> Result<PositionDetail, CoreError> {
        let new = model::positions::NewPosition {
            title,
            url,
            location,
            source: Some(Source::Manual),
            ..Default::default()
        };
        let company = mcp::ops::CompanyRef::Id(company_id);
        let ((p, _), _) = mcp::ops::create_position(&self.inner, Actor::App, company, new)?;
        self.position_detail(p.id)
    }
    /// Setting status to `applied` snapshots the position's documents as sent revisions.
    pub fn update_position(&self, id: i64, patch: PositionPatch) -> Result<PositionDetail, CoreError> {
        let date = |name: &str, v: Option<&str>| -> Result<Option<Option<chrono::NaiveDate>>, CoreError> {
            Ok(match v.map(str::trim) {
                None => None,
                Some("") => Some(None),
                Some(s) => Some(Some(model::parse_date(s).ok_or_else(|| {
                    CoreError::Invalid(format!("{name}: {s:?} is not a YYYY-MM-DD date"))
                })?)),
            })
        };
        let m = model::positions::PositionPatch {
            status: convert::opt_enum("status", patch.status.as_deref(), PositionStatus::parse)?,
            applied_at: date("applied_at", patch.applied_at.as_deref())?,
            interviewed_at: date("interviewed_at", patch.interviewed_at.as_deref())?,
            rejected_at: date("rejected_at", patch.rejected_at.as_deref())?,
            next_action: patch.next_action,
            contact: patch.contact,
            notes: patch.notes,
            pass_reason: patch.pass_reason,
            title: patch.title,
            url: patch.url,
            location: patch.location,
            salary: patch.salary,
            description: patch.description,
            ..Default::default()
        };
        mcp::ops::update_position(&self.inner, Actor::App, id, m)?;
        self.position_detail(id)
    }
    /// Hides the position; its documents and their files stay, so it can be restored.
    pub fn delete_position(&self, id: i64) -> Result<(), CoreError> {
        mcp::ops::delete_position(&self.inner, Actor::App, id)?;
        Ok(())
    }
    pub fn add_comment(&self, position_id: i64, text: String) -> Result<CommentRow, CoreError> {
        let (comment, _) = mcp::ops::add_comment(&self.inner, Actor::App, position_id, &text)?;
        Ok(convert::comment_row(comment))
    }
    pub fn delete_comment(&self, id: i64) -> Result<(), CoreError> {
        mcp::ops::delete_comment(&self.inner, Actor::App, id)?;
        Ok(())
    }
    /// Prepared positions still new/looking: the Apply queue.
    pub fn apply_queue(&self) -> Result<Vec<PositionRow>, CoreError> {
        Ok(model::positions::ready_queue(self.db())?
            .iter()
            .map(convert::position_row)
            .collect())
    }
    pub fn applications(&self) -> Result<Vec<ApplicationRow>, CoreError> {
        Ok(model::services::applications(self.db())?
            .into_iter()
            .map(convert::application_row)
            .collect())
    }

    // -- profile
    pub fn profile(&self) -> Result<ProfileRow, CoreError> {
        convert::profile_row(model::profile::get(self.db())?)
    }
    pub fn update_profile(&self, patch: ProfilePatch) -> Result<ProfileRow, CoreError> {
        let application_fields = patch
            .application_fields_json
            .as_deref()
            .map(|s| {
                serde_json::from_str::<serde_json::Value>(s)
                    .map_err(|e| CoreError::Invalid(format!("application_fields_json: {e}")))
            })
            .transpose()?;
        let m = model::profile::ProfilePatch {
            data: None,
            preferences: patch.preferences,
            projects: patch.projects,
            filter_locations: patch.filter_locations,
            filter_keywords: patch.filter_keywords,
            filter_exclude_keywords: patch.filter_exclude_keywords,
            filter_exclude_locations: patch.filter_exclude_locations,
            application_fields,
        };
        convert::profile_row(mcp::ops::update_profile(&self.inner, Actor::App, m)?.0)
    }
    /// Store an uploaded CV (.tex/.pdf/.txt/.docx), extract its text, and for .tex create the base CV document.
    pub fn upload_cv(&self, path: String) -> Result<ProfileRow, CoreError> {
        let src = PathBuf::from(&path);
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .ok_or_else(|| CoreError::Invalid(format!("{path}: not a file path")))?
            .to_string();
        if !src.is_file() {
            return Err(CoreError::NotFound(format!("file {path}")));
        }
        let dir = self.data_dir().join("uploads").join("cv");
        std::fs::create_dir_all(&dir).map_err(|e| CoreError::Failed(format!("{}: {e}", dir.display())))?;
        let dst = dir.join(&name);
        let same_file = matches!(
            (src.canonicalize(), dst.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        );
        if !same_file {
            std::fs::copy(&src, &dst).map_err(|e| CoreError::Failed(format!("copying {path}: {e}")))?;
        }
        let text = extract::extract_cv_text(&dst)?;
        model::profile::set_cv(self.db(), &format!("cv/{name}"), &text)?;
        self.inner.documents().apply_uploaded_cv(&name)?;
        self.profile()
    }
    pub fn list_answers(&self) -> Result<Vec<AnswerRow>, CoreError> {
        Ok(model::answers::list(self.db())?
            .into_iter()
            .map(convert::answer_row)
            .collect())
    }
    pub fn save_answer(&self, id: Option<i64>, question: String, answer: String) -> Result<AnswerRow, CoreError> {
        let (a, _) = mcp::ops::save_answer(&self.inner, Actor::App, id, &question, &answer)?;
        Ok(convert::answer_row(a))
    }
    pub fn delete_answer(&self, id: i64) -> Result<(), CoreError> {
        mcp::ops::delete_answer(&self.inner, Actor::App, id)?;
        Ok(())
    }

    // -- documents
    pub fn base_cv(&self) -> Result<Option<DocumentRow>, CoreError> {
        // Like Django's `base_cv` view: created (from the uploaded .tex, or empty) on first access.
        self.inner
            .documents()
            .get_base_cv(true)?
            .map(|d| self.document_row(d))
            .transpose()
    }
    pub fn get_document(&self, id: i64) -> Result<DocumentRow, CoreError> {
        self.document_row(model::documents::get(self.db(), id)?)
    }
    pub fn position_documents(&self, position_id: i64) -> Result<Vec<DocumentRow>, CoreError> {
        model::documents::for_position(self.db(), position_id)?
            .into_iter()
            .map(|d| self.document_row(d))
            .collect()
    }
    /// Create the tailored CV (forked from the base) or a blank cover letter for a position.
    pub fn create_position_document(&self, position_id: i64, kind: String) -> Result<DocumentRow, CoreError> {
        let kind = convert::parse_enum("kind", &kind, DocumentKind::parse)?;
        let (doc, _) = self
            .inner
            .documents()
            .get_or_create_position_document(position_id, kind)?;
        self.document_row(doc)
    }
    /// Save as a new revision and compile. Returns the updated document (status, errors, page count).
    pub fn save_document(&self, id: i64, source: String, note: String) -> Result<DocumentRow, CoreError> {
        let doc = self.inner.documents().edit_source(id, &source, &note)?;
        self.document_row(doc)
    }
    pub fn compile_document(&self, id: i64) -> Result<DocumentRow, CoreError> {
        let doc = self.inner.documents().compile_document(id)?;
        self.document_row(doc)
    }
    pub fn list_revisions(&self, document_id: i64) -> Result<Vec<RevisionRow>, CoreError> {
        model::documents::get(self.db(), document_id)?;
        Ok(self
            .inner
            .documents()
            .revisions(document_id)?
            .into_iter()
            .map(convert::revision_row)
            .collect())
    }
    pub fn revision_source(&self, revision_id: i64) -> Result<String, CoreError> {
        Ok(model::documents::get_revision(self.db(), revision_id)?.source)
    }
    pub fn restore_revision(&self, revision_id: i64) -> Result<DocumentRow, CoreError> {
        let rev = model::documents::get_revision(self.db(), revision_id)?;
        let doc = self.inner.documents().restore_revision(rev.document_id, revision_id)?;
        self.document_row(doc)
    }
    pub fn delete_document(&self, id: i64) -> Result<(), CoreError> {
        model::documents::delete(self.db(), id)?;
        Ok(self.inner.documents().delete_files(id)?)
    }

    // -- skills
    pub fn skills(&self, include_closed: bool) -> Result<SkillsSummary, CoreError> {
        let s = model::skills::summary(self.db(), include_closed)?;
        Ok(SkillsSummary {
            positions_analysed: s.positions_analysed,
            good_fit_positions: s.good_fit_positions,
            good_fit_score: s.good_fit_score,
            skills: s.skills.into_iter().map(convert::skill_row).collect(),
        })
    }
    pub fn set_skill_level(&self, id: i64, level: String) -> Result<SkillRow, CoreError> {
        let level = convert::parse_enum("level", &level, SkillLevel::parse)?;
        let skill = model::skills::set_level(self.db(), id, level)?;
        // Counts as the Skills page shows them (open positions); zero when no open position asks for it.
        let counted = model::skills::summary(self.db(), false)?
            .skills
            .into_iter()
            .find(|s| s.skill.id == id);
        Ok(convert::skill_row(counted.unwrap_or(model::skills::SkillCount {
            skill,
            positions: 0,
            required: 0,
            good_fit: 0,
        })))
    }

    // -- scans and captures
    pub fn list_scan_runs(&self, limit: u32) -> Result<Vec<ScanRunRow>, CoreError> {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        model::runs::list(self.db(), Some(types::domain::RunKind::Scan), None, limit)?
            .into_iter()
            .map(convert::scan_run_row)
            .collect()
    }
    /// Fetch careers pages in the background: every scannable company, or only `company_ids`. Returns at once; the
    /// run's progress shows in `active_runs` and `list_scan_runs`. A scan already going comes back instead.
    pub fn start_scan(&self, company_ids: Vec<i64>, include_unscrapable: bool) -> Result<StartedRun, CoreError> {
        let input = types::mcp::ScanCompaniesInput {
            company_ids,
            include_unscrapable,
        };
        convert::started_run(mcp::runs::start_scan(&self.inner, input)?)
    }
    /// Download missing job descriptions in the background (`refetch_thin`: also retry ones with no job text).
    pub fn start_fetch_details(&self, refetch_thin: bool, limit: u32) -> Result<StartedRun, CoreError> {
        let input = types::mcp::FetchDetailsInput {
            refetch_thin,
            limit: Some(usize::try_from(limit).unwrap_or(usize::MAX)),
            workers: Some(6),
            ..Default::default()
        };
        convert::started_run(mcp::runs::start_fetch_details(&self.inner, input)?)
    }
    /// Runs still going, newest first.
    pub fn active_runs(&self) -> Result<Vec<RunRow>, CoreError> {
        model::runs::list(self.db(), None, Some(types::domain::RunStatus::Running), 10)?
            .into_iter()
            .map(convert::run_row)
            .collect()
    }
    /// Ask a running run to stop after the items in flight.
    pub fn cancel_run(&self, id: i64) -> Result<RunRow, CoreError> {
        convert::run_row(model::runs::request_cancel(self.db(), id)?)
    }
    pub fn list_snapshots(&self, run_id: Option<i64>, status: Option<String>) -> Result<Vec<SnapshotRow>, CoreError> {
        let status = convert::opt_enum("status", status.as_deref(), SnapshotStatus::parse)?;
        Ok(model::scans::list_snapshots(self.db(), run_id, status)?
            .into_iter()
            .map(convert::snapshot_row)
            .collect())
    }
    pub fn list_captures(&self, status: Option<String>) -> Result<Vec<CaptureRow>, CoreError> {
        let status = convert::opt_enum("status", status.as_deref(), CaptureStatus::parse)?;
        Ok(model::captures::list(self.db(), status)?
            .into_iter()
            .map(convert::capture_row)
            .collect())
    }
    pub fn delete_capture(&self, id: i64) -> Result<(), CoreError> {
        Ok(model::captures::delete(self.db(), id)?)
    }

    // -- server (extension API + MCP)
    pub fn server_status(&self) -> Result<ServerStatus, CoreError> {
        let guard = self.lock_server();
        self.status_with(guard.as_ref())
    }
    pub fn start_server(&self) -> Result<ServerStatus, CoreError> {
        let mut guard = self.lock_server();
        if guard.is_none() {
            *guard = Some(self.spawn_server()?);
        }
        self.status_with(guard.as_ref())
    }
    pub fn stop_server(&self) -> Result<(), CoreError> {
        let handle = self.lock_server().take();
        match handle {
            Some(h) => Self::halt_server(h),
            None => Ok(()),
        }
    }
    pub fn regenerate_token(&self) -> Result<ServerStatus, CoreError> {
        server_settings::regenerate_token(self.db())?;
        self.restart_if_running()
    }
    pub fn set_server_port(&self, port: u16) -> Result<ServerStatus, CoreError> {
        server_settings::set_port(self.db(), port)?;
        self.restart_if_running()
    }

    // -- import
    /// Import the Django app's `data/` folder (db.sqlite3, snapshots, documents, uploads).
    pub fn import_django(&self, data_dir: String) -> Result<String, CoreError> {
        let report = jobtracker_cli::import_django::run(&self.inner, Path::new(&data_dir), false)
            .map_err(|e| CoreError::Failed(format!("{e:#}")))?;
        convert::json_string(&report)
    }
}

/// FFI filter → model filter. Unknown status or sort values are errors, not silently ignored.
fn model_filter(f: &PositionFilter) -> Result<model::positions::PositionFilter, CoreError> {
    let sort = match f.sort.as_deref() {
        None | Some("") => model::positions::PositionSort::default(),
        Some(s) => convert::parse_enum("sort", s, model::positions::PositionSort::parse)?,
    };
    Ok(model::positions::PositionFilter {
        status: convert::opt_enum("status", f.status.as_deref(), PositionStatus::parse)?,
        company_id: f.company_id,
        open_only: f.open_only,
        prepared_only: f.prepared_only,
        hide_applied: f.hide_applied,
        hide_not_interested: f.hide_not_interested,
        search: f.search.clone().filter(|s| !s.trim().is_empty()),
        sort,
        limit: convert::opt_usize(f.limit),
        offset: convert::opt_usize(f.offset),
        ..Default::default()
    })
}

/// Library version for the About screen and `/health`.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg(test)]
mod tests;
