//! `skill` and `position_skill` tables. Ported from `apply_skills.py`, `export_skills.py` (vocabulary) and the
//! `skills` / `skill` views.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use types::domain::{Id, Skill, SkillLevel, GOOD_FIT_SCORE};
use types::mcp::{ApplySkillsInput, ApplySkillsOutput, SkillVocabularyEntry};
use types::{Error, Result};

use crate::sql::{self, not_found, now_text, SqlResult};
use crate::Db;

const COLS: &str = "skill.id, skill.name, skill.category, skill.aliases, skill.level, skill.level_set_by_user, \
    skill.created_at";

fn from_row(r: &Row) -> rusqlite::Result<Skill> {
    Ok(Skill {
        id: r.get(0)?,
        name: r.get(1)?,
        category: r.get(2)?,
        aliases: sql::json(r, 3)?,
        level: sql::enum_col(r, 4, SkillLevel::parse)?,
        level_set_by_user: r.get(5)?,
        created_at: sql::dt(r, 6)?,
    })
}

fn get_c(c: &Connection, id: Id) -> Result<Skill> {
    c.query_row(&format!("SELECT {COLS} FROM skill WHERE id = ?1"), [id], from_row)
        .optional()
        .db()?
        .ok_or_else(|| not_found("skill", id))
}

pub fn get(db: &Db, id: Id) -> Result<Skill> {
    get_c(&db.conn(), id)
}

fn list_c(c: &Connection) -> Result<Vec<Skill>> {
    let mut stmt = c.prepare(&format!("SELECT {COLS} FROM skill ORDER BY name")).db()?;
    let rows = stmt.query_map([], from_row).db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

/// Every skill, by name.
pub fn list(db: &Db) -> Result<Vec<Skill>> {
    list_c(&db.conn())
}

/// What `/skills` sees as the existing vocabulary.
pub fn vocabulary(db: &Db) -> Result<Vec<SkillVocabularyEntry>> {
    Ok(list(db)?
        .into_iter()
        .map(|s| SkillVocabularyEntry {
            name: s.name,
            category: s.category,
            aliases: s.aliases,
            level: s.level.as_str().to_string(),
            level_set_by_user: s.level_set_by_user,
        })
        .collect())
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Lowercased name and every alias -> skill. The first skill (by name) wins a shared spelling.
fn index_c(c: &Connection) -> Result<HashMap<String, Skill>> {
    let mut idx = HashMap::new();
    for s in list_c(c)? {
        for n in std::iter::once(&s.name).chain(s.aliases.iter()) {
            idx.entry(key(n)).or_insert_with(|| s.clone());
        }
    }
    Ok(idx)
}

pub fn index(db: &Db) -> Result<HashMap<String, Skill>> {
    index_c(&db.conn())
}

fn create_c(c: &Connection, name: &str, category: &str, aliases: &[String], level: SkillLevel) -> Result<Skill> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("skill name is required".into()));
    }
    c.execute(
        "INSERT INTO skill (name, category, aliases, level, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, category, sql::to_json(aliases)?, level.as_str(), now_text()],
    )
    .db()?;
    get_c(c, c.last_insert_rowid())
}

pub fn create(db: &Db, name: &str, category: &str, aliases: &[String], level: SkillLevel) -> Result<Skill> {
    create_c(&db.conn(), name, category, aliases, level)
}

/// Store name, category, aliases, level and the user flag of `skill`.
pub fn save(db: &Db, skill: &Skill) -> Result<Skill> {
    let c = db.conn();
    save_c(&c, skill)?;
    get_c(&c, skill.id)
}

fn save_c(c: &Connection, s: &Skill) -> Result<()> {
    let n = c
        .execute(
            "UPDATE skill SET name = ?1, category = ?2, aliases = ?3, level = ?4, level_set_by_user = ?5 WHERE id = ?6",
            params![
                s.name,
                s.category,
                sql::to_json(&s.aliases)?,
                s.level.as_str(),
                s.level_set_by_user,
                s.id
            ],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("skill", s.id));
    }
    Ok(())
}

/// The user picked a level on the Skills page: `/skills` never overwrites it afterwards.
pub fn set_level(db: &Db, id: Id, level: SkillLevel) -> Result<Skill> {
    let c = db.conn();
    let n = c
        .execute(
            "UPDATE skill SET level = ?1, level_set_by_user = 1 WHERE id = ?2",
            params![level.as_str(), id],
        )
        .db()?;
    if n == 0 {
        return Err(not_found("skill", id));
    }
    get_c(&c, id)
}

