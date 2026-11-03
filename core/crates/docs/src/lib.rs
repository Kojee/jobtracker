//! Documents. Package 6 (wave 1) fills this crate, porting `backend/tracker/latex.py` and the document
//! parts of `services.py`. Signatures are contract.
//!
//! Files live under `<data_dir>/documents/<document id>/`: `build/` (Tectonic work dir), `current.pdf`,
//! and `rev_<revision id>.pdf` for sent snapshots. Same layout as the Django app so the importer can copy.

mod db;
pub mod engine;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{Local, NaiveDate};
use regex::{NoExpand, Regex};
use types::domain::{Document, DocumentKind, DocumentRevision, DocumentStatus, Id, LatexError};
use types::{Error, Result};

pub use engine::{Engine, EngineOutput, TectonicCli, COMPILE_TIMEOUT, TECTONIC_ENV};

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

/// Compile log kept on the document (chars, from the end).
const LOG_KEEP: usize = 20_000;
const MAX_ERRORS: usize = 20;
const REVISION_NOTE_MAX: usize = 300;

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

/// Insert `COMPAT_BLOCK` after `\documentclass{...}` when the marker is absent. Returns (source, changed).
///
/// As in latex.py: the pdfTeX-only `\input{glyphtounicode}` + `\pdfgentounicode=1` lines (which sit in the
/// preamble, after `\documentclass`) are replaced by the block; without them, the block goes right before
/// `\begin{document}` when the source uses the `lato` package. Idempotent.
pub fn make_tectonic_compatible(source: &str) -> (String, bool) {
    static GLYPH: OnceLock<Regex> = OnceLock::new();
    if source.contains(COMPAT_MARKER) {
        return (source.to_string(), false);
    }
    let re = regex(&GLYPH, r"\\input\{glyphtounicode\}\s*\n\s*\\pdfgentounicode\s*=\s*1");
    if re.is_match(source) {
        return (re.replace_all(source, NoExpand(COMPAT_BLOCK)).into_owned(), true);
    }
    const BEGIN: &str = r"\begin{document}";
    if source.contains("{lato}") && source.contains(BEGIN) {
        return (source.replacen(BEGIN, &format!("{COMPAT_BLOCK}\n\n{BEGIN}"), 1), true);
    }
    (source.to_string(), false)
}

pub fn latex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str(r"\textbackslash{}"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '$' => out.push_str(r"\$"),
            '&' => out.push_str(r"\&"),
            '#' => out.push_str(r"\#"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '_' => out.push_str(r"\_"),
            '%' => out.push_str(r"\%"),
            '~' => out.push_str(r"\textasciitilde{}"),
            c => out.push(c),
        }
    }
    out
}

/// Plain-text cover letter wrapped in the LaTeX letter template (name, contact line, company, role, date).
pub fn cover_letter_tex(body: &str, name: &str, contact: &str, company: &str, role: &str) -> String {
    cover_letter_tex_dated(body, name, contact, company, role, Local::now().date_naive())
}

