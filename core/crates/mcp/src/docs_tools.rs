//! Document tools (package 12): find_positions, export_tailor, apply_tailor, compile_latex, export_prep,
//! apply_prep. Ports export_tailor/apply_tailor/export_prep/apply_prep over `model` + `docs`.

use std::sync::atomic::{AtomicU64, Ordering};

use types::domain::{Document, DocumentKind, Id, QuestionAnswer};
use types::mcp::{
    ApplyPrepInput, ApplyPrepOutput, ApplyTailorInput, CompileLatexInput, CompileLatexOutput, DocumentResult,
    ExportPrepInput, ExportPrepOutput, ExportTailorInput, FindPositionsInput, PositionSummary, PrepPosition,
    TailorBundle,
};
use types::{Error, Result};

use crate::{tool, Core, Tool};

/// Exact text of `services.write_tailor_files`' error.
pub const NO_BASE_CV: &str = "No base CV: upload a .tex CV on the Profile page first";

const FIND_LIMIT: usize = 15;
const PREP_LIMIT: usize = 8;
const PREP_MIN_SCORE: i32 = 70;
const STYLE_EXAMPLES: usize = 3;
const NOTE_MAX: usize = 300;
const LOG_TAIL: usize = 4000;

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "find_positions",
            "Find positions by words in company name or title (every word must match, case-insensitive), best \
             match score first. Use it to resolve \"tailor my CV for <company/role>\" to a position id.",
            find_positions,
        )
        .read_only(),
        tool(
            "export_tailor",
            "Everything needed to tailor the CV for one position: context (posting, match rationale, comments, \
             profile, preferences, projects, tailored CV info), base_tex (the profile's base CV) and current_tex \
             (the position's tailored CV so far, or the base).",
            export_tailor,
        )
        .read_only(),
        tool(
            "apply_tailor",
            "Save a tailored CV (full LaTeX source) as a new revision of the position's CV, creating it from the \
             base CV if needed, and compile it. Returns the compile status, errors and page count.",
            apply_tailor,
        ),
        tool(
            "compile_latex",
            "Compile a LaTeX source with Tectonic without saving anything, to check a draft before apply_tailor. \
             Returns ok, parsed errors, page count and the tail of the log.",
            compile_latex,
        )
        .read_only(),
        tool(
            "export_prep",
            "Select the next batch of positions to prepare applications for (top by priority, score >= min_score, \
             not prepared yet; or explicit position_ids), with the saved answers and up to 3 earlier cover letters \
             as style examples. No side effects.",
            export_prep,
        )
        .read_only(),
        tool(
            "apply_prep",
            "Save what was prepared for one position (tailored CV source, plain-text cover letter, \
             posting-specific answers, note) and put it in the Apply queue (prepared, status new -> looking).",
            apply_prep,
        ),
    ]
}

fn document_result(doc: &Document, created: bool, changed: bool) -> DocumentResult {
    DocumentResult {
        document_id: doc.id,
        created,
        changed,
        status: doc.status.as_str().to_string(),
        errors: doc.errors.clone(),
        page_count: doc.page_count,
    }
}

fn truncate_chars(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

fn tail_chars(s: &str, n: usize) -> &str {
    let count = s.chars().count();
    if count <= n {
        return s;
    }
    s.char_indices().nth(count - n).map_or("", |(i, _)| &s[i..])
}

pub fn find_positions(core: &Core, input: FindPositionsInput) -> Result<Vec<PositionSummary>> {
    let limit = input.limit.unwrap_or(FIND_LIMIT);
    Ok(model::positions::search(&core.db, &input.query, limit)?
        .into_iter()
        .map(|item| PositionSummary {
            id: item.position.id,
            company: item.company_name,
            title: item.position.title,
            location: item.position.location,
            score: item.position.match_score,
            status: item.position.status.as_str().to_string(),
        })
        .collect())
}

/// `services.write_tailor_files` without the files: base CV (created from the uploaded .tex on first use, as
/// Django's `get_base_cv()` did), current CV, context.
fn tailor_bundle(core: &Core, docs: &docs::Documents, position_id: Id) -> Result<TailorBundle> {
    let item = model::positions::get_item(&core.db, position_id)?;
    let base = docs
        .get_base_cv(true)?
        .filter(|b| !b.source.trim().is_empty())
        .ok_or_else(|| Error::Invalid(NO_BASE_CV.into()))?;
    let tailored = model::documents::for_position_kind(&core.db, position_id, DocumentKind::Cv)?;
    let context = model::services::tailor_context(&core.db, position_id)?;
    Ok(TailorBundle {
        context,
        current_tex: tailored
            .as_ref()
            .map_or_else(|| base.source.clone(), |d| d.source.clone()),
        base_tex: base.source,
        company: item.company_name,
        title: item.position.title,
        tailored_cv_exists: tailored.is_some(),
        description_chars: item.position.description.chars().count(),
    })
}

pub fn export_tailor(core: &Core, input: ExportTailorInput) -> Result<TailorBundle> {
    tailor_bundle(core, &core.documents(), input.position_id)
}

pub fn apply_tailor(core: &Core, input: ApplyTailorInput) -> Result<DocumentResult> {
    let docs = core.documents();
    let (doc, created) = docs.get_or_create_position_document(input.position_id, DocumentKind::Cv)?;
    // apply_tailor.py's `--note` default.
    let note = if input.note.trim().is_empty() {
        "tailored by Claude"
    } else {
        input.note.as_str()
    };
    let note = format!("/tailor: {note}");
    let changed = docs.save_source(doc.id, &input.tex, truncate_chars(&note, NOTE_MAX), true)?;
    let doc = model::documents::get(&core.db, doc.id)?;
    Ok(document_result(&doc, created, changed))
}

pub fn compile_latex(core: &Core, input: CompileLatexInput) -> Result<CompileLatexOutput> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let work_dir = core.data_dir.join("drafts").join(format!(
        "{}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed),
        nanos
    ));
    let outcome = core.documents().compile_draft(&input.tex, &work_dir);
    // Best effort: a leftover draft dir is harmless.
    let _ = std::fs::remove_dir_all(&work_dir);
    let outcome = outcome?;
    Ok(CompileLatexOutput {
        ok: outcome.ok,
        errors: outcome.errors,
        page_count: outcome.page_count,
        log_tail: tail_chars(&outcome.log, LOG_TAIL).to_string(),
    })
}

