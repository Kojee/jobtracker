//! Reading and editing everything the app shows (docs/mcp-full-control.md): companies, positions, comments, saved
//! answers, profile settings, deletes and undo. Writes go through `ops` as the agent, so each returns the
//! `change_id` that undo_change takes.

use std::collections::HashSet;

use model::changes::{self, ChangeSet};
use model::companies::{self, CompanyItem};
use model::positions::{self, NewPosition, PositionFilter, PositionItem, PositionPatch, PositionSort};
use model::profile::ProfilePatch;
use serde::Deserialize;
use serde_json::{Map, Value};
use types::domain::{Id, PositionStatus, ScrapeStatus, Source};
use types::mcp::*;
use types::{Error, Result};

use crate::ops::{self, Actor, CompanyRef};
use crate::{tool, Core, Tool};

const LIST_LIMIT: usize = 50;
const MAX_LIST_LIMIT: usize = 500;
const CHANGES_LIMIT: usize = 20;

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_companies",
            "Companies with their open and new position counts, by name. Optional `search` (words in the name) and \
             `scrape_status` (untested, ok, unscrapable, paused).",
            list_companies,
        )
        .read_only(),
        tool(
            "list_positions",
            "Positions as the app lists them, best priority first: id, company, title, status, score, dates, \
             whether documents exist. Filters: `status`, `company_id`, `open_only`, `prepared_only`, \
             `hide_applied`, `hide_not_interested`, `min_score`, `unscored`, `skill_id`, `search` (title, company, \
             location). `sort`: priority, score, first_seen, company, title. Pages of `limit` (default 50) from \
             `offset`; `total` counts all matches. No descriptions: use get_position.",
            list_positions,
        )
        .read_only(),
        tool(
            "get_position",
            "One position with everything the app shows: description, status and dates, notes, next action, \
             contact, match score and rationale, prep note and answers, comments, required skills, and its CV and \
             cover letter documents.",
            get_position,
        )
        .read_only(),
        tool(
            "create_position",
            "Add a position by hand: `title`, the company by `company_id` or `company` name (created if missing), \
             optional `url`, `location`, `description`, `salary`, `status`, `applied_at` (YYYY-MM-DD), `notes`. When \
             the company already has a position with this URL it is returned with `created: false`. Returns the \
             position and its `change_id`.",
            create_position,
        )
        .destructive(false),
        tool(
            "update_positions",
            "Change positions: `position_ids` and the `fields` to set on all of them: `status` (new, looking, \
             applied, interviewed, offer, rejected, not_interested), `applied_at`/`interviewed_at`/`rejected_at` \
             (YYYY-MM-DD), `next_action`, `contact`, `notes`, `pass_reason` (why the user passed on it, with \
             not_interested), `is_open`, `location`, `salary`; `title`, `url` and \
             `description` only for one position. An empty string clears a field. Moving to applied, interviewed \
             or rejected stamps that date with today unless given; moving to applied freezes the CV and cover \
             letter as sent. All or nothing, one `change_id` for undo_change.",
            update_positions,
        )
        .destructive(false),
        tool(
            "add_comment",
            "Add a comment to a position (`position_id`, `text`), shown in the app's position drawer and used by \
             /tailor and /prep.",
            add_comment,
        )
        .destructive(false),
        tool(
            "update_comment",
            "Replace a comment's text (`comment_id`, `text`).",
            update_comment,
        )
        .destructive(false),
        tool(
            "list_answers",
            "Saved answers to common application-form questions (the Profile page), used by /prep and the browser \
             extension.",
            list_answers,
        )
        .read_only(),
        tool(
            "save_answer",
            "Save an answer to an application-form question: `question`, `answer`, and `answer_id` to change an \
             existing one (without it a new one is added).",
            save_answer,
        )
        .destructive(false),
        tool(
            "update_profile",
            "Change the profile settings: `preferences`, `projects`, the scan filters `filter_locations`, \
             `filter_keywords`, `filter_exclude_keywords`, `filter_exclude_locations` (each replaces the list), and \
             `application_fields` (contact details for forms, merged key by key; \"\" removes a key). Changing \
             preferences or projects makes existing match scores stale. Use apply_profile for the structured \
             profile.",
            update_profile,
        )
        .destructive(false),
        tool(
            "delete_item",
            "Delete a `kind` (company, position, comment, answer) by `id`. A company takes its positions, comments \
             and documents with it. Deleted positions stay out of future scans. For a posting the user is not \
             interested in, prefer update_positions with status not_interested: it stays visible in the app. \
             Returns a `change_id`: undo_change brings everything back.",
            delete_item,
        )
        .destructive(true),
        tool(
            "list_changes",
            "Recent changes made through these tools, and deletes made in the app, newest first: id, when, who \
             (`actor` agent or app), tool, summary, whether undone. `limit` default 20.",
            list_changes,
        )
        .read_only(),
        tool(
            "undo_change",
            "Revert a change by `change_id` (from a write tool's result or list_changes), all or nothing. Fails, \
             changing nothing, when something it changed was edited since; the error says what. The undo is a \
             change itself: undo it to redo.",
            undo_change,
        )
        .destructive(true),
    ]
}

