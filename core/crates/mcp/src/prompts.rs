//! MCP prompts (package 12): the six workflows from `core/crates/mcp/prompts/*.md` (frontmatter `name`,
//! `description`, optional `arguments`; `{{arg}}` placeholders in the body), embedded at compile time with
//! `include_str!`. They mirror the Claude Code skills in `plugin/skills/`; the tests below fail when a prompt
//! that should match its skill drifts from it.

use crate::Prompt;

/// (name, file contents), in `PROMPT_NAMES` order.
const SOURCES: &[(&str, &str)] = &[
    ("scan", include_str!("../prompts/scan.md")),
    ("match", include_str!("../prompts/match.md")),
    ("skills", include_str!("../prompts/skills.md")),
    ("profile", include_str!("../prompts/profile.md")),
    ("tailor", include_str!("../prompts/tailor.md")),
    ("prep", include_str!("../prompts/prep.md")),
];

pub fn prompts() -> Vec<Prompt> {
    SOURCES.iter().map(|(name, src)| parse(name, src).0).collect()
}

/// The prompt plus the `name` its frontmatter declares (the file's static name is the one kept; tests check
/// they agree).
fn parse(name: &'static str, src: &str) -> (Prompt, String) {
    let (front, body) = split_frontmatter(src);
    let mut declared = String::new();
    let mut description = String::new();
    let mut arguments: Vec<(String, String, bool)> = Vec::new();
    let mut in_arguments = false;
    for line in front.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if !indented {
            in_arguments = false;
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            match key.trim() {
                "name" => declared = unquote(value),
                "description" => description = unquote(value),
                "arguments" => in_arguments = true,
                _ => {}
            }
            continue;
        }
        if !in_arguments {
            continue;
        }
        let mut item = line.trim_start();
        if let Some(rest) = item.strip_prefix('-') {
            arguments.push((String::new(), String::new(), false));
            item = rest.trim_start();
            if item.is_empty() {
                continue;
            }
        }
        let (Some(arg), Some((key, value))) = (arguments.last_mut(), item.split_once(':')) else {
            continue;
        };
        match key.trim() {
            "name" => arg.0 = unquote(value),
            "description" => arg.1 = unquote(value),
            "required" => arg.2 = unquote(value).eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    arguments.retain(|a| !a.0.is_empty());
    let prompt = Prompt {
        name,
        description,
        arguments,
        text: body.to_string(),
    };
    (prompt, declared)
}

/// Frontmatter text between the leading `---` lines, and the body after the closing one. No frontmatter:
/// everything is body.
fn split_frontmatter(src: &str) -> (&str, &str) {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let Some(rest) = src
        .strip_prefix("---")
        .filter(|r| r.starts_with('\n') || r.starts_with("\r\n"))
    else {
        return ("", src);
    };
    let rest = rest.trim_start_matches('\r').trim_start_matches('\n');
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return (&rest[..offset], &rest[offset + line.len()..]);
        }
        offset += line.len();
    }
    ("", src)
}