/// `cover_letter_tex` with an explicit date (the letter is dated the day it is compiled).
pub fn cover_letter_tex_dated(
    body: &str,
    name: &str,
    contact: &str,
    company: &str,
    role: &str,
    date: NaiveDate,
) -> String {
    static PARA: OnceLock<Regex> = OnceLock::new();
    let paras: Vec<String> = regex(&PARA, r"\n\s*\n")
        .split(body)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| latex_escape(p).replace('\n', "\\\\\n"))
        .collect();
    let paras_tex = if paras.is_empty() {
        r"\mbox{}".to_string()
    } else {
        paras.join("\n\n")
    };
    let mut s = String::from(
        r"\documentclass[11pt,a4paper]{article}
\usepackage[top=0.9in,bottom=0.9in,left=1in,right=1in]{geometry}
\usepackage[svgnames]{xcolor}
\usepackage{fontspec}
\setmainfont{Lato}[Extension=.ttf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]
\setlength{\parindent}{0pt}
\setlength{\parskip}{0.8em}
\pagestyle{empty}
\begin{document}
{\color{SeaGreen}\LARGE ",
    );
    // An empty name would leave `\\[2pt]` on an empty line ("There's no line here to end").
    s.push_str(
        if name.trim().is_empty() {
            "\\mbox{}".to_string()
        } else {
            latex_escape(name)
        }
        .as_str(),
    );
    s.push_str("}\\\\[2pt]\n{\\small ");
    s.push_str(&latex_escape(contact));
    s.push_str("}\n\n\\vspace{1.2em}\n");
    s.push_str(&latex_escape(&date.format("%d %B %Y").to_string()));
    s.push_str("\\\\\n");
    s.push_str(&latex_escape(company));
    s.push_str("\\\\\n\\textbf{");
    s.push_str(&latex_escape(role));
    s.push_str("}\n\n\\vspace{0.6em}\n");
    s.push_str(&paras_tex);
    s.push_str("\n\n\\end{document}\n");
    s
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
///
/// Currently runs the `tectonic` binary (`TectonicCli::from_env()`); see `compile_tex_with`.
pub fn compile_tex(source: &str, work_dir: &Path) -> Result<CompileOutcome> {
    compile_tex_with(&TectonicCli::from_env(), source, work_dir)
}

/// Write `main.tex` into `work_dir` (created if needed), compile it with `engine` and collect the outcome.
/// `log` drops the `note: downloading` lines; when the compile fails without a parseable error, `errors`
/// carries the tail of the output (as latex.py did).
pub fn compile_tex_with(engine: &dyn Engine, source: &str, work_dir: &Path) -> Result<CompileOutcome> {
    std::fs::create_dir_all(work_dir).map_err(|e| io_err("creating", work_dir, e))?;
    let main_tex = work_dir.join("main.tex");
    let main_pdf = work_dir.join("main.pdf");
    match std::fs::remove_file(&main_pdf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_err("removing", &main_pdf, e)),
    }
    std::fs::write(&main_tex, source).map_err(|e| io_err("writing", &main_tex, e))?;
    let out = engine.compile(&main_tex, work_dir)?;
    let ok = out.success && main_pdf.is_file();
    let log = out
        .output
        .lines()
        .filter(|l| !l.starts_with("note: downloading"))
        .collect::<Vec<_>>()
        .join("\n");
    let errors = if ok {
        Vec::new()
    } else {
        let parsed = parse_errors(&out.output);
        if parsed.is_empty() {
            let tail = tail_chars(out.output.trim(), 500);
            vec![LatexError {
                line: None,
                message: if tail.is_empty() {
                    "compile failed".into()
                } else {
                    tail.to_string()
                },
            }]
        } else {
            parsed
        }
    };
    Ok(CompileOutcome {
        ok,
        errors,
        page_count: if ok { pdf_page_count(&main_pdf) } else { None },
        log,
        pdf: ok.then_some(main_pdf),
    })
}

/// `ERROR_RE` / `_parse_errors` from latex.py: `error: [file.tex:line: ]message` lines, at most 20, without
/// Tectonic's summary lines.
pub fn parse_errors(output: &str) -> Vec<LatexError> {
    static ERROR_RE: OnceLock<Regex> = OnceLock::new();
    let re = regex(
        &ERROR_RE,
        r"(?m)^error: (?:(?P<file>[^:\n]+\.tex):(?P<line>\d+): )?(?P<msg>.+)$",
    );
    re.captures_iter(output)
        .filter_map(|c| {
            let msg = c.name("msg")?.as_str().trim();
            if msg.starts_with("halted on potentially-recoverable error")
                || msg.starts_with("the TeX engine had an error")
            {
                return None;
            }
            Some(LatexError {
                line: c.name("line").and_then(|l| l.as_str().parse().ok()),
                message: msg.to_string(),
            })
        })
        .take(MAX_ERRORS)
        .collect()
}

/// Number of pages, or None when the PDF cannot be read (latex.py used pypdf the same way).
pub fn pdf_page_count(pdf: &Path) -> Option<i32> {
    let doc = lopdf::Document::load(pdf).ok()?;
    i32::try_from(doc.get_pages().len()).ok()
}

