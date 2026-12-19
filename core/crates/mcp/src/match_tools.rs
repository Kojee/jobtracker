//! Match, skills and profile tools (package 11): export_matches, apply_matches, export_skills, apply_skills,
//! list_skills, export_profile, apply_profile. Ports the export_*/apply_* commands over `model`.
//!
//! Each export returns inline what the Python command wrote to its exchange file, merged with the summary it
//! printed on stdout (minus `out`).

use serde::Deserialize;
use types::mcp::{
    ApplyMatchesInput, ApplyMatchesOutput, ApplyProfileInput, ApplyProfileOutput, ApplySkillsInput, ApplySkillsOutput,
    ExportMatchesInput, ExportMatchesOutput, ExportProfileOutput, ExportSkillsInput, ExportSkillsOutput,
    ListSkillsInput, ListSkillsOutput, MatchDecision, MatchPosition, SkillStats, SkillsPosition,
};
use types::Result;

use crate::{tool, Core, Tool};

const DEFAULT_LIMIT: usize = 40;
/// How many of the user's decisions `export_matches` returns.
const DECISIONS_LIMIT: usize = 80;
const MATCH_MAX_DESC: usize = 6000;
const SKILLS_MAX_DESC: usize = 12000;

/// `export_profile` takes no arguments.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ExportProfileInput {
    /// Also return `application_fields` (the contact details the extension types into forms).
    #[serde(default)]
    pub include_application_fields: bool,
}

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "export_matches",
            "Profile, preferences, projects and a batch of open positions to score (newest first). Default: \
             unscored or stale-scored positions, excluding rejected/not interested; `all` re-scores every open \
             position, `position_ids` picks specific ones; `limit` default 40, `max_desc` default 6000 chars. \
             `cv_text` is only filled when the structured profile is empty. `decisions` lists the positions the \
             user passed on (with their `reason`) or pursued, to calibrate against; `skip_decisions` leaves it \
             out on later batches.",
            export_matches,
        )
        .read_only(),
        tool(
            "apply_matches",
            "Store scores: `matches` = [{id, score (0-100), rationale}]. Stamps each with the current profile \
             version and returns `updated` and `profile_version`.",
            apply_matches,
        ),
        tool(
            "export_skills",
            "Skill vocabulary, profile, projects and a batch of positions (with a description) whose technologies \
             are not extracted yet, newest first. `all` re-extracts, `include_closed` adds closed ones, \
             `position_ids` picks specific ones, `min_score` filters by match score; `limit` default 40, \
             `max_desc` default 12000 chars.",
            export_skills,
        )
        .read_only(),
        tool(
            "apply_skills",
            "Store extracted skills: `skills` = [{name, category, aliases, level}] adds or updates vocabulary \
             (a level the user set is kept), `positions` = [{id, skills: [name | {name, required}]}] replaces each \
             position's links; undeclared names are created as uncategorised unknowns.",
            apply_skills,
        ),
        tool(
            "list_skills",
            "The Skills page numbers: every skill asked for by at least one open position (closed ones too with \
             `include_closed`), with `positions`, `required` and `good_fit` counts and the user's level.",
            list_skills,
        )
        .read_only(),
        tool(
            "export_profile",
            "The raw CV text and current structured profile, preferences, projects and scan filters, plus \
             `has_cv` and `cv_chars`, for extracting a structured profile. `include_application_fields: true` \
             also returns the contact details used to fill application forms.",
            export_profile,
        )
        .read_only(),
        tool(
            "apply_profile",
            "Store the structured profile: `profile` (a JSON object) replaces the current one and bumps the \
             profile version (making existing scores stale). Returns the new `profile_version` and the `keys`.",
            apply_profile,
        ),
    ]
}

/// First `max` characters (Python `s[:max]`), never splitting a code point.
fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((byte, _)) => s[..byte].to_string(),
        None => s.to_string(),
    }
}