// ------------------------------------------------------------------------------------------- converting

fn list_item(item: &PositionItem) -> PositionListItem {
    let p = &item.position;
    PositionListItem {
        id: p.id,
        company_id: p.company_id,
        company: item.company_name.clone(),
        title: p.title.clone(),
        location: p.location.clone(),
        url: p.url.clone(),
        salary: p.salary.clone(),
        status: p.status.as_str().to_string(),
        is_open: p.is_open,
        score: p.match_score,
        score_stale: item.score_stale,
        priority: item.priority,
        source: p.source.as_str().to_string(),
        first_seen_at: p.first_seen_at,
        posted_at: p.posted_at,
        applied_at: p.applied_at,
        prepared_at: p.prepared_at,
        next_action: p.next_action.clone(),
        comment_count: item.comment_count,
        has_tailored_cv: item.has_tailored_cv,
        has_cover_letter: item.has_cover_letter,
    }
}

fn detail(core: &Core, id: Id) -> Result<PositionDetail> {
    let item = positions::get_item(&core.db, id)?;
    let skills = model::skills::position_skills(&core.db, id)?
        .into_iter()
        .map(|s| PositionSkillInfo {
            skill_id: s.skill_id,
            name: s.name,
            level: s.level.as_str().to_string(),
            required: s.required,
        })
        .collect();
    let mut documents = Vec::new();
    for d in model::documents::for_position(&core.db, id)? {
        let (_, sent) = model::documents::revision_counts(&core.db, d.id)?;
        documents.push(PositionDocumentInfo {
            id: d.id,
            kind: d.kind.as_str().to_string(),
            status: d.status.as_str().to_string(),
            page_count: d.page_count,
            updated_at: d.updated_at,
            sent: sent > 0,
        });
    }
    Ok(PositionDetail {
        comments: model::comments::list(&core.db, id)?,
        company: item.company_name,
        priority: item.priority,
        score_stale: item.score_stale,
        position: item.position,
        skills,
        documents,
    })
}

fn change_info(s: ChangeSet) -> ChangeInfo {
    ChangeInfo {
        id: s.id,
        at: s.at,
        actor: s.actor,
        tool: s.tool,
        summary: s.summary,
        rows: s.rows,
        undoes: s.undoes,
        undone_at: s.undone_at,
    }
}

fn status(s: &str) -> Result<PositionStatus> {
    PositionStatus::parse(s.trim())
        .ok_or_else(|| Error::Invalid(format!("status must be one of {POSITION_STATUSES} (got {s:?})")))
}

/// "" clears, otherwise YYYY-MM-DD.
fn date(name: &str, v: Option<&str>) -> Result<Option<Option<chrono::NaiveDate>>> {
    Ok(match v.map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(s) => Some(Some(model::parse_date(s).ok_or_else(|| {
            Error::Invalid(format!("{name} must be a YYYY-MM-DD date (got {s:?})"))
        })?)),
    })
}

fn words_match(haystack: &str, query: &str) -> bool {
    let h = haystack.to_lowercase();
    query.split_whitespace().all(|w| h.contains(&w.to_lowercase()))
}

// ------------------------------------------------------------------------------------------- companies

fn list_companies(core: &Core, input: ListCompaniesInput) -> Result<Vec<CompanyListItem>> {
    let status = input
        .scrape_status
        .as_deref()
        .map(|s| {
            ScrapeStatus::parse(s).ok_or_else(|| {
                Error::Invalid(format!(
                    "scrape_status must be untested, ok, unscrapable or paused (got {s:?})"
                ))
            })
        })
        .transpose()?;
    let search = input.search.unwrap_or_default();
    Ok(companies::list(&core.db)?
        .into_iter()
        .filter(|c| status.is_none_or(|s| c.company.scrape_status == s))
        .filter(|c| words_match(&c.company.name, &search))
        .map(
            |CompanyItem {
                 company,
                 open_positions,
                 new_positions,
             }| CompanyListItem {
                company,
                open_positions,
                new_positions,
            },
        )
        .collect())
}