pub fn export_prep(core: &Core, input: ExportPrepInput) -> Result<ExportPrepOutput> {
    let selected = if input.position_ids.is_empty() {
        model::services::select_prep_positions(
            &core.db,
            input.limit.unwrap_or(PREP_LIMIT),
            input.min_score.unwrap_or(PREP_MIN_SCORE),
        )?
    } else {
        model::services::prep_positions_by_ids(&core.db, &input.position_ids)?
    };
    let docs = core.documents();
    let mut positions = Vec::with_capacity(selected.len());
    for item in selected {
        let id = item.position.id;
        let bundle = if input.include_bundles {
            Some(tailor_bundle(core, &docs, id)?)
        } else {
            None
        };
        positions.push(PrepPosition {
            id,
            company: item.company_name.clone(),
            title: item.position.title.clone(),
            score: item.position.match_score,
            priority: item.priority,
            posted: Some(item.freshness().date_naive().to_string()),
            already_prepared: item.position.prepared_at.is_some(),
            cv_sent: model::services::cv_sent(&core.db, id)?,
            bundle,
        });
    }
    let saved_answers = model::answers::list(&core.db)?
        .into_iter()
        .map(|a| QuestionAnswer {
            question: a.question,
            answer: a.answer,
        })
        .collect();
    Ok(ExportPrepOutput {
        count: positions.len(),
        positions,
        saved_answers,
        cover_letter_examples: model::services::style_examples(&core.db, STYLE_EXAMPLES)?,
    })
}

/// `apply_prep.apply_folder` for one position. Blank `cv_tex` / `cover_letter` count as not given. Like the
/// Python command (which skipped folders without draft.tex, cover_letter.txt or answers.json), at least one of
/// `cv_tex`, `cover_letter`, `answers` is required.
pub fn apply_prep(core: &Core, input: ApplyPrepInput) -> Result<ApplyPrepOutput> {
    let item = model::positions::get_item(&core.db, input.position_id)?;
    let cv_tex = input.cv_tex.as_deref().filter(|s| !s.trim().is_empty());
    let letter = input.cover_letter.as_deref().filter(|s| !s.trim().is_empty());
    if cv_tex.is_none() && letter.is_none() && input.answers.is_none() {
        return Err(Error::Invalid(
            "apply_prep: give at least one of cv_tex, cover_letter, answers".into(),
        ));
    }
    let docs = core.documents();
    let cv = match cv_tex {
        Some(tex) => {
            let (doc, created) = docs.get_or_create_position_document(item.position.id, DocumentKind::Cv)?;
            let changed = docs.save_source(doc.id, tex, "/prep: tailored CV", true)?;
            let doc = model::documents::get(&core.db, doc.id)?;
            Some(document_result(&doc, created, changed))
        }
        None => None,
    };
    let cover_letter = match letter {
        Some(text) => {
            let doc = docs.save_cover_letter(item.position.id, text, "/prep: cover letter")?;
            Some(document_result(&doc, false, false))
        }
        None => None,
    };
    let (_, answers) = model::positions::mark_prepared(
        &core.db,
        item.position.id,
        input.answers.as_deref(),
        input.note.as_deref(),
    )?;
    Ok(ApplyPrepOutput {
        id: item.position.id,
        company: item.company_name,
        title: item.position.title,
        cv,
        cover_letter,
        answers,
    })
}