fn parse_level(s: &str) -> Result<SkillLevel> {
    SkillLevel::parse(s).ok_or_else(|| Error::Invalid(format!("{s} is not a valid skill level")))
}

/// `apply_skills.apply`: add or update vocabulary entries, then replace each listed position's skill links and
/// stamp `skills_extracted_at`. Unknown skills referenced by positions are created uncategorised. One
/// transaction.
pub fn apply_skills(db: &Db, input: &ApplySkillsInput) -> Result<ApplySkillsOutput> {
    let c = db.conn();
    let tx = c.unchecked_transaction().db()?;
    let mut idx = index_c(&tx)?;
    let mut created = Vec::new();
    let mut updated = 0;
    for row in &input.skills {
        let name = row.name.trim();
        let level = match row.level.as_deref().filter(|l| !l.is_empty()) {
            Some(l) => Some(parse_level(l)?),
            None => None,
        };
        let skill = match idx.get(&key(name)) {
            None => {
                let s = create_c(
                    &tx,
                    name,
                    &row.category,
                    &row.aliases,
                    level.unwrap_or(SkillLevel::Unknown),
                )?;
                created.push(name.to_string());
                s
            }
            Some(existing) => {
                let mut s = existing.clone();
                if !row.category.is_empty() {
                    s.category = row.category.clone();
                }
                let mut aliases: Vec<String> = s.aliases.iter().chain(row.aliases.iter()).cloned().collect();
                aliases.sort();
                aliases.dedup();
                aliases.retain(|a| *a != s.name);
                s.aliases = aliases;
                if let Some(l) = level {
                    if !s.level_set_by_user {
                        s.level = l;
                    }
                }
                save_c(&tx, &s)?;
                updated += 1;
                s
            }
        };
        for n in std::iter::once(&skill.name).chain(skill.aliases.iter()) {
            idx.entry(key(n)).or_insert_with(|| skill.clone());
        }
        // Later rows must see this row's changes (aliases, level) for the same skill.
        for v in idx.values_mut() {
            if v.id == skill.id {
                *v = skill.clone();
            }
        }
    }

    let now = now_text();
    let (mut n_positions, mut n_links) = (0, 0);
    for row in &input.positions {
        let exists: Option<i64> = tx
            .query_row("SELECT id FROM live_position WHERE id = ?1", [row.id], |r| r.get(0))
            .optional()
            .db()?;
        if exists.is_none() {
            continue;
        }
        // Insertion order kept so links are stored in the order the agent listed them.
        let mut links: Vec<(Id, bool)> = Vec::new();
        for item in &row.skills {
            let name = item.name().trim();
            let skill_id = match idx.get(&key(name)) {
                Some(s) => s.id,
                None => {
                    let s = create_c(&tx, name, "", &[], SkillLevel::Unknown)?;
                    created.push(name.to_string());
                    let id = s.id;
                    idx.insert(key(name), s);
                    id
                }
            };
            // Listed twice (e.g. required and nice-to-have): required wins.
            match links.iter_mut().find(|(id, _)| *id == skill_id) {
                Some(link) => link.1 = link.1 || item.required(),
                None => links.push((skill_id, item.required())),
            }
        }
        replace_links_c(&tx, row.id, &links)?;
        tx.execute(
            "UPDATE position SET skills_extracted_at = ?1 WHERE id = ?2",
            params![now, row.id],
        )
        .db()?;
        n_positions += 1;
        n_links += links.len();
    }
    tx.commit().db()?;
    Ok(ApplySkillsOutput {
        positions: n_positions,
        links: n_links,
        skills_created: created,
        skills_updated: updated,
    })
}

fn replace_links_c(c: &Connection, position_id: Id, links: &[(Id, bool)]) -> Result<()> {
    c.execute("DELETE FROM position_skill WHERE position_id = ?1", [position_id])
        .db()?;
    let mut stmt = c
        .prepare("INSERT INTO position_skill (position_id, skill_id, required) VALUES (?1, ?2, ?3)")
        .db()?;
    for (skill_id, required) in links {
        stmt.execute(params![position_id, skill_id, required]).db()?;
    }
    Ok(())
}

/// Replace a position's skill links with `(skill_id, required)` pairs.
pub fn replace_position_links(db: &Db, position_id: Id, links: &[(Id, bool)]) -> Result<()> {
    let c = db.conn();
    let tx = c.unchecked_transaction().db()?;
    replace_links_c(&tx, position_id, links)?;
    tx.commit().db()
}

