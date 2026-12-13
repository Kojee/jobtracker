use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use lopdf::{dictionary, Object, Stream};

// ------------------------------------------------------------------ pure functions

#[test]
fn compat_block_replaces_glyphtounicode_lines_after_documentclass() {
    let src = "\\documentclass[10pt]{article}\n\\usepackage{lato}\n\\input{glyphtounicode}\n  \\pdfgentounicode=1\n\\begin{document}\nHi\n\\end{document}\n";
    let (out, changed) = make_tectonic_compatible(src);
    assert!(changed);
    assert_eq!(out.matches(COMPAT_MARKER).count(), 1);
    let dc = out.find("\\documentclass").unwrap();
    let block = out.find(COMPAT_MARKER).unwrap();
    let begin = out.find("\\begin{document}").unwrap();
    assert!(dc < block && block < begin);
    // The pdfTeX lines now only exist inside the guard.
    assert_eq!(out.matches("\\input{glyphtounicode}").count(), 1);
    assert!(out.contains("\\ifdefined\\pdfgentounicode\n  \\input{glyphtounicode}"));

    let (again, changed_again) = make_tectonic_compatible(&out);
    assert!(!changed_again);
    assert_eq!(again, out);
}

#[test]
fn compat_block_goes_before_begin_document_when_only_lato_is_used() {
    let src = "\\documentclass{article}\n\\usepackage[default]{lato}\n\\begin{document}\nx\n\\end{document}\n";
    let (out, changed) = make_tectonic_compatible(src);
    assert!(changed);
    assert!(out.contains(&format!("{COMPAT_BLOCK}\n\n\\begin{{document}}")));
    assert_eq!(make_tectonic_compatible(&out), (out.clone(), false));
}

#[test]
fn compat_block_leaves_other_sources_alone() {
    let src = "\\documentclass{article}\n\\begin{document}\nx\n\\end{document}\n";
    assert_eq!(make_tectonic_compatible(src), (src.to_string(), false));
}

#[test]
fn latex_escape_handles_every_special_char() {
    assert_eq!(
        latex_escape(r"a\b{c}$d&e#f^g_h%i~j"),
        r"a\textbackslash{}b\{c\}\$d\&e\#f\textasciicircum{}g\_h\%i\textasciitilde{}j"
    );
    assert_eq!(latex_escape("Zürich – plain"), "Zürich – plain");
}

#[test]
fn cover_letter_template_matches_latex_py() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
    let body = "  Dear team,\n\nI build things & ship them.\nSecond line.\n \n\n\nRegards,\nMarco\n";
    let tex = cover_letter_tex_dated(body, "Marco F", "m@x.net | Zürich", "Acme_Co", "ML #1", date);
    let expected = r"\documentclass[11pt,a4paper]{article}
\usepackage[top=0.9in,bottom=0.9in,left=1in,right=1in]{geometry}
\usepackage[svgnames]{xcolor}
\usepackage{fontspec}
\setmainfont{Lato}[Extension=.ttf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]
\setlength{\parindent}{0pt}
\setlength{\parskip}{0.8em}
\pagestyle{empty}
\begin{document}
{\color{SeaGreen}\LARGE Marco F}\\[2pt]
{\small m@x.net | Zürich}

\vspace{1.2em}
03 November 2026\\
Acme\_Co\\
\textbf{ML \#1}

\vspace{0.6em}
Dear team,

I build things \& ship them.\\
Second line.

Regards,\\
Marco

\end{document}
";
    assert_eq!(tex, expected);
}

#[test]
fn cover_letter_with_empty_body_uses_mbox() {
    let date = NaiveDate::from_ymd_opt(2026, 1, 9).unwrap();
    let tex = cover_letter_tex_dated("  \n\n ", "", "", "", "", date);
    assert!(tex.contains("\\vspace{0.6em}\n\\mbox{}\n\n\\end{document}\n"));
    assert!(tex.contains("09 January 2026\\\\\n"));
}

