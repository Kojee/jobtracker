//! `jobtracker seed-demo` against a temp data folder, through the built binary.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Output};

use types::domain::{PositionStatus, SkillLevel, SnapshotStatus};

const TODAY: &str = "2026-03-15";

fn seed(dir: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jobtracker"))
        .arg("--data-dir")
        .arg(dir)
        .args(["seed-demo", "--today", TODAY])
        .args(extra)
        .output()
        .unwrap()
}

fn json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "seed-demo failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("seed-demo prints JSON")
}

#[test]
fn seeds_a_fresh_folder_with_every_page_filled() {
    let dir = tempfile::tempdir().unwrap();
    let summary = json(&seed(dir.path(), &[]));
    assert_eq!(summary["today"], TODAY);
    let t = &summary["tables"];
    assert_eq!(t["company"], 12, "{summary}");
    assert_eq!(t["position"], 40, "{summary}");
    assert_eq!(t["answer"], 5, "{summary}");
    assert_eq!(t["skill"], 23, "{summary}");
    assert_eq!(t["scan_run"], 3, "{summary}");
    assert_eq!(t["snapshot"], 25, "{summary}");
    assert_eq!(t["capture"], 3, "{summary}");
    // Base CV + a tailored CV and a cover letter for each of the 5 prepared positions.
    assert_eq!(t["document"], 11, "{summary}");
    assert!(t["comment"].as_i64().unwrap() >= 5, "{summary}");
    assert!(t["position_skill"].as_i64().unwrap() >= 60, "{summary}");

    let db = model::Db::open(dir.path().join("jobtracker.sqlite3")).unwrap();
    let all = model::positions::list(&db, &Default::default()).unwrap();
    assert_eq!(all.len(), 40);
    let statuses: HashSet<PositionStatus> = all.iter().map(|p| p.position.status).collect();
    for s in PositionStatus::ALL {
        assert!(statuses.contains(s), "no position with status {s}");
    }
    assert!(all.iter().any(|p| !p.position.is_open));
    assert!(all.iter().any(|p| p.position.match_score.is_none()));
    assert!(all.iter().any(|p| p.position.posted_at.is_some()));

    let apps = model::services::applications(&db).unwrap();
    assert!(apps.len() >= 14, "{} applications", apps.len());
    assert!(apps.iter().filter(|a| a.interviewed_at.is_some()).count() >= 3);
    assert!(apps.iter().filter(|a| a.rejected_at.is_some()).count() >= 3);
    let today = chrono::NaiveDate::parse_from_str(TODAY, "%Y-%m-%d").unwrap();
    for a in &apps {
        let applied = a.applied_at.unwrap();
        assert!(
            applied <= today && applied >= today - chrono::Duration::weeks(10),
            "{a:?}"
        );
    }

    let queue = model::positions::ready_queue(&db).unwrap();
    assert!(queue.len() >= 3, "apply queue: {}", queue.len());
    assert!(
        queue.iter().any(|p| !p.position.is_open),
        "a prepared position whose posting closed"
    );
    for p in &queue {
        assert!(!p.position.prep_note.is_empty());
        assert!(!p.position.prep_answers.is_empty());
        assert_eq!(model::documents::for_position(&db, p.position.id).unwrap().len(), 2);
    }

    let stats = model::services::stats(&db).unwrap();
    assert!(!stats.profile_needs_extraction);
    assert!(stats.positions_stale_score >= 1, "{stats:?}");
    assert!(stats.positions_unscored >= 1, "{stats:?}");
    assert_eq!(stats.captures_pending, 2);
    assert_eq!(stats.snapshots_needing_review, 1);
    assert!(stats.companies_missing_url >= 1);
    assert!(stats.companies_unscrapable >= 1);
    let last = stats.last_scan.unwrap();
    assert_eq!(last.started_at.date_naive(), today);

    let profile = model::profile::get(&db).unwrap();
    assert!(!profile.needs_extraction());
    assert_eq!(profile.data["name"], "Alex Example");
    assert!(!profile.preferences.is_empty() && !profile.projects.is_empty());
    assert!(!profile.filter_locations.is_empty() && !profile.filter_exclude_locations.is_empty());
    assert!(!profile.filter_keywords.is_empty() && !profile.filter_exclude_keywords.is_empty());
    assert_eq!(profile.application_fields["email"], "alex@example.com");

    let base = model::documents::base_cv(&db).unwrap().unwrap();
    assert!(base.source.contains("\\documentclass[11pt,a4paper]{article}"));
    assert_eq!(base.source, profile.cv_text);
    let mut most_revisions = 0;
    let mut sent = 0;
    for p in &all {
        for doc in model::documents::for_position(&db, p.position.id).unwrap() {
            let (n, s) = model::documents::revision_counts(&db, doc.id).unwrap();
            most_revisions = most_revisions.max(n);
            sent += s;
        }
    }
    assert!(most_revisions >= 3);
    assert!(model::documents::list_revisions(&db, base.id).unwrap().len() >= 3);
    assert!(sent >= 1, "a revision marked as sent");

    let snapshots = model::scans::list_snapshots(&db, None, None).unwrap();
    let snap_statuses: HashSet<SnapshotStatus> = snapshots.iter().map(|s| s.snapshot.status).collect();
    for s in SnapshotStatus::ALL {
        assert!(snap_statuses.contains(s), "no snapshot with status {s}");
    }
    for s in &snapshots {
        if !s.snapshot.text_path.is_empty() {
            assert!(Path::new(&s.snapshot.text_path).is_file(), "{}", s.snapshot.text_path);
        }
    }
    assert!(snapshots
        .iter()
        .any(|s| s.snapshot.status == SnapshotStatus::Error && !s.snapshot.error.is_empty()));

    let skills = model::skills::list(&db).unwrap();
    let levels: HashSet<SkillLevel> = skills.iter().map(|s| s.level).collect();
    for l in SkillLevel::ALL {
        assert!(levels.contains(l), "no skill at level {l}");
    }
    assert!(skills.iter().any(|s| s.level_set_by_user));
    assert!(skills.iter().any(|s| !s.aliases.is_empty()));

    // Timestamps follow CONTRACTS rule 7 (microseconds, literal Z).
    let seen: String = db
        .with(|c| c.query_row("SELECT first_seen_at FROM position LIMIT 1", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(seen.len(), "2026-03-15T08:00:00.000000Z".len(), "{seen}");
    assert!(seen.ends_with('Z'));
}

#[test]
fn refuses_a_used_folder_unless_forced() {
    let dir = tempfile::tempdir().unwrap();
    json(&seed(dir.path(), &[]));
    let again = seed(dir.path(), &[]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("--force"));

    let forced = json(&seed(dir.path(), &["--force"]));
    assert_eq!(forced["tables"]["company"], 12, "existing companies are reused");
    // The captured posting's URL is already known: `apply_capture` updates it instead of adding a 40th.
    assert_eq!(forced["tables"]["position"], 79, "{forced}");
}
