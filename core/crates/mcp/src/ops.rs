//! Writes shared by the app (FFI), the extension API and the MCP tools, with everything each one implies, so the
//! three entry points behave the same.
//!
//! Each write is one transaction. What it changed is logged for undo (`model::changes`) when an agent made it, and
//! for deletes made in the app; other app and extension edits are not logged. A logged write returns its change id.

pub use model::changes::Actor;
use model::changes::{self, ChangeSet};
use model::companies::{self, CompanyPatch, NewCompany};
use model::positions::{self, PositionPatch};
use types::domain::{Company, Id};
use types::Result;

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

pub fn update_company(core: &Core, actor: Actor, id: Id, patch: CompanyPatch) -> Result<Logged<Company>> {
    write(core, actor, "update_company", false, || {
        let company = companies::update(&core.db, id, &patch)?;
        let fields = names(&[
            ("name", patch.name.is_some()),
            ("careers_url", patch.careers_url.is_some()),
            ("website", patch.website.is_some()),
            ("scrape_status", patch.scrape_status.is_some()),
            ("scrape_note", patch.scrape_note.is_some()),
            ("notes", patch.notes.is_some()),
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
    write(core, actor, "update_positions", false, || {
        let update = positions::update(&core.db, id, &patch)?;
        if update.became_applied {
            let documents = core.documents();
            for doc in model::documents::for_position(&core.db, id)? {
                documents.snapshot_sent(doc.id, "sent with application")?;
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
        ]);
        let status = patch
            .status
            .map(|s| format!(" (status {})", s.as_str()))
            .unwrap_or_default();
        let summary = format!("Edited {}: {fields}{status}", position_label(core, id)?);
        Ok(((), summary))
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

// --------------------------------------------------------------------------------- profile and answers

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
