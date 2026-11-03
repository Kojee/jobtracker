//! MCP prompts (package 12): the six skills from `plugin/prompts/*.md` (frontmatter `name`, `description`,
//! optional `arguments`; `{{arg}}` placeholders in the body), embedded at compile time with `include_str!`.

use crate::Prompt;

pub fn prompts() -> Vec<Prompt> {
    vec![]
}

/// Substitute `{{name}}` placeholders; missing arguments become empty strings.
pub fn render(_prompt: &Prompt, _args: &serde_json::Map<String, serde_json::Value>) -> String {
    unimplemented!("package 12")
}