const SAMPLE_LOG: &str = "note: \"version 2\" Tectonic command-line interface activated
note: downloading lato.sty
note: Running TeX ...
error: main.tex:3: Undefined control sequence
warning: main.tex:9: Overfull \\hbox (2.3pt too wide) in paragraph
error: main.tex:12: Missing } inserted.
error: some/dir/part.tex:7: File `foo.sty' not found.
note: Writing `main.log` (2.07421875 KiB)
error: the TeX engine had an error
error: halted on potentially-recoverable error as specified
error: something without a location
";

#[test]
fn parses_errors_from_a_tectonic_log() {
    let errs = parse_errors(SAMPLE_LOG);
    assert_eq!(
        errs,
        vec![
            LatexError {
                line: Some(3),
                message: "Undefined control sequence".into()
            },
            LatexError {
                line: Some(12),
                message: "Missing } inserted.".into()
            },
            LatexError {
                line: Some(7),
                message: "File `foo.sty' not found.".into()
            },
            LatexError {
                line: None,
                message: "something without a location".into()
            },
        ]
    );
}

#[test]
fn keeps_at_most_twenty_errors() {
    let log: String = (1..=30).map(|i| format!("error: main.tex:{i}: boom {i}\n")).collect();
    let errs = parse_errors(&log);
    assert_eq!(errs.len(), 20);
    assert_eq!(errs[19].line, Some(20));
}

#[test]
fn tail_and_truncate_count_chars() {
    assert_eq!(tail_chars("ééabc", 3), "abc");
    assert_eq!(tail_chars("ab", 3), "ab");
    assert_eq!(truncate_chars("ééabc", 2), "éé");
    assert_eq!(truncate_chars("ab", 5), "ab");
}

// ------------------------------------------------------------------ fake engine

fn write_pdf(path: &Path, pages: usize) {
    let mut doc = lopdf::Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for _ in 0..pages {
        let content = doc.add_object(Stream::new(dictionary! {}, b"".to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => pages as i64 }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

/// Writes a PDF with as many pages as `\newpage` occurrences + 1, or fails with SAMPLE_LOG when the source
/// contains `\FAIL`. Records the last tex it compiled.
#[derive(Default)]
struct FakeEngine {
    runs: AtomicUsize,
    last_tex: Mutex<String>,
}

impl Engine for FakeEngine {
    fn compile(&self, main_tex: &Path, work_dir: &Path) -> Result<EngineOutput> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let tex = std::fs::read_to_string(main_tex).unwrap();
        *self.last_tex.lock().unwrap() = tex.clone();
        if tex.contains("\\FAIL") {
            return Ok(EngineOutput {
                success: false,
                output: SAMPLE_LOG.into(),
            });
        }
        write_pdf(&work_dir.join("main.pdf"), tex.matches("\\newpage").count() + 1);
        Ok(EngineOutput {
            success: true,
            output: "note: downloading x\nnote: Running TeX ...\nnote: Writing `main.pdf`".into(),
        })
    }
}

struct Env {
    docs: Documents,
    engine: Arc<FakeEngine>,
    dir: PathBuf,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn env() -> Env {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "jobtracker-docs-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Arc::new(FakeEngine::default());
    let db = model::Db::open_in_memory().unwrap();
    let docs = Documents::with_engine(db, dir.clone(), engine.clone());
    Env { docs, engine, dir }
}

fn set_profile(docs: &Documents, cv_file: &str, cv_text: &str, data: &str) {
    docs.db
        .with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO profile (id, cv_file, cv_text, data, updated_at) VALUES (1, ?1, ?2, ?3, ?4)",
                rusqlite::params![cv_file, cv_text, data, db::now()],
            )
        })
        .unwrap();
}

fn add_position(docs: &Documents, company: &str, title: &str) -> Id {
    docs.db
        .with(|c| {
            let ts = db::now();
            c.execute(
                "INSERT OR IGNORE INTO company (name, created_at) VALUES (?1, ?2)",
                rusqlite::params![company, ts],
            )?;
            let cid: Id = c.query_row("SELECT id FROM company WHERE name = ?1", [company], |r| r.get(0))?;
            c.execute(
                "INSERT INTO position (company_id, title, first_seen_at, last_seen_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3, ?3, ?3)",
                rusqlite::params![cid, title, ts],
            )?;
            Ok(c.last_insert_rowid())
        })
        .unwrap()
}