// ------------------------------------------------------------------------------------------- positions

fn list_positions(core: &Core, input: ListPositionsInput) -> Result<ListPositionsOutput> {
    let sort = match input.sort.as_deref().map(str::trim) {
        None | Some("") => PositionSort::default(),
        Some(s) => PositionSort::parse(s).ok_or_else(|| {
            Error::Invalid(format!(
                "sort must be priority, score, first_seen, company or title (got {s:?})"
            ))
        })?,
    };
    let limit = input.limit.unwrap_or(LIST_LIMIT).clamp(1, MAX_LIST_LIMIT);
    let offset = input.offset.unwrap_or(0);
    let mut filter = PositionFilter {
        status: input.status.as_deref().map(status).transpose()?,
        company_id: input.company_id,
        open_only: input.open_only,
        prepared_only: input.prepared_only,
        hide_applied: input.hide_applied,
        hide_not_interested: input.hide_not_interested,
        min_score: input.min_score,
        unscored: input.unscored,
        skill_id: input.skill_id,
        search: input.search.filter(|s| !s.trim().is_empty()),
        sort,
        ..Default::default()
    };
    let total = positions::count(&core.db, &filter)?;
    filter.limit = Some(limit);
    filter.offset = Some(offset);
    let positions = positions::list(&core.db, &filter)?.iter().map(list_item).collect();
    Ok(ListPositionsOutput {
        total,
        offset,
        positions,
    })
}

fn get_position(core: &Core, input: GetPositionInput) -> Result<PositionDetail> {
    detail(core, input.position_id)
}

fn create_position(core: &Core, input: CreatePositionInput) -> Result<CreatePositionOutput> {
    let company = match (input.company_id, input.company.filter(|n| !n.trim().is_empty())) {
        (Some(id), _) => CompanyRef::Id(id),
        (None, Some(name)) => CompanyRef::Name(name),
        (None, None) => return Err(Error::Invalid("give company_id or company".into())),
    };
    let new = NewPosition {
        title: input.title,
        url: input.url,
        location: input.location,
        description: input.description,
        salary: input.salary,
        notes: input.notes,
        source: Some(Source::Manual),
        status: input.status.as_deref().map(status).transpose()?,
        applied_at: date("applied_at", input.applied_at.as_deref())?.flatten(),
        ..Default::default()
    };
    let ((p, created), change_id) = ops::create_position(core, Actor::Agent, company, new)?;
    Ok(CreatePositionOutput {
        created,
        position: detail(core, p.id)?,
        change_id,
    })
}

fn update_positions(core: &Core, input: UpdatePositionsInput) -> Result<UpdatePositionsOutput> {
    let f = input.fields;
    let distinct: HashSet<Id> = input.position_ids.iter().copied().collect();
    if distinct.len() > 1 {
        for (name, given) in [
            ("title", f.title.is_some()),
            ("url", f.url.is_some()),
            ("description", f.description.is_some()),
        ] {
            if given {
                return Err(Error::Invalid(format!(
                    "{name} can only be set on one position at a time"
                )));
            }
        }
    }
    let patch = PositionPatch {
        status: f.status.as_deref().map(status).transpose()?,
        applied_at: date("applied_at", f.applied_at.as_deref())?,
        interviewed_at: date("interviewed_at", f.interviewed_at.as_deref())?,
        rejected_at: date("rejected_at", f.rejected_at.as_deref())?,
        next_action: f.next_action,
        contact: f.contact,
        notes: f.notes,
        pass_reason: f.pass_reason,
        is_open: f.is_open,
        location: f.location,
        salary: f.salary,
        title: f.title,
        url: f.url,
        description: f.description,
        ..Default::default()
    };
    let ((), change_id) = ops::update_positions(core, Actor::Agent, &input.position_ids, &patch)?;
    let mut seen = HashSet::new();
    let positions = input
        .position_ids
        .iter()
        .filter(|id| seen.insert(**id))
        .map(|id| positions::get_item(&core.db, *id).map(|i| list_item(&i)))
        .collect::<Result<Vec<_>>>()?;
    Ok(UpdatePositionsOutput {
        updated: positions.len(),
        positions,
        change_id,
    })
}

fn add_comment(core: &Core, input: AddCommentInput) -> Result<CommentOutput> {
    let (comment, change_id) = ops::add_comment(core, Actor::Agent, input.position_id, &input.text)?;
    Ok(CommentOutput { comment, change_id })
}

fn update_comment(core: &Core, input: UpdateCommentInput) -> Result<CommentOutput> {
    let (comment, change_id) = ops::update_comment(core, Actor::Agent, input.comment_id, &input.text)?;
    Ok(CommentOutput { comment, change_id })
}

