//! Compiles the user's real base CV and a cover letter with the real `tectonic` binary. Skipped (passes with
//! a note) when no tectonic is found; run with `cargo test -p jobtracker-docs --test tectonic -- --nocapture`
//! to see timings.

use std::path::PathBuf;
use std::time::Instant;

use docs::{compile_tex, Documents, TectonicCli, COMPAT_MARKER};
use types::domain::{DocumentKind, DocumentStatus};

const BASE_CV: &str = include_str!("fixtures/base_cv.tex");

fn tectonic() -> Option<TectonicCli> {
    let t = TectonicCli::from_env();
    if t.is_available() {
        Some(t)
    } else {
        eprintln!("tectonic not found (PATH, $JOBTRACKER_TECTONIC, Homebrew); skipping");
        None
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jobtracker-docs-it-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn real_base_cv_compiles_to_one_page() {
    if tectonic().is_none() {
        return;
    }
    let dir = scratch("cv");
    let t0 = Instant::now();
    let out = compile_tex(BASE_CV, &dir).expect("compile");
    eprintln!(
        "base CV compiled in {:.2?} (ok={}, pages={:?})",
        t0.elapsed(),
        out.ok,
        out.page_count
    );
    assert!(out.ok, "errors: {:?}\nlog:\n{}", out.errors, out.log);
    assert!(out.errors.is_empty());
    assert_eq!(out.page_count, Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn base_cv_and_cover_letter_through_the_service() {
    if tectonic().is_none() {
        return;
    }
    let dir = scratch("service");
    let db = model::Db::open_in_memory().expect("db");
    db.with(|c| {
        let ts = chrono::Utc::now().to_rfc3339();
        c.execute(
            "INSERT INTO profile (id, cv_file, cv_text, data, updated_at) VALUES (1, 'cv/base.tex', ?1, ?2, ?3)",
            rusqlite::params![BASE_CV, r#"{"name": "Marco Filippozzi", "location": "Zürich"}"#, ts],
        )?;
        c.execute("INSERT INTO company (name, created_at) VALUES ('Acme & Co', ?1)", [&ts])?;
        c.execute(
            "INSERT INTO position (company_id, title, first_seen_at, last_seen_at, created_at, updated_at)
             VALUES (1, 'Research Engineer, ML_Infra', ?1, ?1, ?1, ?1)",
            [&ts],
        )
    })
    .expect("seed");
    let docs = Documents::new(db, dir.clone());

    let t0 = Instant::now();
    let base = docs.get_base_cv(true).expect("base cv").expect("created");
    eprintln!("base CV via service in {:.2?}", t0.elapsed());
    assert!(base.source.contains(COMPAT_MARKER));
    assert_eq!(base.status, DocumentStatus::Ok, "errors: {:?}", base.errors);
    assert_eq!(base.page_count, Some(1));
    assert!(docs::pdf_path(&dir, base.id).is_file());

    let t0 = Instant::now();
    let letter = docs
        .save_cover_letter(
            1,
            "Dear hiring team,\n\nI am applying for the role & would love to talk.\nBest, 100% sure.\n\nMarco",
            "test",
        )
        .expect("cover letter");
    eprintln!("cover letter (create blank + save) in {:.2?}", t0.elapsed());
    assert_eq!(letter.kind, DocumentKind::CoverLetter);
    assert_eq!(
        letter.status,
        DocumentStatus::Ok,
        "errors: {:?}\n{}",
        letter.errors,
        letter.compile_log
    );
    assert_eq!(letter.page_count, Some(1));

    let rev = docs
        .snapshot_sent(letter.id, "sent with application")
        .expect("snapshot");
    assert!(PathBuf::from(&rev.pdf_path).is_file());
    let _ = std::fs::remove_dir_all(&dir);
}
