//! Deleting companies and positions hides them: scans leave them alone, adding them again restores them.

use std::path::Path;

use regex::Regex;
use rusqlite::Connection;
use types::domain::{DocumentKind, Id, PositionStatus, Source};
use types::scrape::Job;

use crate::companies::{self, CompanyPatch, NewCompany};
use crate::documents::{self, NewDocument};
use crate::positions::{self, NewPosition, PositionFilter, PositionPatch};
use crate::services::{self, upsert_jobs};
use crate::{comments, scans, Db, MIGRATIONS};

fn company(db: &Db, name: &str) -> Id {
    let new = NewCompany {
        name: name.into(),
        careers_url: format!("https://{}.test/jobs", name.to_lowercase()),
        ..Default::default()
    };
    companies::create(db, &new).unwrap().id
}

fn job(title: &str, url: &str) -> Job {
    Job {
        title: title.into(),
        url: url.into(),
        ..Default::default()
    }
}

fn position(db: &Db, company_id: Id, title: &str, url: &str) -> Id {
    let new = NewPosition {
        company_id,
        title: title.into(),
        url: url.into(),
        ..Default::default()
    };
    positions::create(db, &new).unwrap().id
}

fn titles(db: &Db) -> Vec<String> {
    let mut t: Vec<String> = positions::list(db, &PositionFilter::default())
        .unwrap()
        .into_iter()
        .map(|i| i.position.title)
        .collect();
    t.sort();
    t
}

#[test]
fn scans_do_not_bring_a_deleted_posting_back() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    let jobs = [
        job("Backend", "https://acme.test/1"),
        job("Frontend", "https://acme.test/2"),
        job("No link", ""),
    ];
    assert_eq!(upsert_jobs(&db, acme, &jobs, Source::Scan, true, false).unwrap().new, 3);
    for item in positions::list(&db, &PositionFilter::default()).unwrap() {
        if item.position.title != "Frontend" {
            positions::delete(&db, item.position.id).unwrap();
        }
    }

    let n = upsert_jobs(&db, acme, &jobs, Source::Scan, true, false).unwrap();
    assert_eq!(
        (n.found, n.new, n.updated, n.closed, n.skipped_deleted),
        (3, 0, 1, 0, 2)
    );
    assert_eq!(titles(&db), ["Frontend"]);

    // Gone from the careers page: deleted ones do not count as closed.
    let n = upsert_jobs(&db, acme, &[], Source::Scan, true, false).unwrap();
    assert_eq!((n.closed, n.skipped_deleted), (1, 0));
}

#[test]
fn a_capture_restores_a_deleted_posting() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    let id = position(&db, acme, "Backend", "https://acme.test/1");
    comments::create(&db, id, "nice team").unwrap();
    positions::delete(&db, id).unwrap();

    let captured = Job {
        description: "Rust".into(),
        ..job("Backend", "https://acme.test/1/")
    };
    let n = upsert_jobs(&db, acme, &[captured], Source::Extension, false, false).unwrap();
    assert_eq!((n.new, n.updated, n.skipped_deleted), (0, 1, 0));
    assert_eq!(positions::get(&db, id).unwrap().description, "Rust");
    assert_eq!(comments::list(&db, id).unwrap().len(), 1);
}

#[test]
fn a_live_posting_wins_over_a_deleted_one_with_the_same_url() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    let live = position(&db, acme, "Old", "https://acme.test/1");
    let deleted = position(&db, acme, "Newer", "https://acme.test/1");
    positions::delete(&db, deleted).unwrap();
    let n = upsert_jobs(&db, acme, &[job("X", "https://acme.test/1")], Source::Scan, true, false).unwrap();
    assert_eq!((n.updated, n.skipped_deleted, n.closed), (1, 0, 0));
    assert!(positions::get(&db, live).unwrap().is_open);
}

#[test]
fn adding_a_deleted_position_again_restores_it() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    let id = position(&db, acme, "Backend", "https://acme.test/1");
    let patch = PositionPatch {
        status: Some(PositionStatus::Looking),
        notes: Some("ask Ada".into()),
        is_open: Some(false),
        ..Default::default()
    };
    positions::update(&db, id, &patch).unwrap();
    positions::delete(&db, id).unwrap();

    assert_eq!(position(&db, acme, "Backend II", "https://acme.test/1/"), id);
    let p = positions::get(&db, id).unwrap();
    assert_eq!(
        (p.title.as_str(), p.notes.as_str(), p.status),
        ("Backend II", "ask Ada", PositionStatus::Looking)
    );
    assert!(p.is_open && p.closed_at.is_none());

    // Another URL, or another company, is another posting.
    positions::delete(&db, id).unwrap();
    assert_ne!(position(&db, acme, "Backend II", "https://acme.test/9"), id);
    let other = company(&db, "Other");
    assert_ne!(position(&db, other, "Backend II", "https://acme.test/1"), id);
}