fn export_matches(core: &Core, input: ExportMatchesInput) -> Result<ExportMatchesOutput> {
    let profile = model::profile::get(&core.db)?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let max_desc = input.max_desc.unwrap_or(MATCH_MAX_DESC);
    let sel = model::services::select_match_positions(&core.db, input.all, &input.position_ids, limit)?;
    let positions: Vec<MatchPosition> = sel
        .positions
        .into_iter()
        .map(|item| {
            let p = item.position;
            MatchPosition {
                id: p.id,
                company: item.company_name,
                title: p.title,
                location: p.location,
                url: p.url,
                salary: p.salary,
                status: p.status.as_str().to_string(),
                description: truncate(&p.description, max_desc),
            }
        })
        .collect();
    let decisions = if input.skip_decisions {
        Vec::new()
    } else {
        model::services::match_decisions(&core.db, DECISIONS_LIMIT)?
            .into_iter()
            .map(|item| MatchDecision {
                id: item.position.id,
                company: item.company_name,
                title: item.position.title,
                location: item.position.location,
                status: item.position.status.as_str().to_string(),
                score: item.position.match_score,
                reason: item.position.pass_reason,
            })
            .collect()
    };
    let profile_empty = model::profile::data_is_empty(&profile.data);
    Ok(ExportMatchesOutput {
        decisions,
        profile_version: profile.version,
        cv_text: if profile_empty { profile.cv_text } else { String::new() },
        profile: profile.data,
        preferences: profile.preferences,
        projects: profile.projects,
        remaining_after_this_batch: sel.remaining_after_this_batch,
        count: positions.len(),
        positions,
        profile_empty,
    })
}

fn apply_matches(core: &Core, input: ApplyMatchesInput) -> Result<ApplyMatchesOutput> {
    let (updated, profile_version) = model::positions::apply_matches(&core.db, &input.matches)?;
    Ok(ApplyMatchesOutput {
        updated,
        profile_version,
    })
}

fn export_skills(core: &Core, input: ExportSkillsInput) -> Result<ExportSkillsOutput> {
    let profile = model::profile::get(&core.db)?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let max_desc = input.max_desc.unwrap_or(SKILLS_MAX_DESC);
    let sel = model::services::select_skill_positions(
        &core.db,
        input.all,
        input.include_closed,
        &input.position_ids,
        input.min_score,
        limit,
    )?;
    let positions: Vec<SkillsPosition> = sel
        .positions
        .into_iter()
        .map(|item| SkillsPosition {
            id: item.position.id,
            company: item.company_name,
            title: item.position.title,
            description: truncate(&item.position.description, max_desc),
        })
        .collect();
    let vocabulary = model::skills::vocabulary(&core.db)?;
    Ok(ExportSkillsOutput {
        profile_empty: model::profile::data_is_empty(&profile.data),
        profile: profile.data,
        projects: profile.projects,
        vocabulary_size: vocabulary.len(),
        vocabulary,
        remaining_after_this_batch: sel.remaining_after_this_batch,
        count: positions.len(),
        positions,
    })
}

fn apply_skills(core: &Core, input: ApplySkillsInput) -> Result<ApplySkillsOutput> {
    model::skills::apply_skills(&core.db, &input)
}

fn list_skills(core: &Core, input: ListSkillsInput) -> Result<ListSkillsOutput> {
    let s = model::skills::summary(&core.db, input.include_closed)?;
    Ok(ListSkillsOutput {
        positions_analysed: s.positions_analysed,
        good_fit_positions: s.good_fit_positions,
        good_fit_score: s.good_fit_score,
        skills: s
            .skills
            .into_iter()
            .map(|c| SkillStats {
                id: c.skill.id,
                name: c.skill.name,
                category: c.skill.category,
                aliases: c.skill.aliases,
                level: c.skill.level.as_str().to_string(),
                level_set_by_user: c.skill.level_set_by_user,
                positions: c.positions,
                required: c.required,
                good_fit: c.good_fit,
            })
            .collect(),
    })
}

fn export_profile(core: &Core, input: ExportProfileInput) -> Result<ExportProfileOutput> {
    let p = model::profile::get(&core.db)?;
    Ok(ExportProfileOutput {
        has_cv: !p.cv_text.is_empty(),
        cv_chars: p.cv_text.chars().count(),
        cv_file: p.cv_file,
        cv_uploaded_at: p.cv_uploaded_at,
        cv_text: p.cv_text,
        current_profile: p.data,
        preferences: p.preferences,
        projects: p.projects,
        filter_locations: p.filter_locations,
        filter_keywords: p.filter_keywords,
        filter_exclude_keywords: p.filter_exclude_keywords,
        filter_exclude_locations: p.filter_exclude_locations,
        application_fields: input.include_application_fields.then_some(p.application_fields),
    })
}

fn apply_profile(core: &Core, input: ApplyProfileInput) -> Result<ApplyProfileOutput> {
    let (out, change_id) = crate::ops::apply_profile(core, crate::ops::Actor::Agent, input.profile)?;
    Ok(ApplyProfileOutput { change_id, ..out })
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn truncate_counts_chars_not_bytes() {
        assert_eq!(truncate("héllo", 2), "hé");
        assert_eq!(truncate("日本語", 2), "日本");
        assert_eq!(truncate("abc", 10), "abc");
        assert_eq!(truncate("abc", 0), "");
    }
}