/// A skill a position asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionSkillItem {
    pub skill_id: Id,
    pub name: String,
    pub level: SkillLevel,
    pub required: bool,
}

/// Required ones first, then by name.
pub fn position_skills(db: &Db, position_id: Id) -> Result<Vec<PositionSkillItem>> {
    let c = db.conn();
    let mut stmt = c
        .prepare(
            "SELECT s.id, s.name, s.level, ps.required FROM position_skill ps JOIN skill s ON s.id = ps.skill_id
             WHERE ps.position_id = ?1 ORDER BY ps.required DESC, s.name",
        )
        .db()?;
    let rows = stmt
        .query_map([position_id], |r| {
            Ok(PositionSkillItem {
                skill_id: r.get(0)?,
                name: r.get(1)?,
                level: sql::enum_col(r, 2, SkillLevel::parse)?,
                required: r.get(3)?,
            })
        })
        .db()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().db()
}

/// One row of the Skills page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillCount {
    #[serde(flatten)]
    pub skill: Skill,
    pub positions: u32,
    pub required: u32,
    pub good_fit: u32,
}

/// `GET /api/skills/`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillsSummary {
    /// Positions with at least one extracted skill (open ones unless `include_closed`).
    pub positions_analysed: u32,
    pub good_fit_positions: u32,
    pub good_fit_score: i32,
    pub skills: Vec<SkillCount>,
}

