//! Integration test for `jobtracker import-django`: a tiny Django-shaped data folder imported into a temp dir.

use std::fs;
use std::path::Path;
use std::process::Command;

use rusqlite::Connection;
use serde_json::Value;

/// `tracker_*` tables as Django created them (`sqlite3 db.sqlite3 .schema`).
const DJANGO_SCHEMA: &str = r#"
CREATE TABLE "tracker_company" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "name" varchar(200) NOT NULL UNIQUE, "careers_url" varchar(1000) NOT NULL, "website" varchar(500) NOT NULL, "scrape_status" varchar(20) NOT NULL, "scrape_note" text NOT NULL, "adapter" varchar(40) NOT NULL, "last_scanned_at" datetime NULL, "last_checked_manually_at" datetime NULL, "notes" text NOT NULL, "created_at" datetime NOT NULL);
CREATE TABLE "tracker_scanrun" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "started_at" datetime NOT NULL, "finished_at" datetime NULL, "summary" text NOT NULL CHECK ((JSON_VALID("summary") OR "summary" IS NULL)));
CREATE TABLE "tracker_capture" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "url" varchar(1000) NOT NULL, "title" varchar(500) NOT NULL, "html_path" varchar(500) NOT NULL, "text_path" varchar(500) NOT NULL, "status" varchar(20) NOT NULL, "note" text NOT NULL, "created_at" datetime NOT NULL, "company_id" bigint NULL REFERENCES "tracker_company" ("id") DEFERRABLE INITIALLY DEFERRED);
CREATE TABLE "tracker_comment" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "text" text NOT NULL, "created_at" datetime NOT NULL, "position_id" bigint NOT NULL REFERENCES "tracker_position" ("id") DEFERRABLE INITIALLY DEFERRED);
CREATE TABLE "tracker_snapshot" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "adapter" varchar(40) NOT NULL, "status" varchar(20) NOT NULL, "html_path" varchar(500) NOT NULL, "text_path" varchar(500) NOT NULL, "error" text NOT NULL, "jobs_found" integer NOT NULL, "jobs_kept" integer NOT NULL, "jobs_new" integer NOT NULL, "created_at" datetime NOT NULL, "company_id" bigint NOT NULL REFERENCES "tracker_company" ("id") DEFERRABLE INITIALLY DEFERRED, "run_id" bigint NOT NULL REFERENCES "tracker_scanrun" ("id") DEFERRABLE INITIALLY DEFERRED);
CREATE TABLE "tracker_document" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "kind" varchar(20) NOT NULL, "is_base" bool NOT NULL, "source" text NOT NULL, "status" varchar(10) NOT NULL, "compile_log" text NOT NULL, "errors" text NOT NULL CHECK ((JSON_VALID("errors") OR "errors" IS NULL)), "page_count" integer NULL, "compiled_at" datetime NULL, "created_at" datetime NOT NULL, "updated_at" datetime NOT NULL, "based_on_id" bigint NULL REFERENCES "tracker_document" ("id") DEFERRABLE INITIALLY DEFERRED, "position_id" bigint NULL REFERENCES "tracker_position" ("id") DEFERRABLE INITIALLY DEFERRED);
CREATE TABLE "tracker_documentrevision" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "source" text NOT NULL, "note" varchar(300) NOT NULL, "sent" bool NOT NULL, "pdf_path" varchar(500) NOT NULL, "created_at" datetime NOT NULL, "document_id" bigint NOT NULL REFERENCES "tracker_document" ("id") DEFERRABLE INITIALLY DEFERRED);
CREATE TABLE "tracker_skill" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "name" varchar(100) NOT NULL UNIQUE, "category" varchar(30) NOT NULL, "aliases" text NOT NULL CHECK ((JSON_VALID("aliases") OR "aliases" IS NULL)), "level" varchar(10) NOT NULL, "level_set_by_user" bool NOT NULL, "created_at" datetime NOT NULL);
CREATE TABLE "tracker_positionskill" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "required" bool NOT NULL, "position_id" bigint NOT NULL REFERENCES "tracker_position" ("id") DEFERRABLE INITIALLY DEFERRED, "skill_id" bigint NOT NULL REFERENCES "tracker_skill" ("id") DEFERRABLE INITIALLY DEFERRED, CONSTRAINT "one_link_per_position_skill" UNIQUE ("position_id", "skill_id"));
CREATE TABLE "tracker_answer" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "question" varchar(500) NOT NULL, "answer" text NOT NULL, "created_at" datetime NOT NULL, "updated_at" datetime NOT NULL);
CREATE TABLE "tracker_profile" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "cv_file" varchar(100) NOT NULL, "cv_text" text NOT NULL, "cv_uploaded_at" datetime NULL, "data" text NOT NULL CHECK ((JSON_VALID("data") OR "data" IS NULL)), "preferences" text NOT NULL, "filter_locations" text NOT NULL CHECK ((JSON_VALID("filter_locations") OR "filter_locations" IS NULL)), "filter_keywords" text NOT NULL CHECK ((JSON_VALID("filter_keywords") OR "filter_keywords" IS NULL)), "version" integer NOT NULL, "profile_extracted_at" datetime NULL, "updated_at" datetime NOT NULL, "filter_exclude_locations" text NOT NULL CHECK ((JSON_VALID("filter_exclude_locations") OR "filter_exclude_locations" IS NULL)), "filter_exclude_keywords" text NOT NULL CHECK ((JSON_VALID("filter_exclude_keywords") OR "filter_exclude_keywords" IS NULL)), "projects" text NOT NULL, "application_fields" text NOT NULL CHECK ((JSON_VALID("application_fields") OR "application_fields" IS NULL)));
CREATE TABLE "tracker_position" ("id" integer NOT NULL PRIMARY KEY AUTOINCREMENT, "title" varchar(300) NOT NULL, "url" varchar(1000) NOT NULL, "location" varchar(300) NOT NULL, "description" text NOT NULL, "salary" varchar(200) NOT NULL, "external_id" varchar(200) NOT NULL, "source" varchar(20) NOT NULL, "status" varchar(20) NOT NULL, "applied_at" date NULL, "next_action" varchar(300) NOT NULL, "contact" varchar(300) NOT NULL, "is_open" bool NOT NULL, "first_seen_at" datetime NOT NULL, "last_seen_at" datetime NOT NULL, "closed_at" datetime NULL, "match_score" integer NULL, "match_rationale" text NOT NULL, "match_profile_version" integer NULL, "matched_at" datetime NULL, "created_at" datetime NOT NULL, "updated_at" datetime NOT NULL, "company_id" bigint NOT NULL REFERENCES "tracker_company" ("id") DEFERRABLE INITIALLY DEFERRED, "skills_extracted_at" datetime NULL, "posted_at" datetime NULL, "prep_answers" text NOT NULL CHECK ((JSON_VALID("prep_answers") OR "prep_answers" IS NULL)), "prep_note" text NOT NULL, "prepared_at" datetime NULL, "notes" text NOT NULL, "interviewed_at" date NULL, "rejected_at" date NULL);
"#;

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, content).expect("write");
}

