//! Writes shared by the app (FFI), the extension API and the MCP tools, with everything each one implies, so the
//! three entry points behave the same.
//!
//! Each write is one transaction. What it changed is logged for undo (`model::changes`) when an agent made it, and
//! for deletes made in the app; other app and extension edits are not logged. A logged write returns its change id.

use chrono::Local;
pub use model::changes::Actor;
use model::changes::{self, ChangeSet};
use model::companies::{self, CompanyPatch, NewCompany};
use model::positions::{self, NewPosition, PositionFilter, PositionPatch};
use model::profile::ProfilePatch;
use types::domain::{Answer, Comment, Company, Id, Position, PositionStatus, Profile};
use types::urls::normalize_url;
use types::{Error, Result};

use crate::Core;

/// The result of a write and the change that undoes it, when it was logged and changed something.
pub type Logged<T> = (T, Option<Id>);

fn logged(actor: Actor, delete: bool) -> bool {
    actor == Actor::Agent || (delete && actor == Actor::App)
}

fn write<T>(
    core: &Core,
    actor: Actor,
    tool: &str,
    delete: bool,
    f: impl FnOnce() -> Result<(T, String)>,
) -> Result<Logged<T>> {
    if logged(actor, delete) {
        changes::record(&core.db, actor, tool, f)
    } else {
        Ok((core.db.atomic(f)?.0, None))
    }
}