fn tail_chars(s: &str, n: usize) -> &str {
    let count = s.chars().count();
    if count <= n {
        return s;
    }
    let skip = count - n;
    let idx = s.char_indices().nth(skip).map_or(s.len(), |(i, _)| i);
    &s[idx..]
}

fn truncate_chars(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

fn io_err(what: &str, path: &Path, e: std::io::Error) -> Error {
    Error::Storage(format!("{what} {}: {e}", path.display()))
}

/// Where a document's files live.
pub fn document_dir(data_dir: &Path, document_id: Id) -> PathBuf {
    data_dir.join("documents").join(document_id.to_string())
}

pub fn pdf_path(data_dir: &Path, document_id: Id) -> PathBuf {
    document_dir(data_dir, document_id).join("current.pdf")
}

/// One lock per document directory (latex.py `_locks`), so two compiles of the same document never share
/// a build dir.
fn document_lock(dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut map = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.entry(dir.to_path_buf()).or_default().clone()
}

/// The service the MCP tools, server and FFI use. Holds the db and data dir.
pub struct Documents {
    pub db: model::Db,
    pub data_dir: PathBuf,
    engine: Arc<dyn Engine>,
}

impl Documents {
    pub fn new(db: model::Db, data_dir: PathBuf) -> Self {
        Self::with_engine(db, data_dir, Arc::new(TectonicCli::from_env()))
    }

    /// Same, compiling with another engine (tests, or a future in-process Tectonic).
    pub fn with_engine(db: model::Db, data_dir: PathBuf, engine: Arc<dyn Engine>) -> Self {
        Self { db, data_dir, engine }
    }

    pub fn engine(&self) -> &dyn Engine {
        self.engine.as_ref()
    }

    /// Compile a draft without storing anything (the `compile_latex` tool) with this service's engine.
    pub fn compile_draft(&self, source: &str, work_dir: &Path) -> Result<CompileOutcome> {
        compile_tex_with(self.engine.as_ref(), source, work_dir)
    }

    fn document(&self, id: Id) -> Result<Document> {
        self.db
            .with(|c| db::get_document(c, id))?
            .ok_or_else(|| Error::NotFound(format!("document {id}")))
    }

    /// Save `source` as a new revision (no-op when unchanged, returns false) and compile. For cover letters
    /// the source is wrapped with `cover_letter_tex` using the profile's name and contact.
    pub fn save_source(&self, document_id: Id, source: &str, note: &str, compile: bool) -> Result<bool> {
        let doc = self.document(document_id)?;
        let note = truncate_chars(note, REVISION_NOTE_MAX);
        let changed = self.db.with(|c| {
            let changed = source != doc.source || !db::has_revisions(c, document_id)?;
            if changed {
                let tx = c.unchecked_transaction()?;
                db::update_source(&tx, document_id, source)?;
                db::insert_revision(&tx, document_id, source, note, false)?;
                tx.commit()?;
            }
            Ok(changed)
        })?;
        if compile {
            self.compile_document(document_id)?;
        }
        Ok(changed)
    }

    /// An edit from the editor (Django `DocumentViewSet.partial_update`): save, compile, and keep the
    /// profile's `cv_text` in step when it is the base CV.
    pub fn edit_source(&self, document_id: Id, source: &str, note: &str) -> Result<Document> {
        let note = if note.is_empty() { "save" } else { note };
        self.save_source(document_id, source, note, true)?;
        let doc = self.document(document_id)?;
        if doc.is_base {
            self.sync_profile_from_base(&doc)?;
        }
        Ok(doc)
    }

    /// Restore an older revision as a new one (Django `DocumentViewSet.restore`).
    pub fn restore_revision(&self, document_id: Id, revision_id: Id) -> Result<Document> {
        let rev = self
            .db
            .with(|c| db::get_revision(c, revision_id))?
            .filter(|r| r.document_id == document_id)
            .ok_or_else(|| Error::NotFound(format!("revision {revision_id} of document {document_id}")))?;
        let when = rev.created_at.with_timezone(&Local).format("%d %b %H:%M");
        self.save_source(
            document_id,
            &rev.source,
            &format!("restored revision from {when}"),
            true,
        )?;
        let doc = self.document(document_id)?;
        if doc.is_base {
            self.sync_profile_from_base(&doc)?;
        }
        Ok(doc)
    }

    /// Revisions of a document, newest first.
    pub fn revisions(&self, document_id: Id) -> Result<Vec<DocumentRevision>> {
        self.db.with(|c| db::list_revisions(c, document_id))
    }

    /// Keep `Profile.cv_text` in step with the base CV so `/profile` notices edits (bumps `cv_uploaded_at`).
    pub fn sync_profile_from_base(&self, base: &Document) -> Result<()> {
        self.db.with(|c| {
            if db::profile_fields(c)?.cv_text != base.source {
                db::set_profile_cv_text(c, &base.source)?;
            }
            Ok(())
        })
    }

    /// After a CV upload (Django `upload_cv`, once `cv_file`/`cv_text` are stored): a `.tex` upload replaces
    /// the base CV's source (compat block added) or creates the base CV.
    pub fn apply_uploaded_cv(&self, file_name: &str) -> Result<Option<Document>> {
        if !file_name.to_lowercase().ends_with(".tex") {
            return Ok(None);
        }
        match self.get_base_cv(false)? {
            Some(base) => {
                let cv_text = self.db.with(db::profile_fields)?.cv_text;
                let (source, _) = make_tectonic_compatible(&cv_text);
                self.save_source(base.id, &source, &format!("uploaded {file_name}"), true)?;
                self.document(base.id).map(Some)
            }
            None => self.get_base_cv(true),
        }
    }

    /// The LaTeX actually compiled: the CV source, or the cover letter wrapped in the letter template.
    fn tex_for(&self, doc: &Document) -> Result<String> {
        if doc.kind == DocumentKind::Cv {
            return Ok(doc.source.clone());
        }
        let (name, contact) = self.candidate_contact()?;
        let (company, role) = match doc.position_id {
            Some(pid) => self.db.with(|c| db::position_header(c, pid))?.unwrap_or_default(),
            None => Default::default(),
        };
        Ok(cover_letter_tex(&doc.source, &name, &contact, &company, &role))
    }

    pub fn compile_document(&self, document_id: Id) -> Result<Document> {
        let dir = document_dir(&self.data_dir, document_id);
        let lock = document_lock(&dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let doc = self.document(document_id)?;
        let build = dir.join("build");
        match std::fs::remove_dir_all(&build) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err("removing", &build, e)),
        }
        let tex = self.tex_for(&doc)?;
        let outcome = compile_tex_with(self.engine.as_ref(), &tex, &build)?;
        let mut page_count = doc.page_count;
        if let (true, Some(pdf)) = (outcome.ok, &outcome.pdf) {
            let current = dir.join("current.pdf");
            std::fs::copy(pdf, &current).map_err(|e| io_err("copying to", &current, e))?;
            page_count = outcome.page_count;
        }
        let update = db::CompileUpdate {
            status: if outcome.ok {
                DocumentStatus::Ok
            } else {
                DocumentStatus::Error
            },
            compile_log: tail_chars(&outcome.log, LOG_KEEP),
            errors: &outcome.errors,
            page_count,
        };
        self.db.with(|c| db::update_compile(c, document_id, &update))?;
        self.document(document_id)
    }

    /// Snapshot the current source as a `sent` revision with its own PDF copy (position set to applied).
    pub fn snapshot_sent(&self, document_id: Id, note: &str) -> Result<DocumentRevision> {
        let dir = document_dir(&self.data_dir, document_id);
        let lock = document_lock(&dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let doc = self.document(document_id)?;
        let note = truncate_chars(note, REVISION_NOTE_MAX);
        let rev_id = self
            .db
            .with(|c| db::insert_revision(c, document_id, &doc.source, note, true))?;
        let current = dir.join("current.pdf");
        if doc.status == DocumentStatus::Ok && current.is_file() {
            let dst = dir.join(format!("rev_{rev_id}.pdf"));
            std::fs::copy(&current, &dst).map_err(|e| io_err("copying to", &dst, e))?;
            let dst = std::path::absolute(&dst).unwrap_or(dst);
            self.db
                .with(|c| db::set_revision_pdf(c, rev_id, &dst.to_string_lossy()))?;
        }
        self.db
            .with(|c| db::get_revision(c, rev_id))?
            .ok_or_else(|| Error::NotFound(format!("revision {rev_id}")))
    }

    /// The profile's base CV, created from the uploaded .tex on first use (compat block added, compiled).
    pub fn get_base_cv(&self, create: bool) -> Result<Option<Document>> {
        if let Some(doc) = self.db.with(db::find_base_cv)? {
            return Ok(Some(doc));
        }
        if !create {
            return Ok(None);
        }
        let profile = self.db.with(db::profile_fields)?;
        let source = if profile.cv_file.to_lowercase().ends_with(".tex") {
            profile.cv_text
        } else {
            String::new()
        };
        let id = self
            .db
            .with(|c| db::insert_document(c, DocumentKind::Cv, None, true, None))?;
        if !source.is_empty() {
            self.save_source(id, &source, "imported from uploaded CV", false)?;
            let (compat, changed) = make_tectonic_compatible(&source);
            if changed {
                self.save_source(id, &compat, "added pdfLaTeX/Tectonic compatibility block", false)?;
            }
            self.compile_document(id)?;
        }
        self.document(id).map(Some)
    }

    /// Tailored CV (forked from the base) or blank cover letter for a position. Returns (doc, created).
    pub fn get_or_create_position_document(&self, position_id: Id, kind: DocumentKind) -> Result<(Document, bool)> {
        if let Some(doc) = self.db.with(|c| db::find_position_document(c, position_id, kind))? {
            return Ok((doc, false));
        }
        if !self.db.with(|c| db::position_exists(c, position_id))? {
            return Err(Error::NotFound(format!("position {position_id}")));
        }
        let id = match kind {
            DocumentKind::Cv => {
                let base = self.get_base_cv(true)?;
                let id = self
                    .db
                    .with(|c| db::insert_document(c, kind, Some(position_id), false, base.as_ref().map(|b| b.id)))?;
                let source = base.map(|b| b.source).unwrap_or_default();
                self.save_source(id, &source, "created from base CV", true)?;
                id
            }
            DocumentKind::CoverLetter => {
                let id = self
                    .db
                    .with(|c| db::insert_document(c, kind, Some(position_id), false, None))?;
                self.save_source(id, "", "created (blank)", true)?;
                id
            }
        };
        Ok((self.document(id)?, true))
    }

    /// Django `services.save_cover_letter`: create the position's cover letter if needed, save the text
    /// (trimmed, one trailing newline) and compile.
    pub fn save_cover_letter(&self, position_id: Id, text: &str, note: &str) -> Result<Document> {
        let (doc, _) = self.get_or_create_position_document(position_id, DocumentKind::CoverLetter)?;
        self.save_source(doc.id, &format!("{}\n", text.trim()), note, true)?;
        self.document(doc.id)
    }

    /// Name and contact line for cover letters: from the structured profile, falling back to the e-mail in
    /// the base CV (Django `services.candidate_contact`).
    pub fn candidate_contact(&self) -> Result<(String, String)> {
        static EMAIL: OnceLock<Regex> = OnceLock::new();
        let data = self.db.with(db::profile_fields)?.data;
        let field = |k: &str| data.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let name = field("name");
        let mut email = field("email");
        if email.is_empty() {
            if let Some(base) = self.get_base_cv(false)? {
                let re = regex(&EMAIL, r"[\w.+-]+@[\w-]+\.[\w.]+");
                email = re
                    .find(&base.source)
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default();
            }
        }
        let location = field("location");
        let contact = [email.as_str(), location.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" | ");
        Ok((name, contact))
    }

    pub fn delete_files(&self, document_id: Id) -> Result<()> {
        let dir = document_dir(&self.data_dir, document_id);
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_err("removing", &dir, e)),
        }
    }
}

#[cfg(test)]
mod tests;