/// Trim a scalar and drop matching single or double quotes (`\"` and `''` unescaped).
fn unquote(value: &str) -> String {
    let v = value.trim();
    let quoted = |q: char| v.len() >= 2 && v.starts_with(q) && v.ends_with(q);
    if quoted('"') {
        v[1..v.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else if quoted('\'') {
        v[1..v.len() - 1].replace("''", "'")
    } else {
        v.to_string()
    }
}

/// Substitute `{{name}}` placeholders; missing arguments become empty strings.
pub fn render(prompt: &Prompt, args: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut out = String::with_capacity(prompt.text.len());
    let mut rest = prompt.text.as_str();
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else {
            break;
        };
        let end = start + 4 + len;
        let key = rest[start + 2..start + 2 + len].trim();
        let valid = !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        out.push_str(&rest[..start]);
        if valid {
            match args.get(key) {
                Some(serde_json::Value::String(s)) => out.push_str(s),
                Some(serde_json::Value::Null) | None => {}
                Some(other) => out.push_str(&other.to_string()),
            }
        } else {
            out.push_str(&rest[start..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The prompt as an Antigravity skill, the file under `plugin/antigravity/jobtracker/skills/<name>/SKILL.md`.
/// Skills take no arguments, so each `{{arg}}` becomes a pointer to what the user typed with the command.
pub fn antigravity_skill(prompt: &Prompt) -> String {
    let args: serde_json::Map<String, serde_json::Value> = prompt
        .arguments
        .iter()
        .map(|(name, description, _)| {
            let hint = description.trim_end_matches('.');
            let text = format!("whatever the user gave with the request, if anything ({hint})");
            (name.clone(), serde_json::Value::String(text))
        })
        .collect();
    let quoted = prompt.description.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "---\nname: {}\ndescription: \"{quoted}\"\n---\n\n<!-- Generated from core/crates/mcp/prompts/{}.md by \
         `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->\n{}",
        prompt.name,
        prompt.name,
        render(prompt, &args)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Antigravity plugin's skills are generated from the prompts. `JOBTRACKER_BLESS=1` rewrites them.
    #[test]
    fn antigravity_skills_are_generated_from_the_prompts() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugin/antigravity/jobtracker/skills");
        let bless = std::env::var_os("JOBTRACKER_BLESS").is_some();
        for prompt in prompts() {
            let path = dir.join(prompt.name).join("SKILL.md");
            let want = antigravity_skill(&prompt);
            assert!(!want.contains("{{"), "{}: placeholder left", prompt.name);
            if bless {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &want).unwrap();
            }
            let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
            assert!(
                have == want,
                "{} is stale: run JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity",
                path.display()
            );
        }
    }

    #[test]
    fn embedded_prompts_declare_their_file_names() {
        for (name, src) in SOURCES {
            let (p, declared) = parse(name, src);
            assert_eq!(&declared, name);
            assert!(!p.description.is_empty(), "{name}: no description");
            assert!(!p.text.trim().is_empty(), "{name}: empty body");
            assert!(!p.text.starts_with("---"), "{name}: frontmatter left in body");
        }
    }

    fn source(name: &str) -> &'static str {
        SOURCES.iter().find(|(n, _)| *n == name).expect("known prompt").1
    }

    /// scan, skills and profile use no Claude Code feature and take no arguments, so the prompt file is the
    /// skill file. Edit both, or the copy served to other MCP clients goes stale.
    #[test]
    fn prompts_without_client_specifics_equal_their_skills() {
        let skills = [
            ("scan", include_str!("../../../../plugin/skills/scan/SKILL.md")),
            ("skills", include_str!("../../../../plugin/skills/skills/SKILL.md")),
            ("profile", include_str!("../../../../plugin/skills/profile/SKILL.md")),
        ];
        for (name, skill) in skills {
            assert!(
                source(name) == skill,
                "prompts/{name}.md differs from plugin/skills/{name}/SKILL.md: copy the change to the other file"
            );
        }
    }

    /// The match skill reads `calibration.md` from the plugin folder; the prompt inlines it one heading level
    /// down, under `## Calibration`. Compared from the first section heading on (the intro sentence differs).
    #[test]
    fn match_prompt_inlines_the_skill_calibration() {
        let calibration = include_str!("../../../../plugin/skills/match/calibration.md");
        let sections = &calibration[calibration.find("\n## ").expect("calibration.md has sections") + 1..];
        let demoted: String = sections
            .lines()
            .map(|l| {
                if l.starts_with("## ") {
                    format!("#{l}\n")
                } else {
                    format!("{l}\n")
                }
            })
            .collect();

        let prompt = source("match");
        let inlined = &prompt[prompt
            .find("\n## Calibration\n")
            .expect("match.md has a Calibration section")
            + 1..];
        let inlined = &inlined[inlined.find("\n### ").expect("the Calibration section has subsections") + 1..];
        let inlined = &inlined[..inlined.find("\n## ").expect("a section follows Calibration") + 1];
        assert!(
            inlined.trim_end() == demoted.trim_end(),
            "the Calibration section of prompts/match.md differs from plugin/skills/match/calibration.md"
        );
    }

    #[test]
    fn frontmatter_parses_quotes_and_arguments() {
        let (p, declared) = parse(
            "x",
            "---\nname: x\ndescription: 'It''s a test'\narguments:\n  - name: \"a\"\n    description: \"Say \\\"hi\\\"\"\n    required: true\n  -\n    name: b\n---\nBody {{a}} {{b}} {{ c }} {{not a key}}\n",
        );
        assert_eq!(declared, "x");
        assert_eq!(p.description, "It's a test");
        assert_eq!(
            p.arguments,
            vec![
                ("a".to_string(), "Say \"hi\"".to_string(), true),
                ("b".to_string(), String::new(), false),
            ]
        );
        assert_eq!(p.text, "Body {{a}} {{b}} {{ c }} {{not a key}}\n");
        let mut args = serde_json::Map::new();
        args.insert("a".into(), "1".into());
        args.insert("c".into(), serde_json::json!(3));
        assert_eq!(render(&p, &args), "Body 1  3 {{not a key}}\n");
    }

    #[test]
    fn no_frontmatter_is_all_body() {
        let (p, _) = parse("y", "just text {{");
        assert_eq!(p.text, "just text {{");
        assert!(p.description.is_empty());
        assert_eq!(render(&p, &serde_json::Map::new()), "just text {{");
    }
}