fn names(fields: &[(&'static str, bool)]) -> String {
    let set: Vec<&str> = fields.iter().filter(|(_, given)| *given).map(|(n, _)| *n).collect();
    if set.is_empty() {
        "nothing".into()
    } else {
        set.join(", ")
    }
}

// ------------------------------------------------------------------------------------------ companies

/// Add a company, or return the one with this name (ignoring case) unchanged. A deleted one is restored. Returns
/// (company, created).
pub fn create_company(core: &Core, actor: Actor, new: NewCompany) -> Result<Logged<(Company, bool)>> {
    write(core, actor, "create_company", false, || {
        let (company, created) = companies::get_or_create(&core.db, &new)?;
        let summary = format!("Added company {}", company.name);
        Ok(((company, created), summary))
    })
}

/// Change a company's fields; `checked_today` records that the user checked its site by hand today.
pub fn update_company(
    core: &Core,
    actor: Actor,
    id: Id,
    patch: CompanyPatch,
    checked_today: bool,
) -> Result<Logged<Company>> {
    write(core, actor, "update_company", false, || {
        let mut company = companies::update(&core.db, id, &patch)?;
        if checked_today {
            company = companies::mark_checked_manually(&core.db, id)?;
        }
        let fields = names(&[
            ("name", patch.name.is_some()),
            ("careers_url", patch.careers_url.is_some()),
            ("website", patch.website.is_some()),
            ("scrape_status", patch.scrape_status.is_some()),
            ("scrape_note", patch.scrape_note.is_some()),
            ("notes", patch.notes.is_some()),
            ("checked today", checked_today),
        ]);
        let summary = format!("Edited company {}: {fields}", company.name);
        Ok((company, summary))
    })
}

/// Hide a company with its positions (see `companies::delete`).
pub fn delete_company(core: &Core, actor: Actor, id: Id) -> Result<Logged<()>> {
    write(core, actor, "delete_item", true, || {
        let company = companies::get(&core.db, id)?;
        let filter = positions::PositionFilter {
            company_id: Some(id),
            ..Default::default()
        };
        let n = positions::count(&core.db, &filter)?;
        companies::delete(&core.db, id)?;
        let positions = if n == 1 {
            "1 position".to_string()
        } else {
            format!("{n} positions")
        };
        let summary = format!("Deleted company {} and its {positions}", company.name);
        Ok(((), summary))
    })
}

// ------------------------------------------------------------------------------------------ positions

fn position_label(core: &Core, id: Id) -> Result<String> {
    let item = positions::get_item(&core.db, id)?;
    Ok(format!("{} at {}", item.position.title, item.company_name))
}

/// Change a position. When its status becomes `applied`, its CV and cover letter are frozen as sent revisions
/// (undoing the change removes them again).
pub fn update_position(core: &Core, actor: Actor, id: Id, patch: PositionPatch) -> Result<Logged<()>> {
    update_positions(core, actor, &[id], &patch)
}

/// `update_position` for several positions at once: one change, all or nothing.
pub fn update_positions(core: &Core, actor: Actor, ids: &[Id], patch: &PositionPatch) -> Result<Logged<()>> {
    let mut ids = ids.to_vec();
    ids.dedup();
    if ids.is_empty() {
        return Err(Error::Invalid("no position ids given".into()));
    }
    write(core, actor, "update_positions", false, || {
        for &id in &ids {
            let update = positions::update(&core.db, id, patch)?;
            if update.became_applied {
                let documents = core.documents();
                for doc in model::documents::for_position(&core.db, id)? {
                    documents.snapshot_sent(doc.id, "sent with application")?;
                }
            }
        }
        let fields = names(&[
            ("company", patch.company_id.is_some()),
            ("title", patch.title.is_some()),
            ("url", patch.url.is_some()),
            ("location", patch.location.is_some()),
            ("description", patch.description.is_some()),
            ("salary", patch.salary.is_some()),
            ("external_id", patch.external_id.is_some()),
            ("source", patch.source.is_some()),
            ("status", patch.status.is_some()),
            ("applied_at", patch.applied_at.is_some()),
            ("interviewed_at", patch.interviewed_at.is_some()),
            ("rejected_at", patch.rejected_at.is_some()),
            ("next_action", patch.next_action.is_some()),
            ("contact", patch.contact.is_some()),
            ("notes", patch.notes.is_some()),
            ("is_open", patch.is_open.is_some()),
            ("prep_note", patch.prep_note.is_some()),
            ("prep_answers", patch.prep_answers.is_some()),
            ("pass_reason", patch.pass_reason.is_some()),
        ]);
        let status = patch
            .status
            .map(|s| format!(" (status {})", s.as_str()))
            .unwrap_or_default();
        let target = match ids.as_slice() {
            [one] => position_label(core, *one)?,
            many => format!("{} positions", many.len()),
        };
        Ok(((), format!("Edited {target}: {fields}{status}")))
    })
}

/// The company of a new position.
pub enum CompanyRef {
    Id(Id),
    /// Created when missing (case-insensitive match).
    Name(String),
}

/// The live position of `company_id` whose URL is `url` (normalised).
fn position_by_url(core: &Core, company_id: Id, url: &str) -> Result<Option<Position>> {
    let filter = PositionFilter {
        company_id: Some(company_id),
        ..Default::default()
    };
    let norm = normalize_url(url);
    Ok(positions::list(&core.db, &filter)?
        .into_iter()
        .map(|item| item.position)
        .find(|p| !p.url.is_empty() && normalize_url(&p.url) == norm))
}

/// Add a position by hand. When the company already has one with this URL, that one is returned unchanged
/// (`false`); one deleted earlier is restored. A status of applied, interviewed or rejected stamps its date with
/// today unless given. Returns (position, created).
pub fn create_position(
    core: &Core,
    actor: Actor,
    company: CompanyRef,
    mut new: NewPosition,
) -> Result<Logged<(Position, bool)>> {
    write(core, actor, "create_position", false, || {
        let company = match company {
            CompanyRef::Id(id) => companies::get(&core.db, id)?,
            CompanyRef::Name(name) => {
                let new = NewCompany {
                    name,
                    ..Default::default()
                };
                companies::get_or_create(&core.db, &new)?.0
            }
        };
        new.company_id = company.id;
        if !new.url.trim().is_empty() {
            if let Some(p) = position_by_url(core, company.id, &new.url)? {
                let summary = format!("Found position {} at {}", p.title, company.name);
                return Ok(((p, false), summary));
            }
        }
        let today = Local::now().date_naive();
        match new.status {
            Some(PositionStatus::Applied) => new.applied_at = new.applied_at.or(Some(today)),
            Some(PositionStatus::Interviewed) => new.interviewed_at = new.interviewed_at.or(Some(today)),
            Some(PositionStatus::Rejected) => new.rejected_at = new.rejected_at.or(Some(today)),
            _ => {}
        }
        let p = positions::create(&core.db, &new)?;
        let summary = format!("Added position {} at {}", p.title, company.name);
        Ok(((p, true), summary))
    })
}

/// Hide a position (see `positions::delete`). Its documents and their files stay.
pub fn delete_position(core: &Core, actor: Actor, id: Id) -> Result<Logged<()>> {
    write(core, actor, "delete_item", true, || {
        let summary = format!("Deleted position {}", position_label(core, id)?);
        positions::delete(&core.db, id)?;
        Ok(((), summary))
    })
}

pub fn delete_comment(core: &Core, actor: Actor, id: Id) -> Result<Logged<()>> {
    write(core, actor, "delete_item", true, || {
        let comment = model::comments::get(&core.db, id)?;
        let summary = format!("Deleted a comment on {}", position_label(core, comment.position_id)?);
        model::comments::delete(&core.db, id)?;
        Ok(((), summary))
    })
}

pub fn add_comment(core: &Core, actor: Actor, position_id: Id, text: &str) -> Result<Logged<Comment>> {
    write(core, actor, "add_comment", false, || {
        let label = position_label(core, position_id)?;
        let comment = model::comments::create(&core.db, position_id, text)?;
        Ok((comment, format!("Commented on {label}")))
    })
}

pub fn update_comment(core: &Core, actor: Actor, id: Id, text: &str) -> Result<Logged<Comment>> {
    if text.trim().is_empty() {
        return Err(Error::Invalid(
            "comment text is required; delete the comment instead".into(),
        ));
    }
    write(core, actor, "update_comment", false, || {
        let comment = model::comments::get(&core.db, id)?;
        let label = position_label(core, comment.position_id)?;
        let comment = model::comments::update(&core.db, id, text)?;
        Ok((comment, format!("Edited a comment on {label}")))
    })
}

// --------------------------------------------------------------------------------- profile and answers

/// Add a saved answer (`id` None) or change one.
pub fn save_answer(core: &Core, actor: Actor, id: Option<Id>, question: &str, answer: &str) -> Result<Logged<Answer>> {
    if question.trim().is_empty() {
        return Err(Error::Invalid("question is required".into()));
    }
    write(core, actor, "save_answer", false, || {
        let saved = match id {
            None => model::answers::create(&core.db, question, answer)?,
            Some(id) => model::answers::update(&core.db, id, Some(question), Some(answer))?,
        };
        Ok((saved, format!("Saved the answer to {question:?}")))
    })
}

pub fn update_profile(core: &Core, actor: Actor, patch: ProfilePatch) -> Result<Logged<Profile>> {
    write(core, actor, "update_profile", false, || {
        let fields = names(&[
            ("structured profile", patch.data.is_some()),
            ("preferences", patch.preferences.is_some()),
            ("projects", patch.projects.is_some()),
            ("filter_locations", patch.filter_locations.is_some()),
            ("filter_keywords", patch.filter_keywords.is_some()),
            ("filter_exclude_keywords", patch.filter_exclude_keywords.is_some()),
            ("filter_exclude_locations", patch.filter_exclude_locations.is_some()),
            ("application_fields", patch.application_fields.is_some()),
        ]);
        let profile = model::profile::update(&core.db, &patch)?;
        Ok((profile, format!("Edited the profile: {fields}")))
    })
}

pub fn delete_answer(core: &Core, actor: Actor, id: Id) -> Result<Logged<()>> {
    write(core, actor, "delete_item", true, || {
        let answer = model::answers::get(&core.db, id)?;
        model::answers::delete(&core.db, id)?;
        Ok(((), format!("Deleted the saved answer to {:?}", answer.question)))
    })
}

/// Replace the structured profile (`apply_profile`).
pub fn apply_profile(
    core: &Core,
    actor: Actor,
    data: serde_json::Value,
) -> Result<Logged<types::mcp::ApplyProfileOutput>> {
    write(core, actor, "apply_profile", false, || {
        let out = model::profile::apply_extracted(&core.db, data)?;
        let summary = format!("Replaced the structured profile (version {})", out.profile_version);
        Ok((out, summary))
    })
}

// ------------------------------------------------------------------------------------------------- undo

/// Revert a change (see `model::changes::undo`). Returns the change undone and the id of the undo itself.
pub fn undo_change(core: &Core, actor: Actor, id: Id) -> Result<Logged<ChangeSet>> {
    changes::undo(&core.db, actor, id)
}