fn profile_cv(docs: &Documents) -> (String, Option<String>) {
    docs.db
        .with(|c| {
            c.query_row("SELECT cv_text, cv_uploaded_at FROM profile WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
        })
        .unwrap()
}

const CV: &str = "\\documentclass{article}\n\\usepackage[default]{lato}\n\\input{glyphtounicode}\n\\pdfgentounicode=1\n\\begin{document}\nMarco -- marco@example.net\n\\end{document}\n";

// ------------------------------------------------------------------ service

#[test]
fn base_cv_is_created_from_uploaded_tex_with_compat_block_and_compiled() {
    let e = env();
    assert!(e.docs.get_base_cv(false).unwrap().is_none());
    set_profile(&e.docs, "cv/marco.TEX", CV, "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    assert!(base.is_base);
    assert_eq!(base.kind, DocumentKind::Cv);
    assert!(base.source.contains(COMPAT_MARKER));
    assert_eq!(base.status, DocumentStatus::Ok);
    assert_eq!(base.page_count, Some(1));
    assert!(base.compiled_at.is_some());
    assert!(base.errors.is_empty());
    assert!(!base.compile_log.contains("note: downloading"));
    assert!(pdf_path(&e.dir, base.id).is_file());
    assert_eq!(e.engine.runs.load(Ordering::SeqCst), 1);

    let revs = e.docs.revisions(base.id).unwrap();
    let notes: Vec<_> = revs.iter().map(|r| r.note.as_str()).collect();
    assert_eq!(
        notes,
        [
            "added pdfLaTeX/Tectonic compatibility block",
            "imported from uploaded CV"
        ]
    );
    assert_eq!(revs[1].source, CV);

    // Second call returns the same document without compiling again.
    assert_eq!(e.docs.get_base_cv(true).unwrap().unwrap().id, base.id);
    assert_eq!(e.engine.runs.load(Ordering::SeqCst), 1);
}

#[test]
fn base_cv_without_tex_upload_is_empty_and_not_compiled() {
    let e = env();
    set_profile(&e.docs, "cv/marco.pdf", "plain text", "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    assert_eq!(base.source, "");
    assert_eq!(base.status, DocumentStatus::Never);
    assert!(e.docs.revisions(base.id).unwrap().is_empty());
    assert_eq!(e.engine.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn save_source_is_a_noop_when_unchanged_and_truncates_notes() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    let before = e.docs.revisions(base.id).unwrap().len();
    assert!(!e.docs.save_source(base.id, &base.source, "same", false).unwrap());
    assert_eq!(e.docs.revisions(base.id).unwrap().len(), before);

    let long_note = "é".repeat(400);
    assert!(e.docs.save_source(base.id, "new source", &long_note, false).unwrap());
    let revs = e.docs.revisions(base.id).unwrap();
    assert_eq!(revs.len(), before + 1);
    assert_eq!(revs[0].source, "new source");
    assert_eq!(revs[0].note.chars().count(), 300);
    assert!(!revs[0].sent);
}

#[test]
fn first_save_creates_a_revision_even_when_source_is_unchanged() {
    let e = env();
    let pid = add_position(&e.docs, "Acme", "Engineer");
    let id = e
        .docs
        .db
        .with(|c| db::insert_document(c, DocumentKind::CoverLetter, Some(pid), false, None))
        .unwrap();
    assert!(e.docs.save_source(id, "", "first", false).unwrap());
    assert!(!e.docs.save_source(id, "", "second", false).unwrap());
    assert_eq!(e.docs.revisions(id).unwrap().len(), 1);
}

#[test]
fn compile_errors_are_stored_and_previous_pdf_and_page_count_kept() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    assert!(e
        .docs
        .save_source(base.id, &format!("{CV}\\FAIL"), "broken", true)
        .unwrap());
    let doc = e.docs.compile_document(base.id).unwrap();
    assert_eq!(doc.status, DocumentStatus::Error);
    assert_eq!(doc.errors.len(), 4);
    assert_eq!(doc.errors[0].line, Some(3));
    assert_eq!(doc.page_count, Some(1));
    assert!(pdf_path(&e.dir, base.id).is_file());
}

#[test]
fn failing_compile_without_parseable_errors_reports_output_tail() {
    struct Silent;
    impl Engine for Silent {
        fn compile(&self, _: &Path, _: &Path) -> Result<EngineOutput> {
            Ok(EngineOutput {
                success: false,
                output: "  \n".into(),
            })
        }
    }
    let e = env();
    let out = compile_tex_with(&Silent, "x", &e.dir.join("w")).unwrap();
    assert!(!out.ok);
    assert_eq!(
        out.errors,
        vec![LatexError {
            line: None,
            message: "compile failed".into()
        }]
    );

    let missing = TectonicCli {
        program: None,
        timeout: COMPILE_TIMEOUT,
    };
    let out = compile_tex_with(&missing, "x", &e.dir.join("w2")).unwrap();
    // The hint after the colon differs per platform (Homebrew on macOS, PATH elsewhere).
    assert!(
        out.errors[0].message.starts_with("tectonic is not installed: "),
        "{}",
        out.errors[0].message
    );
}

#[test]
fn bundled_tectonic_sits_in_the_app_helpers_folder() {
    let exe = Path::new("/Applications/JobTracker.app/Contents/MacOS/JobTracker");
    assert_eq!(
        crate::engine::bundled_path(exe),
        Some(PathBuf::from("/Applications/JobTracker.app/Contents/Helpers/tectonic"))
    );
    assert_eq!(crate::engine::bundled_path(Path::new("/")), None);
}

#[test]
fn compile_tex_counts_pages() {
    let e = env();
    let engine = FakeEngine::default();
    let out = compile_tex_with(&engine, "a\\newpage b\\newpage c", &e.dir.join("draft")).unwrap();
    assert!(out.ok);
    assert_eq!(out.page_count, Some(3));
    assert_eq!(out.pdf, Some(e.dir.join("draft").join("main.pdf")));
}

#[test]
fn position_cv_is_forked_from_base_and_cover_letter_starts_blank() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let pid = add_position(&e.docs, "Acme", "ML Engineer");
    let (cv, created) = e.docs.get_or_create_position_document(pid, DocumentKind::Cv).unwrap();
    assert!(created);
    let base = e.docs.get_base_cv(false).unwrap().unwrap();
    assert_eq!(cv.based_on_id, Some(base.id));
    assert_eq!(cv.source, base.source);
    assert_eq!(cv.position_id, Some(pid));
    assert_eq!(cv.status, DocumentStatus::Ok);
    assert_eq!(e.docs.revisions(cv.id).unwrap()[0].note, "created from base CV");

    let (again, created) = e.docs.get_or_create_position_document(pid, DocumentKind::Cv).unwrap();
    assert!(!created);
    assert_eq!(again.id, cv.id);

    let (cl, created) = e
        .docs
        .get_or_create_position_document(pid, DocumentKind::CoverLetter)
        .unwrap();
    assert!(created);
    assert_eq!(cl.source, "");
    assert_eq!(cl.based_on_id, None);
    assert_eq!(e.docs.revisions(cl.id).unwrap()[0].note, "created (blank)");

    assert!(matches!(
        e.docs.get_or_create_position_document(9999, DocumentKind::Cv),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn cover_letter_is_wrapped_with_profile_and_position() {
    let e = env();
    set_profile(
        &e.docs,
        "cv.tex",
        CV,
        r#"{"name": "Marco Filippozzi", "location": "Zürich"}"#,
    );
    e.docs.get_base_cv(true).unwrap();
    let pid = add_position(&e.docs, "Acme & Co", "Research_Engineer");
    let doc = e
        .docs
        .save_cover_letter(pid, "\n\nDear Acme,\n\nHello.\n\n", "/prep: cover letter")
        .unwrap();
    assert_eq!(doc.source, "Dear Acme,\n\nHello.\n");
    assert_eq!(doc.status, DocumentStatus::Ok);
    let tex = e.engine.last_tex.lock().unwrap().clone();
    assert!(tex.contains("{\\color{SeaGreen}\\LARGE Marco Filippozzi}"));
    // E-mail falls back to the base CV.
    assert!(tex.contains("{\\small marco@example.net | Zürich}"));
    assert!(tex.contains("Acme \\& Co\\\\\n\\textbf{Research\\_Engineer}"));
    assert!(tex.contains("Dear Acme,\n\nHello."));
}

#[test]
fn candidate_contact_prefers_profile_email() {
    let e = env();
    set_profile(&e.docs, "", "", r#"{"name": "M", "email": "p@q.io"}"#);
    assert_eq!(e.docs.candidate_contact().unwrap(), ("M".into(), "p@q.io".into()));
    set_profile(&e.docs, "", "", "{}");
    assert_eq!(e.docs.candidate_contact().unwrap(), (String::new(), String::new()));
}

#[test]
fn snapshot_sent_copies_the_pdf() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let pid = add_position(&e.docs, "Acme", "Engineer");
    let (cv, _) = e.docs.get_or_create_position_document(pid, DocumentKind::Cv).unwrap();
    let rev = e.docs.snapshot_sent(cv.id, "sent with application").unwrap();
    assert!(rev.sent);
    assert_eq!(rev.source, cv.source);
    assert_eq!(rev.note, "sent with application");
    let expected = document_dir(&e.dir, cv.id).join(format!("rev_{}.pdf", rev.id));
    assert_eq!(PathBuf::from(&rev.pdf_path), std::path::absolute(&expected).unwrap());
    assert!(expected.is_file());

    // A document whose last compile failed gets a sent revision without a PDF.
    e.docs.save_source(cv.id, "\\FAIL", "x", true).unwrap();
    let rev = e.docs.snapshot_sent(cv.id, "sent").unwrap();
    assert!(rev.sent);
    assert_eq!(rev.pdf_path, "");
}

#[test]
fn editing_or_restoring_the_base_cv_syncs_profile_text() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    assert_eq!(profile_cv(&e.docs).1, None);

    let doc = e.docs.edit_source(base.id, "edited", "").unwrap();
    assert_eq!(doc.source, "edited");
    assert_eq!(e.docs.revisions(base.id).unwrap()[0].note, "save");
    let (text, uploaded) = profile_cv(&e.docs);
    assert_eq!(text, "edited");
    assert!(uploaded.is_some());

    let original = e.docs.revisions(base.id).unwrap().pop().unwrap();
    let doc = e.docs.restore_revision(base.id, original.id).unwrap();
    assert_eq!(doc.source, CV);
    assert!(e.docs.revisions(base.id).unwrap()[0]
        .note
        .starts_with("restored revision from "));
    assert_eq!(profile_cv(&e.docs).0, CV);

    // Position documents never touch the profile.
    let pid = add_position(&e.docs, "Acme", "Engineer");
    let (cv, _) = e.docs.get_or_create_position_document(pid, DocumentKind::Cv).unwrap();
    e.docs.edit_source(cv.id, "tailored", "x").unwrap();
    assert_eq!(profile_cv(&e.docs).0, CV);

    assert!(matches!(
        e.docs.restore_revision(cv.id, original.id),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn uploading_a_tex_cv_replaces_the_base_source() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    assert!(e.docs.apply_uploaded_cv("cv.pdf").unwrap().is_none());
    let created = e.docs.apply_uploaded_cv("cv.tex").unwrap().unwrap();
    assert!(created.source.contains(COMPAT_MARKER));
    set_profile(
        &e.docs,
        "cv2.tex",
        "\\documentclass{article}\\begin{document}new\\end{document}",
        "{}",
    );
    let updated = e.docs.apply_uploaded_cv("cv2.tex").unwrap().unwrap();
    assert_eq!(updated.id, created.id);
    assert!(updated.source.contains("new"));
    assert_eq!(e.docs.revisions(created.id).unwrap()[0].note, "uploaded cv2.tex");
}

#[test]
fn delete_files_removes_the_document_dir() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    assert!(document_dir(&e.dir, base.id).is_dir());
    e.docs.delete_files(base.id).unwrap();
    assert!(!document_dir(&e.dir, base.id).exists());
    e.docs.delete_files(base.id).unwrap();
}

#[test]
fn concurrent_compiles_of_one_document_do_not_clash() {
    let e = env();
    set_profile(&e.docs, "cv.tex", CV, "{}");
    let base = e.docs.get_base_cv(true).unwrap().unwrap();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let doc = e.docs.compile_document(base.id).unwrap();
                assert_eq!(doc.status, DocumentStatus::Ok);
            });
        }
    });
}
