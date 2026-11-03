//! One module per ATS or site adapter, plus the registry that maps a careers URL to an adapter and its
//! config. Ported from `backend/tracker/scrapers/adapters.py`.
//!
//! Wave 1 packages own the modules (3: JSON-API, 4: enterprise, 5: site adapters). `registry.rs` is contract.
//! Each module exposes `pub struct <Name>;` implementing `types::scrape::Adapter`, and is tested against
//! `core/fixtures/<adapter>/*` through `types::fixtures::FixtureClient`.

pub mod registry;

// Package 3: JSON-API boards.
pub mod ashby;
pub mod deel;
pub mod gem;
pub mod greenhouse;
pub mod lever;
pub mod smartrecruiters;
pub mod workable;

// Package 4: enterprise ATSs with search APIs.
pub mod amazon;
pub mod eightfold;
pub mod eightfold_pcsx;
pub mod oracle_hcm;
pub mod workday;

// Package 5: company-specific sites.
pub mod allibo;
pub mod bendingspoons;
pub mod generali;
pub mod intervieweb;
pub mod reply;
pub mod sf_unify;

pub use registry::{adapter_for, detect_adapter, resolve, Detected};