/// Build a Django data folder with non-contiguous ids, files, and one dangling file reference.
fn build_fixture(src: &Path) {
    let d = src.display();
    write(&src.join("snapshots/20261019/acme-1.html"), "<html>acme</html>");
    write(&src.join("snapshots/20261019/acme-1.txt"), "acme");
    write(&src.join("snapshots/20261020/cap-1.txt"), "captured");
    write(&src.join("documents/7/rev_12.pdf"), "%PDF-1.5 rev");
    write(&src.join("documents/7/current.pdf"), "%PDF-1.5 current");
    write(&src.join("uploads/cv/main.tex"), "\\documentclass{article}");

    let conn = Connection::open(src.join("db.sqlite3")).expect("open fixture");
    conn.execute_batch(DJANGO_SCHEMA).expect("schema");
    conn.execute_batch(&format!(
        r#"
INSERT INTO tracker_company VALUES (3, 'Acme', 'https://boards.greenhouse.io/acme', 'https://acme.test', 'ok', '', 'greenhouse',
  '2026-10-19 17:43:53.920667', NULL, '', '2026-09-01 08:00:00');
INSERT INTO tracker_company VALUES (9, 'Globex', '', '', 'untested', '', '', NULL, NULL, 'note', '2026-09-02 09:30:00.5');
INSERT INTO tracker_scanrun VALUES (5, '2026-10-19 17:40:00.000001', '2026-10-19 17:45:00', '{{"companies": 2}}');
INSERT INTO tracker_position (id, title, url, location, description, salary, external_id, source, status, applied_at,
  next_action, contact, is_open, first_seen_at, last_seen_at, closed_at, match_score, match_rationale,
  match_profile_version, matched_at, created_at, updated_at, company_id, skills_extracted_at, posted_at, prep_answers,
  prep_note, prepared_at, notes, interviewed_at, rejected_at)
VALUES (42, 'Rust Engineer', 'https://acme.test/jobs/1', 'Remote', 'desc', '', 'gh-1', 'scan', 'applied', '2026-10-21',
  '', '', 1, '2026-09-07 22:00:00', '2026-10-19 17:43:53.920667', NULL, 88, 'good fit', 3, '2026-10-20 10:00:00',
  '2026-09-07 22:00:00', '2026-10-21 12:00:00', 3, NULL, '2026-09-05 00:00:00', '[{{"q": "Why?", "a": "Because"}}]',
  'note', '2026-10-20 11:00:00', '', NULL, NULL);
INSERT INTO tracker_position (id, title, url, location, description, salary, external_id, source, status, applied_at,
  next_action, contact, is_open, first_seen_at, last_seen_at, closed_at, match_score, match_rationale,
  match_profile_version, matched_at, created_at, updated_at, company_id, skills_extracted_at, posted_at, prep_answers,
  prep_note, prepared_at, notes, interviewed_at, rejected_at)
VALUES (77, 'Closed role', '', '', '', '', '', 'manual', 'new', NULL, '', '', 0, '2026-09-01 00:00:00',
  '2026-09-02 00:00:00', '2026-09-03 00:00:00', NULL, '', NULL, NULL, '2026-09-01 00:00:00', '2026-09-03 00:00:00', 9,
  NULL, NULL, '[]', '', NULL, '', NULL, NULL);
INSERT INTO tracker_comment VALUES (1, 'Called recruiter', '2026-10-22 09:00:00', 42);
INSERT INTO tracker_snapshot VALUES (11, 'greenhouse', 'ok', '{d}/snapshots/20261019/acme-1.html',
  '{d}/snapshots/20261019/acme-1.txt', '', 10, 5, 1, '2026-10-19 17:43:53.920667', 3, 5);
INSERT INTO tracker_snapshot VALUES (12, '', 'error', '', '', 'timeout', 0, 0, 0, '2026-10-19 17:44:00', 9, 5);
INSERT INTO tracker_capture VALUES (2, 'https://globex.test/job', 'Job', '', '{d}/snapshots/20261020/cap-1.txt', 'done', '',
  '2026-10-20 08:00:00', 9);
INSERT INTO tracker_document VALUES (1, 'cv', 1, 'base', 'ok', '', '[]', 2, '2026-10-20 16:00:00', '2026-10-20 15:00:00',
  '2026-10-20 16:00:00', NULL, NULL);
INSERT INTO tracker_document VALUES (7, 'cv', 0, 'tailored', 'ok', '', '[]', 2, '2026-10-21 16:00:00', '2026-10-21 15:00:00',
  '2026-10-21 16:00:00', 1, 42);
INSERT INTO tracker_documentrevision VALUES (12, 'tailored', 'tailored', 1, '{d}/documents/7/rev_12.pdf',
  '2026-10-21 16:00:00.123456', 7);
INSERT INTO tracker_documentrevision VALUES (13, 'tailored v2', '', 0, '{d}/documents/7/rev_13.pdf',
  '2026-10-21 17:00:00', 7);
INSERT INTO tracker_skill VALUES (4, 'Rust', 'language', '["rustlang"]', 'expert', 1, '2026-10-20 10:00:00');
INSERT INTO tracker_positionskill VALUES (8, 1, 42, 4);
INSERT INTO tracker_profile VALUES (1, 'cv/main.tex', 'cv text', '2026-10-20 16:41:31.054523', '{{"skills": ["Rust"]}}',
  'remote', '["Remote"]', '["engineer"]', 3, '2026-10-20 17:00:00', '2026-10-22 23:01:22.290312', '[]', '[]', 'projects',
  '{{"email": "a@b.c"}}');
INSERT INTO tracker_answer VALUES (6, 'Notice period?', '1 month', '2026-10-20 10:00:00', '2026-10-20 10:00:00');
"#
    ))
    .expect("fixture rows");
}