#[test]
fn deleted_positions_cannot_be_read_or_written() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    let id = position(&db, acme, "Backend", "https://acme.test/1");
    positions::delete(&db, id).unwrap();
    assert!(positions::get(&db, id).is_err());
    assert!(positions::get_item(&db, id).is_err());
    assert!(positions::update(&db, id, &PositionPatch::default()).is_err());
    assert!(positions::set_description(&db, id, "x").is_err());
    assert!(positions::mark_prepared(&db, id, None, None).is_err());
    assert!(positions::delete(&db, id).is_err());
    assert!(services::find_position_by_url(&db, "https://acme.test/1")
        .unwrap()
        .is_none());
    let s = services::stats(&db).unwrap();
    assert_eq!((s.positions_open, s.positions_new, s.by_status.len()), (0, 0, 0));
    assert_eq!(companies::list(&db).unwrap()[0].open_positions, 0);
}

#[test]
fn a_company_comes_back_with_exactly_the_positions_it_had() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    let kept = position(&db, acme, "Kept", "https://acme.test/1");
    let dropped = position(&db, acme, "Dropped", "https://acme.test/2");
    let doc = NewDocument {
        kind: DocumentKind::Cv,
        position_id: Some(kept),
        is_base: false,
        based_on_id: None,
        source: "tex".into(),
    };
    documents::create(&db, &doc).unwrap();
    let run = scans::create_run(&db).unwrap();
    let snap = scans::NewSnapshot::new(run.id, acme, types::domain::SnapshotStatus::NeedsReview);
    scans::create_snapshot(&db, &snap).unwrap();
    positions::delete(&db, dropped).unwrap();
    companies::delete(&db, acme).unwrap();

    assert!(companies::list(&db).unwrap().is_empty());
    assert!(companies::list_scannable(&db, &[], true).unwrap().is_empty());
    assert!(companies::delete(&db, acme).is_err());
    assert!(companies::update(&db, acme, &CompanyPatch::default()).is_err());
    assert!(companies::mark_company_ok(&db, acme, "ashby").is_err());
    assert!(companies::mark_checked_manually(&db, acme).is_err());
    assert!(positions::get(&db, kept).is_err());
    assert!(positions::update(&db, kept, &PositionPatch::default()).is_err());
    let s = services::stats(&db).unwrap();
    assert_eq!((s.companies, s.positions_open, s.snapshots_needing_review), (0, 0, 0));

    // Any case of the name; a new careers URL replaces the old one.
    let (c, created) = companies::get_or_create_by_name(&db, "ACME", "https://acme.test/careers").unwrap();
    assert_eq!((c.id, c.name.as_str(), created), (acme, "Acme", true));
    assert_eq!(c.careers_url, "https://acme.test/careers");
    assert_eq!(titles(&db), ["Kept"]);
    assert_eq!(documents::for_position(&db, kept).unwrap().len(), 1);
}

#[test]
fn renaming_to_a_deleted_companys_name_explains_itself() {
    let db = Db::open_in_memory().unwrap();
    let acme = company(&db, "Acme");
    companies::delete(&db, acme).unwrap();
    let other = company(&db, "Other");
    let patch = CompanyPatch {
        name: Some("Acme".into()),
        ..Default::default()
    };
    let err = companies::update(&db, other, &patch).unwrap_err().to_string();
    assert!(err.contains("deleted company"), "{err}");
}

#[test]
fn migration_keeps_the_rows_of_an_existing_database() {
    let path = std::env::temp_dir().join(format!("jobtracker-soft-delete-{}.sqlite3", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let c = Connection::open(&path).unwrap();
        c.execute_batch(&format!(
            "CREATE TABLE schema_migration (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL);
             {}
             INSERT INTO schema_migration VALUES ('0001_initial', '2026-01-01T00:00:00Z');
             INSERT INTO company (name, created_at) VALUES ('Acme', '2026-01-01T00:00:00.000000Z');
             INSERT INTO position (company_id, title, first_seen_at, last_seen_at, created_at, updated_at) VALUES
                (1, 'Backend', '2026-01-01T00:00:00.000000Z', '2026-01-01T00:00:00.000000Z',
                 '2026-01-01T00:00:00.000000Z', '2026-01-01T00:00:00.000000Z');",
            MIGRATIONS[0].1
        ))
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert_eq!(titles(&db), ["Backend"]);
    positions::delete(&db, 1).unwrap();
    assert!(titles(&db).is_empty());
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Reading the tables directly would show deleted rows. SQL that means to must say so (`0002_soft_delete.sql`).
#[test]
fn sql_reads_go_through_the_live_views() {
    let read = Regex::new(r"\b(FROM|JOIN) (position|company)\b").unwrap();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut pending = vec![crates.to_path_buf()];
    let (mut offenders, mut files) = (Vec::new(), 0);
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" {
                    pending.push(path);
                }
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
                files += 1;
                let source = std::fs::read_to_string(&path).unwrap();
                let code = source.split("#[cfg(test)]\nmod tests {").next().unwrap_or_default();
                for (i, line) in code.lines().enumerate() {
                    if read.is_match(line) && !line.contains("/* incl. deleted */") {
                        offenders.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
                    }
                }
            }
        }
    }
    assert!(files > 20, "only {files} source files found");
    assert!(
        offenders.is_empty(),
        "read live_position / live_company instead:\n{}",
        offenders.join("\n")
    );
}
