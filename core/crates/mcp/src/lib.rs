//! MCP surface: every tool is a plain function over the structs in `types::mcp`, wrapped in a `Tool` record
//! (name, description, JSON schema, handler) so the server mounts them generically and the CLI and FFI call
//! the same code without the protocol.
//!
//! Wave 2 ownership: `scan.rs` (package 10), `match_tools.rs` (package 11), `docs_tools.rs` + `prompts.rs`
//! (package 12). This file, `Tool`, `Core` and `tool()` are contract.

use std::path::PathBuf;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use types::Result;

pub mod docs_tools;
pub mod match_tools;
pub mod ops;
pub mod prompts;
pub mod records;
pub mod runs;
pub mod scan;

/// Shared handle every tool receives.
#[derive(Clone)]
pub struct Core {
    pub db: model::Db,
    pub data_dir: PathBuf,
    /// HTTP client used by scan tools. Shared so cookies and connection pools persist across calls.
    pub http: Arc<dyn types::http::HttpClient>,
}

impl Core {
    pub fn new(db: model::Db, data_dir: PathBuf) -> Self {
        let http: Arc<dyn types::http::HttpClient> = match scrape::ReqwestClient::new() {
            Ok(c) => Arc::new(c),
            Err(_) => Arc::new(NoHttp),
        };
        Self { db, data_dir, http }
    }

    pub fn with_http(db: model::Db, data_dir: PathBuf, http: Arc<dyn types::http::HttpClient>) -> Self {
        Self { db, data_dir, http }
    }

    pub fn documents(&self) -> docs::Documents {
        docs::Documents::new(self.db.clone(), self.data_dir.clone())
    }
}

/// Fallback when no HTTP client could be built (tests without network).
pub struct NoHttp;
impl types::http::HttpClient for NoHttp {
    fn get(&self, url: &str) -> Result<types::http::HttpResponse> {
        Err(types::Error::Http {
            url: url.into(),
            status: None,
            message: "no http client".into(),
        })
    }
    fn get_with_headers(&self, url: &str, _: &[(&str, &str)]) -> Result<types::http::HttpResponse> {
        self.get(url)
    }
    fn post_json(&self, url: &str, _: &Value) -> Result<types::http::HttpResponse> {
        self.get(url)
    }
    fn post_json_with_headers(&self, url: &str, _: &Value, _: &[(&str, &str)]) -> Result<types::http::HttpResponse> {
        self.get(url)
    }
    fn post_form(&self, url: &str, _: &[(&str, &str)], _: &[(&str, &str)]) -> Result<types::http::HttpResponse> {
        self.get(url)
    }
}

pub type Handler = Arc<dyn Fn(&Core, Value) -> Result<Value> + Send + Sync>;

/// One MCP tool. `input_schema` is a JSON Schema object (draft 7, from `schemars`) for the input struct.
#[derive(Clone)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    pub handler: Handler,
    pub hints: Hints,
}

/// MCP tool annotations: hints a client may use to decide whether to ask the user first. They enforce nothing;
/// the change log (`undo_change`) is what protects the data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hints {
    /// Changes nothing.
    pub read_only: bool,
    /// May delete or overwrite. `None`: unspecified (MCP clients then assume it may).
    pub destructive: Option<bool>,
}

impl Tool {
    pub fn read_only(mut self) -> Self {
        self.hints.read_only = true;
        self
    }

    pub fn destructive(mut self, destructive: bool) -> Self {
        self.hints.destructive = Some(destructive);
        self
    }
}

/// Build a `Tool` from a typed function. Input JSON is deserialised into `I` (missing object → `{}`), the
/// output serialised back. Errors propagate as `types::Error` for the transport to render.
pub fn tool<I, O>(name: &'static str, description: &'static str, f: fn(&Core, I) -> Result<O>) -> Tool
where
    I: DeserializeOwned + schemars::JsonSchema + 'static,
    O: Serialize + 'static,
{
    let input_schema = serde_json::to_value(schemars::schema_for!(I)).unwrap_or(Value::Null);
    let handler: Handler = Arc::new(move |core, input| {
        let input = if input.is_null() {
            Value::Object(Default::default())
        } else {
            input
        };
        let parsed: I = serde_json::from_value(input).map_err(|e| types::Error::Invalid(format!("{name}: {e}")))?;
        let out = f(core, parsed)?;
        serde_json::to_value(out).map_err(|e| types::Error::Other(e.to_string()))
    });
    Tool {
        name,
        description,
        input_schema,
        handler,
        hints: Hints::default(),
    }
}

/// Every tool, in the order prompts use them. Names must match `TOOL_NAMES`.
pub fn tools() -> Vec<Tool> {
    let mut all = scan::tools();
    all.extend(runs::tools());
    all.extend(match_tools::tools());
    all.extend(docs_tools::tools());
    all.extend(records::tools());
    all
}

pub fn call_tool(core: &Core, name: &str, input: Value) -> Result<Value> {
    let t = tools()
        .into_iter()
        .find(|t| t.name == name)
        .ok_or_else(|| types::Error::NotFound(format!("tool {name}")))?;
    (t.handler)(core, input)
}

/// An MCP prompt: the skill text with `{{arg}}` placeholders substituted.
#[derive(Debug, Clone)]
pub struct Prompt {
    pub name: &'static str,
    pub description: String,
    /// (name, description, required)
    pub arguments: Vec<(String, String, bool)>,
    pub text: String,
}

/// Names of every tool, in the order prompts use them. Stable: the plugin's skills refer to these.
pub const TOOL_NAMES: &[&str] = &[
    "scan_companies",
    "get_snapshot_text",
    "apply_scan",
    "create_company",
    "update_company",
    "list_captures",
    "get_capture_text",
    "apply_capture",
    "skip_capture",
    "fetch_details",
    "status",
    "start_scan",
    "start_fetch_details",
    "get_run",
    "list_runs",
    "cancel_run",
    "export_matches",
    "apply_matches",
    "export_skills",
    "apply_skills",
    "list_skills",
    "export_profile",
    "apply_profile",
    "find_positions",
    "export_tailor",
    "apply_tailor",
    "compile_latex",
    "export_prep",
    "apply_prep",
    "list_companies",
    "list_positions",
    "get_position",
    "create_position",
    "update_positions",
    "add_comment",
    "update_comment",
    "list_answers",
    "save_answer",
    "update_profile",
    "delete_item",
    "list_changes",
    "undo_change",
];

pub const PROMPT_NAMES: &[&str] = &["scan", "match", "skills", "profile", "tailor", "prep"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_wrapper_parses_input_and_builds_schema() {
        fn echo(_: &Core, i: types::mcp::FindPositionsInput) -> Result<String> {
            Ok(i.query)
        }
        let t = tool("find_positions", "x", echo);
        assert_eq!(t.input_schema["properties"]["query"]["type"], "string");
        let core = Core::with_http(
            model::Db::open_in_memory().unwrap(),
            PathBuf::from("/tmp"),
            Arc::new(NoHttp),
        );
        let out = (t.handler)(&core, serde_json::json!({"query": "rust"})).unwrap();
        assert_eq!(out, "rust");
    }

    #[test]
    fn registered_tool_names_match_the_constant() {
        for t in tools() {
            assert!(TOOL_NAMES.contains(&t.name), "{} not in TOOL_NAMES", t.name);
        }
    }
}
