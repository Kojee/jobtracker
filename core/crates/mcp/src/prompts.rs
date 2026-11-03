//! MCP prompts (package 12): the six skills from `plugin/prompts/*.md` (frontmatter `name`, `description`,
//! optional `arguments`; `{{arg}}` placeholders in the body), embedded at compile time with `include_str!`.

use crate::Prompt;

/// (name, file contents), in `PROMPT_NAMES` order.
const SOURCES: &[(&str, &str)] = &[
    ("scan", include_str!("../../../../plugin/prompts/scan.md")),
    ("match", include_str!("../../../../plugin/prompts/match.md")),
    ("skills", include_str!("../../../../plugin/prompts/skills.md")),
    ("profile", include_str!("../../../../plugin/prompts/profile.md")),
    ("tailor", include_str!("../../../../plugin/prompts/tailor.md")),
    ("prep", include_str!("../../../../plugin/prompts/prep.md")),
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

#[cfg(test)]
mod tests {
    use super::*;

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
