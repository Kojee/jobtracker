//! Documents. Package 6 (wave 1) fills this crate, porting `backend/tracker/latex.py` and the document
//! parts of `services.py`. Signatures are contract.
//!
//! Files live under `<data_dir>/documents/<document id>/`: `build/` (Tectonic work dir), `current.pdf`,
//! and `rev_<revision id>.pdf` for sent snapshots. Same layout as the Django app so the importer can copy.

use std::path::{Path, PathBuf};

use types::domain::{Document, DocumentKind, DocumentRevision, Id, LatexError};
use types::Result;

pub const COMPAT_MARKER: &str = "% pdfLaTeX (Overleaf) and XeTeX (Tectonic) compatibility";

/// The block inserted after `\documentclass` so the same source compiles on Overleaf (pdfLaTeX) and here
/// (XeTeX via Tectonic): a glyphtounicode guard and Lato through fontspec.
pub const COMPAT_BLOCK: &str = r"% pdfLaTeX (Overleaf) and XeTeX (Tectonic) compatibility
\ifdefined\pdfgentounicode
  \input{glyphtounicode}
  \pdfgentounicode=1
\fi
\ifdefined\XeTeXrevision
  \usepackage{fontspec}
  \setmainfont{Lato}[Extension=.ttf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]
  \setsansfont{Lato}[Extension=.ttf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]
\fi";

/// Insert `COMPAT_BLOCK` after `\documentclass{...}` when the marker is absent. Returns (source, changed).
pub fn make_tectonic_compatible(_source: &str) -> (String, bool) {
    unimplemented!("package 6")
}

pub fn latex_escape(_text: &str) -> String {
    unimplemented!("package 6")
}

/// Plain-text cover letter wrapped in the LaTeX letter template (name, contact line, company, role, date).
pub fn cover_letter_tex(_body: &str, _name: &str, _contact: &str, _company: &str, _role: &str) -> String {
    unimplemented!("package 6")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileOutcome {
    pub ok: bool,
    pub errors: Vec<LatexError>,
    pub page_count: Option<i32>,
    pub log: String,
    pub pdf: Option<PathBuf>,
}

/// Compile LaTeX source in `work_dir` with Tectonic (in-process). Never panics on TeX errors: they come back
/// parsed in `errors` (at most 20, `halted on potentially-recoverable error` lines dropped).
pub fn compile_tex(_source: &str, _work_dir: &Path) -> Result<CompileOutcome> {
    unimplemented!("package 6")
}

/// Where a document's files live.
pub fn document_dir(data_dir: &Path, document_id: Id) -> PathBuf {
    data_dir.join("documents").join(document_id.to_string())
}

pub fn pdf_path(data_dir: &Path, document_id: Id) -> PathBuf {
    document_dir(data_dir, document_id).join("current.pdf")
}

/// The service the MCP tools, server and FFI use. Holds the db and data dir.
pub struct Documents {
    pub db: model::Db,
    pub data_dir: PathBuf,
}

impl Documents {
    pub fn new(db: model::Db, data_dir: PathBuf) -> Self {
        Self { db, data_dir }
    }

    /// Save `source` as a new revision (no-op when unchanged, returns false) and compile. For cover letters
    /// the source is wrapped with `cover_letter_tex` using the profile's name and contact.
    pub fn save_source(&self, _document_id: Id, _source: &str, _note: &str, _compile: bool) -> Result<bool> {
        unimplemented!("package 6")
    }

    pub fn compile_document(&self, _document_id: Id) -> Result<Document> {
        unimplemented!("package 6")
    }

    /// Snapshot the current source as a `sent` revision with its own PDF copy (position set to applied).
    pub fn snapshot_sent(&self, _document_id: Id, _note: &str) -> Result<DocumentRevision> {
        unimplemented!("package 6")
    }

    /// The profile's base CV, created from the uploaded .tex on first use (compat block added, compiled).
    pub fn get_base_cv(&self, _create: bool) -> Result<Option<Document>> {
        unimplemented!("package 6")
    }

    /// Tailored CV (forked from the base) or blank cover letter for a position. Returns (doc, created).
    pub fn get_or_create_position_document(&self, _position_id: Id, _kind: DocumentKind) -> Result<(Document, bool)> {
        unimplemented!("package 6")
    }

    pub fn delete_files(&self, _document_id: Id) -> Result<()> {
        unimplemented!("package 6")
    }
}