// ------------------------------------------------------------------------------------ answers and profile

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct NoInput {}

fn list_answers(core: &Core, _: NoInput) -> Result<Vec<types::domain::Answer>> {
    model::answers::list(&core.db)
}

fn save_answer(core: &Core, input: SaveAnswerInput) -> Result<AnswerOutput> {
    let (answer, change_id) = ops::save_answer(core, Actor::Agent, input.answer_id, &input.question, &input.answer)?;
    Ok(AnswerOutput { answer, change_id })
}

fn update_profile(core: &Core, input: UpdateProfileInput) -> Result<ProfileSettingsOutput> {
    let application_fields = match input.application_fields {
        None => None,
        Some(changes) => {
            let mut fields: Map<String, Value> = match model::profile::get(&core.db)?.application_fields {
                Value::Object(m) => m,
                _ => Map::new(),
            };
            for (key, value) in changes {
                match value {
                    Value::Null => {
                        fields.remove(&key);
                    }
                    Value::String(s) if s.is_empty() => {
                        fields.remove(&key);
                    }
                    Value::String(s) => {
                        fields.insert(key, Value::String(s));
                    }
                    other => {
                        return Err(Error::Invalid(format!(
                            "application_fields.{key} must be a string (got {other})"
                        )))
                    }
                }
            }
            Some(Value::Object(fields))
        }
    };
    let patch = ProfilePatch {
        data: None,
        preferences: input.preferences,
        projects: input.projects,
        filter_locations: input.filter_locations,
        filter_keywords: input.filter_keywords,
        filter_exclude_keywords: input.filter_exclude_keywords,
        filter_exclude_locations: input.filter_exclude_locations,
        application_fields,
    };
    let (p, change_id) = ops::update_profile(core, Actor::Agent, patch)?;
    Ok(ProfileSettingsOutput {
        version: p.version,
        preferences: p.preferences,
        projects: p.projects,
        filter_locations: p.filter_locations,
        filter_keywords: p.filter_keywords,
        filter_exclude_keywords: p.filter_exclude_keywords,
        filter_exclude_locations: p.filter_exclude_locations,
        application_fields: p.application_fields,
        change_id,
    })
}

// ------------------------------------------------------------------------------------- delete and undo

fn delete_item(core: &Core, input: DeleteItemInput) -> Result<DeleteItemOutput> {
    let id = input.id;
    let mut out = DeleteItemOutput {
        deleted: String::new(),
        positions_hidden: None,
        applications_hidden: None,
        change_id: None,
    };
    out.change_id = match input.kind.trim() {
        "company" => {
            let filter = PositionFilter {
                company_id: Some(id),
                ..Default::default()
            };
            let hidden = positions::list(&core.db, &filter)?;
            out.positions_hidden = Some(hidden.len());
            out.applications_hidden = Some(
                hidden
                    .iter()
                    .filter(|i| {
                        i.position.applied_at.is_some() || positions::APPLIED_STATUSES.contains(&i.position.status)
                    })
                    .count(),
            );
            ops::delete_company(core, Actor::Agent, id)?.1
        }
        "position" => ops::delete_position(core, Actor::Agent, id)?.1,
        "comment" => ops::delete_comment(core, Actor::Agent, id)?.1,
        "answer" => ops::delete_answer(core, Actor::Agent, id)?.1,
        other => {
            return Err(Error::Invalid(format!(
                "kind must be company, position, comment or answer (got {other:?})"
            )))
        }
    };
    out.deleted = match out.change_id {
        Some(change) => changes::get(&core.db, change)?.summary,
        None => format!("{} {id}", input.kind.trim()),
    };
    Ok(out)
}

fn list_changes(core: &Core, input: ListChangesInput) -> Result<Vec<ChangeInfo>> {
    let actor = input
        .actor
        .as_deref()
        .map(|a| Actor::parse(a).ok_or_else(|| Error::Invalid(format!("actor must be agent or app (got {a:?})"))))
        .transpose()?;
    let limit = input.limit.unwrap_or(CHANGES_LIMIT).clamp(1, MAX_LIST_LIMIT);
    Ok(changes::list(&core.db, limit, actor)?
        .into_iter()
        .map(change_info)
        .collect())
}

fn undo_change(core: &Core, input: UndoChangeInput) -> Result<UndoChangeOutput> {
    let (undone, change_id) = ops::undo_change(core, Actor::Agent, input.change_id)?;
    Ok(UndoChangeOutput {
        undone: change_info(undone),
        change_id,
    })
}