fn run_import(data_dir: &Path, src: &Path, replace: bool) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_jobtracker"));
    cmd.arg("--data-dir").arg(data_dir).arg("import-django").arg(src);
    if replace {
        cmd.arg("--replace");
    }
    cmd.output().expect("run jobtracker")
}

fn query_one(conn: &Connection, sql: &str) -> String {
    conn.query_row(sql, [], |r| r.get::<_, String>(0)).expect(sql)
}

#[test]
fn imports_django_data_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("old/data");
    let dst = tmp.path().join("new");
    fs::create_dir_all(&src).expect("mkdir");
    build_fixture(&src);
    let src = src.canonicalize().expect("canon");

    let out = run_import(&dst, &src, false);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let report: Value = serde_json::from_slice(&out.stdout).expect("report json");
    let dst = dst.canonicalize().expect("canon");

    // Counts: source == imported for every table.
    let expected = [
        ("company", 2),
        ("scan_run", 1),
        ("position", 2),
        ("comment", 1),
        ("snapshot", 2),
        ("capture", 1),
        ("document", 2),
        ("document_revision", 2),
        ("skill", 1),
        ("position_skill", 1),
        ("profile", 1),
        ("answer", 1),
    ];
    for (table, n) in expected {
        assert_eq!(report["tables"][table]["source"], n, "{table} source");
        assert_eq!(report["tables"][table]["imported"], n, "{table} imported");
    }
    assert_eq!(report["files_copied"], 6);
    let missing = report["files_missing"].as_array().expect("missing array");
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0]
        .as_str()
        .unwrap_or_default()
        .ends_with("documents/7/rev_13.pdf"));

    let conn = Connection::open(dst.join("jobtracker.sqlite3")).expect("open target");

    // Ids preserved, foreign keys intact.
    let ids = query_one(
        &conn,
        "SELECT group_concat(id) FROM (SELECT id FROM company ORDER BY id)",
    );
    assert_eq!(ids, "3,9");
    assert_eq!(
        query_one(
            &conn,
            "SELECT p.title || '@' || c.name FROM position p JOIN company c ON c.id = p.company_id WHERE p.id = 42"
        ),
        "Rust Engineer@Acme"
    );
    assert_eq!(
        query_one(&conn, "SELECT CAST(based_on_id AS TEXT) FROM document WHERE id = 7"),
        "1"
    );

    // Datetimes converted, dates kept, JSON kept.
    assert_eq!(
        query_one(&conn, "SELECT last_seen_at FROM position WHERE id = 42"),
        "2026-10-19T17:43:53.920667Z"
    );
    assert_eq!(
        query_one(&conn, "SELECT created_at FROM company WHERE id = 9"),
        "2026-09-02T09:30:00.500000Z"
    );
    assert_eq!(
        query_one(&conn, "SELECT applied_at FROM position WHERE id = 42"),
        "2026-10-21"
    );
    assert_eq!(
        query_one(&conn, "SELECT prep_answers FROM position WHERE id = 42"),
        r#"[{"q": "Why?", "a": "Because"}]"#
    );
    let closed: Option<String> = conn
        .query_row("SELECT closed_at FROM position WHERE id = 42", [], |r| r.get(0))
        .expect("closed_at");
    assert_eq!(closed, None);

    // Paths rewritten to the new data dir and the files are there.
    let html = query_one(&conn, "SELECT html_path FROM snapshot WHERE id = 11");
    assert_eq!(html, dst.join("snapshots/20261019/acme-1.html").display().to_string());
    assert_eq!(fs::read_to_string(&html).expect("snapshot copied"), "<html>acme</html>");
    assert_eq!(query_one(&conn, "SELECT html_path FROM snapshot WHERE id = 12"), "");
    assert_eq!(
        query_one(&conn, "SELECT text_path FROM capture WHERE id = 2"),
        dst.join("snapshots/20261020/cap-1.txt").display().to_string()
    );
    let pdf = query_one(&conn, "SELECT pdf_path FROM document_revision WHERE id = 12");
    assert_eq!(pdf, dst.join("documents/7/rev_12.pdf").display().to_string());
    assert!(Path::new(&pdf).is_file());
    assert_eq!(query_one(&conn, "SELECT cv_file FROM profile"), "cv/main.tex");
    assert!(dst.join("uploads/cv/main.tex").is_file());

    // Second run without --replace refuses; with --replace it re-imports the same data.
    let out = run_import(&dst, &src, false);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--replace"));

    fs::write(dst.join("snapshots/stale.txt"), "old").expect("stale file");
    let out = run_import(&dst, &src, true);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let report: Value = serde_json::from_slice(&out.stdout).expect("report json");
    assert_eq!(report["tables"]["position"]["imported"], 2);
    assert!(!dst.join("snapshots/stale.txt").exists(), "replace wipes copied files");
    assert_eq!(query_one(&conn, "SELECT CAST(COUNT(*) AS TEXT) FROM position"), "2");
}

#[test]
fn rejects_invalid_json_without_writing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("data");
    let dst = tmp.path().join("new");
    fs::create_dir_all(&src).expect("mkdir");
    let conn = Connection::open(src.join("db.sqlite3")).expect("open");
    // Same tables, but without the JSON_VALID check so a broken value can get in.
    conn.execute_batch(&DJANGO_SCHEMA.replace("JSON_VALID", "1 OR JSON_VALID"))
        .expect("schema");
    conn.execute_batch(
        "INSERT INTO tracker_company VALUES (1, 'A', '', '', 'ok', '', '', NULL, NULL, '', '2026-01-01 00:00:00');
         INSERT INTO tracker_scanrun VALUES (1, '2026-01-01 00:00:00', NULL, '{broken');",
    )
    .expect("rows");
    drop(conn);

    let out = run_import(&dst, &src, false);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid JSON"));
    let target = Connection::open(dst.join("jobtracker.sqlite3")).expect("open target");
    assert_eq!(query_one(&target, "SELECT CAST(COUNT(*) AS TEXT) FROM company"), "0");
}
