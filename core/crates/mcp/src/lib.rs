//! MCP surface. Wave 2 packages 10 to 12 fill `scan.rs`, `match_tools.rs`, `docs_tools.rs` and `prompts.rs`.
//! Every tool is a plain function `fn(&Core, Input) -> Result<Output>` over the structs in `types::mcp`,
//! registered with rmcp in `router.rs` (orchestrator). Keeping tools as plain functions means the CLI and
//! the FFI call the same code without going through the protocol.

use std::path::PathBuf;

/// Shared handle every tool receives.
#[derive(Clone)]
pub struct Core {
    pub db: model::Db,
    pub data_dir: PathBuf,
}

impl Core {
    pub fn new(db: model::Db, data_dir: PathBuf) -> Self {
        Self { db, data_dir }
    }
    pub fn documents(&self) -> docs::Documents {
        docs::Documents::new(self.db.clone(), self.data_dir.clone())
    }
}

/// Names of every tool, in the order prompts use them. Stable: the plugin's skills refer to these.
pub const TOOL_NAMES: &[&str] = &[
    "scan_companies",
    "get_snapshot_text",
    "apply_scan",
    "update_company",
    "list_captures",
    "get_capture_text",
    "apply_capture",
    "skip_capture",
    "fetch_details",
    "status",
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
];

pub const PROMPT_NAMES: &[&str] = &["scan", "match", "skills", "profile", "tailor", "prep"];
