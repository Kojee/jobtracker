//! Contract crate for the jobtracker core.
//!
//! Everything other crates and the UIs agree on lives here: the domain model (`domain`), the scrape
//! pipeline types (`scrape`), the HTTP abstraction every adapter is written against (`http`), the scan
//! filters and URL canonicalisation shared by scrapers and the database layer (`filters`, `urls`), the
//! error type (`error`) and one serde struct per MCP tool input and output (`mcp`).
//!
//! Changing this crate changes a contract between work packages. Do it in the orchestrator, never in a
//! package worktree. See `CONTRACTS.md` at the repo root.

pub mod domain;
pub mod error;
pub mod filters;
pub mod http;
pub mod mcp;
pub mod scrape;
pub mod urls;

#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;

pub use error::{Error, Result};
