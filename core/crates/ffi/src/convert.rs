//! `model` / `types` structs → flat FFI records, and FFI strings → domain enums.

use std::path::Path;

use model::{fmt_date, fmt_dt};
use types::domain::{Comment, Document, DocumentRevision, Id};

use crate::{
    AnswerRow, ApplicationRow, CaptureRow, CommentRow, CompanyRow, CoreError, DocumentRow, PositionRow,
    PositionSkillRow, ProfileRow, RevisionRow, RunRow, ScanRunRow, SkillRow, SnapshotRow, StartedRun,
};

/// Parse one of the `types::domain` string enums, naming the field in the error.
pub fn parse_enum<T>(field: &str, value: &str, parse: fn(&str) -> Option<T>) -> Result<T, CoreError> {
    parse(value).ok_or_else(|| CoreError::Invalid(format!("{field}: {value:?} is not a valid value")))
}

pub fn opt_enum<T>(field: &str, value: Option<&str>, parse: fn(&str) -> Option<T>) -> Result<Option<T>, CoreError> {
    value.map(|v| parse_enum(field, v, parse)).transpose()
}

pub fn json_string<T: serde::Serialize + ?Sized>(v: &T) -> Result<String, CoreError> {
    serde_json::to_string(v).map_err(|e| CoreError::Failed(e.to_string()))
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub fn company_row(item: model::companies::CompanyItem) -> CompanyRow {
    let c = item.company;
    CompanyRow {
        id: c.id,
        name: c.name,
        careers_url: c.careers_url,
        website: c.website,
        scrape_status: c.scrape_status.as_str().to_string(),
        scrape_note: c.scrape_note,
        adapter: c.adapter,
        last_scanned_at: c.last_scanned_at.map(fmt_dt),
        last_checked_manually_at: c.last_checked_manually_at.map(fmt_dt),
        notes: c.notes,
        open_positions: item.open_positions,
    }
}

pub fn position_row(item: &model::positions::PositionItem) -> PositionRow {
    let p = &item.position;
    PositionRow {
        id: p.id,
        company_id: p.company_id,
        company_name: item.company_name.clone(),
        title: p.title.clone(),
        url: p.url.clone(),
        location: p.location.clone(),
        salary: p.salary.clone(),
        source: p.source.as_str().to_string(),
        status: p.status.as_str().to_string(),
        is_open: p.is_open,
        match_score: p.match_score,
        priority: item.priority,
        score_stale: item.score_stale,
        posted_at: p.posted_at.map(fmt_dt),
        first_seen_at: fmt_dt(p.first_seen_at),
        applied_at: p.applied_at.map(fmt_date),
        prepared_at: p.prepared_at.map(fmt_dt),
        has_tailored_cv: item.has_tailored_cv,
        has_cover_letter: item.has_cover_letter,
    }
}

pub fn comment_row(c: Comment) -> CommentRow {
    CommentRow {
        id: c.id,
        text: c.text,
        created_at: fmt_dt(c.created_at),
    }
}

pub fn position_skill_row(s: model::skills::PositionSkillItem) -> PositionSkillRow {
    PositionSkillRow {
        skill_id: s.skill_id,
        name: s.name,
        level: s.level.as_str().to_string(),
        required: s.required,
    }
}

pub fn profile_row(p: types::domain::Profile) -> Result<ProfileRow, CoreError> {
    let needs_extraction = p.needs_extraction();
    Ok(ProfileRow {
        data_json: json_string(&p.data)?,
        application_fields_json: json_string(&p.application_fields)?,
        cv_file: p.cv_file,
        cv_uploaded_at: p.cv_uploaded_at.map(fmt_dt),
        cv_text: p.cv_text,
        preferences: p.preferences,
        projects: p.projects,
        filter_locations: p.filter_locations,
        filter_keywords: p.filter_keywords,
        filter_exclude_keywords: p.filter_exclude_keywords,
        filter_exclude_locations: p.filter_exclude_locations,
        version: p.version,
        profile_extracted_at: p.profile_extracted_at.map(fmt_dt),
        needs_extraction,
    })
}

pub fn answer_row(a: types::domain::Answer) -> AnswerRow {
    AnswerRow {
        id: a.id,
        question: a.question,
        answer: a.answer,
    }
}

/// `pdf_path` only when the compiled PDF exists on disk.
pub fn document_row(data_dir: &Path, d: Document, sent: bool) -> Result<DocumentRow, CoreError> {
    let pdf = docs::pdf_path(data_dir, d.id);
    Ok(DocumentRow {
        id: d.id,
        kind: d.kind.as_str().to_string(),
        position_id: d.position_id,
        is_base: d.is_base,
        errors_json: json_string(&d.errors)?,
        source: d.source,
        status: d.status.as_str().to_string(),
        page_count: d.page_count,
        compiled_at: d.compiled_at.map(fmt_dt),
        pdf_path: pdf.is_file().then(|| pdf.to_string_lossy().into_owned()),
        sent,
        updated_at: fmt_dt(d.updated_at),
    })
}

pub fn revision_row(r: DocumentRevision) -> RevisionRow {
    RevisionRow {
        id: r.id,
        document_id: r.document_id,
        note: r.note,
        sent: r.sent,
        pdf_path: (!r.pdf_path.is_empty()).then_some(r.pdf_path),
        created_at: fmt_dt(r.created_at),
        source_chars: count(r.source.chars().count()),
    }
}

pub fn skill_row(s: model::skills::SkillCount) -> SkillRow {
    SkillRow {
        id: s.skill.id,
        name: s.skill.name,
        category: s.skill.category,
        aliases: s.skill.aliases,
        level: s.skill.level.as_str().to_string(),
        level_set_by_user: s.skill.level_set_by_user,
        positions: s.positions,
        required: s.required,
        good_fit: s.good_fit,
    }
}

pub fn application_row(a: model::services::ApplicationRow) -> ApplicationRow {
    ApplicationRow {
        id: a.id,
        title: a.title,
        company_name: a.company_name,
        status: a.status.as_str().to_string(),
        applied_at: a.applied_at.map(fmt_date),
        interviewed_at: a.interviewed_at.map(fmt_date),
        rejected_at: a.rejected_at.map(fmt_date),
    }
}

/// A scan run for the Scans page. Runs that never finished store `{}`: the counters read as zeros.
pub fn scan_run_row(r: model::runs::Run) -> Result<ScanRunRow, CoreError> {
    let summary: types::domain::ScanSummary = serde_json::from_value(r.summary.clone()).unwrap_or_default();
    Ok(ScanRunRow {
        id: r.id,
        started_at: fmt_dt(r.started_at),
        finished_at: r.finished_at.map(fmt_dt),
        summary_json: json_string(&summary)?,
        status: r.status.as_str().to_string(),
        total: r.total,
        done: r.done,
        failed: r.failed,
        error: r.error,
    })
}

pub fn run_row(r: model::runs::Run) -> Result<RunRow, CoreError> {
    Ok(RunRow {
        id: r.id,
        kind: r.kind.as_str().to_string(),
        status: r.status.as_str().to_string(),
        total: r.total,
        done: r.done,
        failed: r.failed,
        started_at: fmt_dt(r.started_at),
        finished_at: r.finished_at.map(fmt_dt),
        cancel_requested: r.cancel_requested,
        error: r.error,
        summary_json: json_string(&r.summary)?,
    })
}

pub fn started_run(s: mcp::runs::StartRunOutput) -> Result<StartedRun, CoreError> {
    Ok(StartedRun {
        run: run_row(s.run)?,
        already_running: s.already_running,
    })
}

pub fn snapshot_row(s: model::scans::SnapshotItem) -> SnapshotRow {
    let snap = s.snapshot;
    SnapshotRow {
        id: snap.id,
        run_id: snap.run_id,
        company_id: snap.company_id,
        company_name: s.company_name,
        adapter: snap.adapter,
        status: snap.status.as_str().to_string(),
        error: snap.error,
        jobs_found: snap.jobs_found,
        jobs_kept: snap.jobs_kept,
        jobs_new: snap.jobs_new,
        created_at: fmt_dt(snap.created_at),
    }
}

pub fn capture_row(c: model::captures::CaptureItem) -> CaptureRow {
    CaptureRow {
        id: c.capture.id,
        url: c.capture.url,
        title: c.capture.title,
        status: c.capture.status.as_str().to_string(),
        note: c.capture.note,
        company_name: c.company_name,
        created_at: fmt_dt(c.capture.created_at),
    }
}

/// `u32` offsets/limits from the UI to `usize`.
pub fn opt_usize(v: Option<u32>) -> Option<usize> {
    v.and_then(|n| usize::try_from(n).ok())
}

pub fn not_found(what: &str, id: Id) -> CoreError {
    CoreError::NotFound(format!("{what} {id}"))
}