/// Every skill asked for by at least one position (open only unless `include_closed`), with how many positions
/// ask for it, how many require it and how many of those are a good fit. Ordered by name.
pub fn summary(db: &Db, include_closed: bool) -> Result<SkillsSummary> {
    let c = db.conn();
    let open = if include_closed { "1" } else { "p.is_open = 1" };
    let (analysed, good_fit_positions): (u32, u32) = c
        .query_row(
            &format!(
                "SELECT COUNT(*), COALESCE(SUM(p.match_score >= ?1), 0) FROM live_position p
                 WHERE {open} AND EXISTS (SELECT 1 FROM position_skill ps WHERE ps.position_id = p.id)"
            ),
            [GOOD_FIT_SCORE],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .db()?;
    let mut stmt = c
        .prepare(&format!(
            "SELECT {COLS}, COUNT(*), COALESCE(SUM(ps.required), 0), COALESCE(SUM(p.match_score >= ?1), 0)
             FROM skill JOIN position_skill ps ON ps.skill_id = skill.id JOIN live_position p ON p.id = ps.position_id
             WHERE {open}
             GROUP BY skill.id ORDER BY skill.name"
        ))
        .db()?;
    let rows = stmt
        .query_map([GOOD_FIT_SCORE], |r| {
            Ok(SkillCount {
                skill: from_row(r)?,
                positions: r.get(7)?,
                required: r.get(8)?,
                good_fit: r.get(9)?,
            })
        })
        .db()?;
    let skills = rows.collect::<rusqlite::Result<Vec<_>>>().db()?;
    Ok(SkillsSummary {
        positions_analysed: analysed,
        good_fit_positions,
        good_fit_score: GOOD_FIT_SCORE,
        skills,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companies::{self, NewCompany};
    use crate::positions::{self, NewPosition, PositionFilter};
    use types::mcp::{PositionSkillRef, PositionSkills, SkillDeclaration};

    fn decl(name: &str, category: &str, aliases: &[&str], level: Option<&str>) -> SkillDeclaration {
        SkillDeclaration {
            name: name.into(),
            category: category.into(),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
            level: level.map(String::from),
        }
    }

    fn full(name: &str, required: bool) -> PositionSkillRef {
        PositionSkillRef::Full {
            name: name.into(),
            required,
        }
    }

    // SkillsTests.test_apply_resolves_aliases_and_counts_open_positions
    #[test]
    fn apply_resolves_aliases_and_counts_open_positions() {
        let db = Db::open_in_memory().unwrap();
        let co = companies::create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let mk = |title: &str, desc: &str, score: Option<i32>, open: bool| {
            positions::create(
                &db,
                &NewPosition {
                    company_id: co.id,
                    title: title.into(),
                    description: desc.into(),
                    match_score: score,
                    is_open: Some(open),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let p1 = mk("Backend", "Go, k8s", Some(70), true);
        let p2 = mk("Platform", "Kubernetes", Some(20), true);
        let closed = mk("Old", "Go", None, false);
        let out = apply_skills(
            &db,
            &ApplySkillsInput {
                skills: vec![
                    decl("Kubernetes", "infra", &["k8s"], None),
                    decl("Go", "language", &[], Some("known")),
                ],
                positions: vec![
                    PositionSkills {
                        id: p1.id,
                        skills: vec![full("go", true), full("k8s", false)],
                    },
                    PositionSkills {
                        id: p2.id,
                        skills: vec![full("Kubernetes", true), PositionSkillRef::Name("Terraform".into())],
                    },
                    PositionSkills {
                        id: closed.id,
                        skills: vec![PositionSkillRef::Name("Go".into())],
                    },
                    PositionSkills {
                        id: 9999,
                        skills: vec![PositionSkillRef::Name("Go".into())],
                    },
                ],
            },
        )
        .unwrap();
        assert_eq!((out.positions, out.links), (3, 5));
        assert_eq!(out.skills_created, ["Kubernetes", "Go", "Terraform"]);

        let r = summary(&db, false).unwrap();
        assert_eq!(r.positions_analysed, 2);
        assert_eq!(r.good_fit_positions, 1);
        let by: HashMap<String, SkillCount> = r.skills.into_iter().map(|s| (s.skill.name.clone(), s)).collect();
        let k = &by["Kubernetes"];
        assert_eq!((k.positions, k.required, k.good_fit), (2, 1, 1));
        assert_eq!(by["Go"].positions, 1);
        assert_eq!(by["Go"].skill.level, SkillLevel::Known);
        assert_eq!(by["Terraform"].skill.level, SkillLevel::Unknown);
        let all = summary(&db, true).unwrap();
        assert_eq!(
            all.skills.iter().find(|s| s.skill.name == "Go").map(|s| s.positions),
            Some(2)
        );

        let go_id = by["Go"].skill.id;
        let with_go = positions::list(
            &db,
            &PositionFilter {
                open_only: true,
                skill_id: Some(go_id),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            with_go.iter().map(|p| p.position.title.as_str()).collect::<Vec<_>>(),
            ["Backend"]
        );
        assert_eq!(crate::services::stats(&db).unwrap().positions_skills_pending, 0);
        let p1_skills = position_skills(&db, p1.id).unwrap();
        assert_eq!(
            p1_skills
                .iter()
                .map(|s| (s.name.as_str(), s.required))
                .collect::<Vec<_>>(),
            [("Go", true), ("Kubernetes", false)]
        );
    }

    // SkillsTests.test_user_level_survives_reextraction
    #[test]
    fn user_level_survives_reextraction() {
        let db = Db::open_in_memory().unwrap();
        let s = create(&db, "Rust", "", &[], SkillLevel::Unknown).unwrap();
        set_level(&db, s.id, SkillLevel::Learning).unwrap();
        let out = apply_skills(
            &db,
            &ApplySkillsInput {
                skills: vec![decl("Rust", "language", &["rust-lang", "Rust"], Some("unknown"))],
                positions: vec![],
            },
        )
        .unwrap();
        assert_eq!(out.skills_updated, 1);
        let s = get(&db, s.id).unwrap();
        assert_eq!((s.level, s.level_set_by_user), (SkillLevel::Learning, true));
        assert_eq!(s.aliases, ["rust-lang"]);
        assert_eq!(s.category, "language");
        assert!(index(&db).unwrap().contains_key("rust-lang"));
    }

    #[test]
    fn duplicate_listing_keeps_required_and_bad_level_is_invalid() {
        let db = Db::open_in_memory().unwrap();
        let co = companies::create(
            &db,
            &NewCompany {
                name: "Acme".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let p = positions::create(
            &db,
            &NewPosition {
                company_id: co.id,
                title: "Role".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let input = ApplySkillsInput {
            skills: vec![],
            positions: vec![PositionSkills {
                id: p.id,
                skills: vec![full("Go", false), full("go", true)],
            }],
        };
        assert_eq!(apply_skills(&db, &input).unwrap().links, 1);
        assert!(position_skills(&db, p.id).unwrap()[0].required);
        // Re-applying replaces links rather than duplicating them.
        assert_eq!(apply_skills(&db, &input).unwrap().skills_created.len(), 0);
        assert_eq!(position_skills(&db, p.id).unwrap().len(), 1);
        let bad = ApplySkillsInput {
            skills: vec![decl("Zig", "", &[], Some("expert"))],
            positions: vec![],
        };
        assert!(matches!(apply_skills(&db, &bad), Err(Error::Invalid(_))));
        assert!(!index(&db).unwrap().contains_key("zig"), "rolled back");
    }
}
