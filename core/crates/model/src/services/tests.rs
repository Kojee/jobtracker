use super::*;
use crate::companies::NewCompany;
use crate::documents::NewDocument;
use crate::positions::{NewPosition, PositionPatch};
use crate::profile::ProfilePatch;
use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use types::domain::{Position, QuestionAnswer, SnapshotStatus};
use types::mcp::MatchScore;

fn setup() -> (Db, Id) {
    let db = Db::open_in_memory().unwrap();
    let c = companies::create(
        &db,
        &NewCompany {
            name: "Acme".into(),
            careers_url: "https://jobs.ashbyhq.com/acme".into(),
            ..Default::default()
        },
    )
    .unwrap();
    (db, c.id)
}

fn job(title: &str, url: &str) -> Job {
    Job {
        title: title.into(),
        url: url.into(),
        ..Default::default()
    }
}

fn all_positions(db: &Db, company_id: Id) -> Vec<Position> {
    let mut v: Vec<Position> = positions::list(
        db,
        &positions::PositionFilter {
            company_id: Some(company_id),
            ..Default::default()
        },
    )
    .unwrap()
    .into_iter()
    .map(|i| i.position)
    .collect();
    v.sort_by_key(|p| p.id);
    v
}

fn set_filters(db: &Db, keywords: &[&str], locations: &[&str]) {
    profile::update(
        db,
        &ProfilePatch {
            filter_keywords: Some(keywords.iter().map(|s| s.to_string()).collect()),
            filter_locations: Some(locations.iter().map(|s| s.to_string()).collect()),
            ..Default::default()
        },
    )
    .unwrap();
}

// ------------------------------------------------------------------------------------- upsert

#[test]
fn dedups_by_normalised_url_and_fills_empty_fields() {
    let (db, cid) = setup();
    let first = upsert_jobs(
        &db,
        cid,
        &[job("Backend Engineer", "https://jobs.ashbyhq.com/acme/123/")],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    assert_eq!((first.found, first.new, first.updated), (1, 1, 0));
    let again = upsert_jobs(
        &db,
        cid,
        &[Job {
            location: "Remote".into(),
            description: "Longer description".into(),
            salary: "€80k".into(),
            external_id: "123".into(),
            ..job(
                "Backend Engineer (renamed)",
                "HTTPS://Jobs.AshbyHQ.com/acme/123?utm_source=x#apply",
            )
        }],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    assert_eq!((again.new, again.updated), (0, 1));
    let ps = all_positions(&db, cid);
    assert_eq!(ps.len(), 1);
    let p = &ps[0];
    assert_eq!(p.title, "Backend Engineer", "title is never overwritten");
    assert_eq!(
        (p.location.as_str(), p.salary.as_str(), p.external_id.as_str()),
        ("Remote", "€80k", "123")
    );
    assert_eq!(p.description, "Longer description");

    // Shorter description and different location: stored values kept.
    upsert_jobs(
        &db,
        cid,
        &[Job {
            location: "Berlin".into(),
            description: "short".into(),
            ..job("Backend Engineer", "https://jobs.ashbyhq.com/acme/123")
        }],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    let p = &all_positions(&db, cid)[0];
    assert_eq!(
        (p.location.as_str(), p.description.as_str()),
        ("Remote", "Longer description")
    );
}

#[test]
fn jobs_without_url_dedup_on_title_and_blank_titles_are_skipped() {
    let (db, cid) = setup();
    let counts = upsert_jobs(
        &db,
        cid,
        &[job("Designer", ""), job("Designer", ""), job("  ", "https://x.test/1")],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    assert_eq!((counts.found, counts.kept, counts.new, counts.updated), (3, 3, 1, 1));
    // A URL-less job does not match a position that has a URL, even with the same title.
    upsert_jobs(
        &db,
        cid,
        &[job("Backend", "https://x.test/2")],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    let c = upsert_jobs(&db, cid, &[job("Backend", "")], Source::Scan, false, false).unwrap();
    assert_eq!(c.new, 1);
    assert_eq!(all_positions(&db, cid).len(), 3);
}

#[test]
fn dedup_is_per_company() {
    let (db, cid) = setup();
    let other = companies::create(
        &db,
        &NewCompany {
            name: "Other".into(),
            ..Default::default()
        },
    )
    .unwrap();
    upsert_jobs(&db, cid, &[job("Role", "https://x.test/1")], Source::Scan, false, false).unwrap();
    let c = upsert_jobs(
        &db,
        other.id,
        &[job("Role", "https://x.test/1")],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    assert_eq!(c.new, 1);
}

#[test]
fn complete_listing_closes_missing_and_reopens_returning() {
    let (db, cid) = setup();
    upsert_jobs(
        &db,
        cid,
        &[
            job("A", "https://x.test/a"),
            job("B", "https://x.test/b"),
            job("NoUrl", ""),
        ],
        Source::Scan,
        true,
        false,
    )
    .unwrap();
    // A manual position with a URL is never closed by scans.
    positions::create(
        &db,
        &NewPosition {
            company_id: cid,
            title: "Manual".into(),
            url: "https://x.test/m".into(),
            ..Default::default()
        },
    )
    .unwrap();
    // Incomplete listing: nothing closes.
    let c = upsert_jobs(&db, cid, &[job("A", "https://x.test/a")], Source::Scan, false, false).unwrap();
    assert_eq!(c.closed, 0);
    let c = upsert_jobs(&db, cid, &[job("A", "https://x.test/a/")], Source::Scan, true, false).unwrap();
    assert_eq!(c.closed, 1);
    let open = |db: &Db| -> Vec<(String, bool)> {
        all_positions(db, cid)
            .into_iter()
            .map(|p| (p.title, p.is_open))
            .collect()
    };
    assert_eq!(
        open(&db),
        [
            ("A".into(), true),
            ("B".into(), false),
            ("NoUrl".into(), true),
            ("Manual".into(), true)
        ]
    );
    let b = all_positions(&db, cid).into_iter().find(|p| p.title == "B").unwrap();
    assert!(b.closed_at.is_some());
    let c = upsert_jobs(&db, cid, &[job("B", "https://x.test/b")], Source::Scan, false, false).unwrap();
    assert_eq!((c.updated, c.closed), (1, 0));
    let b = all_positions(&db, cid).into_iter().find(|p| p.title == "B").unwrap();
    assert!(b.is_open && b.closed_at.is_none());
}

// "filters applied on scan only": scanned listings are filtered, captures (apply_filters=false) are not.
#[test]
fn filters_apply_to_scans_only() {
    let (db, cid) = setup();
    set_filters(&db, &["engineer"], &["italy", "remote"]);
    let jobs = [
        Job {
            location: "Milan, Italy".into(),
            ..job("Software Engineer", "https://x.test/1")
        },
        Job {
            location: "Austin, TX".into(),
            ..job("Software Engineer", "https://x.test/2")
        },
        job("Product Designer", "https://x.test/3"),
    ];
    let scan = upsert_jobs(&db, cid, &jobs, Source::Scan, false, true).unwrap();
    assert_eq!((scan.found, scan.kept, scan.filtered_out, scan.new), (3, 1, 2, 1));
    let capture = upsert_jobs(&db, cid, &jobs, Source::Extension, false, false).unwrap();
    assert_eq!((capture.filtered_out, capture.new, capture.updated), (0, 2, 1));
    let sources: Vec<Source> = all_positions(&db, cid).into_iter().map(|p| p.source).collect();
    assert_eq!(sources, [Source::Scan, Source::Extension, Source::Extension]);
}

#[test]
fn filtered_out_jobs_count_as_missing_on_complete_listings() {
    let (db, cid) = setup();
    upsert_jobs(
        &db,
        cid,
        &[job("Product Designer", "https://x.test/3")],
        Source::Scan,
        true,
        true,
    )
    .unwrap();
    set_filters(&db, &["engineer"], &[]);
    let c = upsert_jobs(
        &db,
        cid,
        &[job("Product Designer", "https://x.test/3")],
        Source::Scan,
        true,
        true,
    )
    .unwrap();
    assert_eq!((c.filtered_out, c.closed), (1, 1));
}

// PriorityTests.test_scan_stores_the_ats_publication_date
#[test]
fn scan_stores_the_ats_publication_date() {
    let (db, cid) = setup();
    let posted = DateTime::parse_from_rfc3339("2026-10-20T08:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    upsert_jobs(
        &db,
        cid,
        &[Job {
            posted_at: Some(posted),
            ..job("Role", "https://x.test/1")
        }],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    let p = &all_positions(&db, cid)[0];
    assert_eq!(
        p.posted_at.map(|d| d.date_naive()),
        NaiveDate::from_ymd_opt(2026, 10, 20)
    );
    // A later scan without a date keeps it; with a date refreshes it.
    upsert_jobs(&db, cid, &[job("Role", "https://x.test/1")], Source::Scan, false, false).unwrap();
    assert_eq!(all_positions(&db, cid)[0].posted_at, Some(posted));
    let newer = posted + Duration::days(2);
    upsert_jobs(
        &db,
        cid,
        &[Job {
            posted_at: Some(newer),
            ..job("Role", "https://x.test/1")
        }],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    assert_eq!(all_positions(&db, cid)[0].posted_at, Some(newer));
}

#[test]
fn upsert_on_unknown_company_is_not_found() {
    let db = Db::open_in_memory().unwrap();
    let r = upsert_jobs(&db, 42, &[job("x", "")], Source::Scan, false, false);
    assert!(matches!(r, Err(types::Error::NotFound(_))));
}

// ----------------------------------------------------------------------------- stats, stale

#[test]
fn stats_counts_and_stale_scores() {
    let (db, cid) = setup();
    companies::create(
        &db,
        &NewCompany {
            name: "No URL".into(),
            ..Default::default()
        },
    )
    .unwrap();
    upsert_jobs(
        &db,
        cid,
        &[
            Job {
                description: "Rust".into(),
                ..job("A", "https://x.test/a")
            },
            job("B", "https://x.test/b"),
        ],
        Source::Scan,
        false,
        false,
    )
    .unwrap();
    let ps = all_positions(&db, cid);
    positions::apply_matches(
        &db,
        &[MatchScore {
            id: ps[0].id,
            score: 80,
            rationale: String::new(),
        }],
    )
    .unwrap();
    let s = stats(&db).unwrap();
    assert_eq!((s.companies, s.companies_untested, s.companies_missing_url), (2, 1, 1));
    assert_eq!((s.positions_open, s.positions_new, s.positions_unscored), (2, 2, 1));
    assert_eq!((s.positions_skills_pending, s.positions_stale_score), (1, 0));
    assert_eq!(s.by_status.get("new"), Some(&json!(2)));
    assert!(s.last_scan.is_none());

    profile::update(
        &db,
        &ProfilePatch {
            preferences: Some("remote only".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(stats(&db).unwrap().positions_stale_score, 1);
    let sel = select_match_positions(&db, false, &[], 40).unwrap();
    assert_eq!(sel.positions.len(), 2, "unscored and stale are both re-exported");

    positions::mark_prepared(&db, ps[0].id, None, None).unwrap();
    scans::create_run(&db).unwrap();
    let s = stats(&db).unwrap();
    assert_eq!((s.positions_ready, s.positions_ready_closed), (1, 0));
    assert!(s.last_scan.is_some());
    let _ = SnapshotStatus::NeedsReview;
}

#[test]
fn match_and_skill_selection_with_remaining_counts() {
    let (db, cid) = setup();
    let jobs: Vec<Job> = (0..5)
        .map(|i| Job {
            description: if i == 4 { String::new() } else { "desc".into() },
            ..job(&format!("R{i}"), &format!("https://x.test/{i}"))
        })
        .collect();
    upsert_jobs(&db, cid, &jobs, Source::Scan, false, false).unwrap();
    let ps = all_positions(&db, cid);
    positions::update(
        &db,
        ps[0].id,
        &PositionPatch {
            status: Some(PositionStatus::NotInterested),
            ..Default::default()
        },
    )
    .unwrap();
    let sel = select_match_positions(&db, false, &[], 2).unwrap();
    assert_eq!((sel.positions.len(), sel.remaining_after_this_batch), (2, 2));
    assert_eq!(select_match_positions(&db, true, &[], 40).unwrap().positions.len(), 5);
    let only = select_match_positions(&db, false, &[ps[0].id], 40).unwrap();
    assert_eq!(only.positions.len(), 1);

    let sel = select_skill_positions(&db, false, false, &[], None, 40).unwrap();
    assert_eq!(sel.positions.len(), 4, "no description, no extraction");
    positions::apply_matches(
        &db,
        &[MatchScore {
            id: ps[1].id,
            score: 60,
            rationale: String::new(),
        }],
    )
    .unwrap();
    let sel = select_skill_positions(&db, false, false, &[], Some(50), 40).unwrap();
    assert_eq!(
        sel.positions.iter().map(|p| p.position.id).collect::<Vec<_>>(),
        [ps[1].id]
    );
}

// ---------------------------------------------------------------------------- applications

// ApplicationsTests.test_lists_positions_with_application_date_in_order + rejections without date
#[test]
fn applications_in_order_with_undated_last() {
    let (db, cid) = setup();
    let d = |day| NaiveDate::from_ymd_opt(2026, 10, day);
    let mk = |title: &str, status, applied_at, rejected_at| {
        positions::create(
            &db,
            &NewPosition {
                company_id: cid,
                title: title.into(),
                status: Some(status),
                applied_at,
                rejected_at,
                ..Default::default()
            },
        )
        .unwrap()
    };
    mk("Later", PositionStatus::Rejected, d(2), None);
    mk("Earlier", PositionStatus::Applied, d(1), None);
    mk("Undated", PositionStatus::Rejected, None, d(3));
    mk("Not applied", PositionStatus::New, None, None);
    let rows = applications(&db).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
        ["Earlier", "Later", "Undated"]
    );
    assert_eq!(rows[0].applied_at, d(1));
    assert_eq!(rows[0].company_name, "Acme");
}

// ------------------------------------------------------------------------ find_position_by_url

// AutofillTests.test_finds_the_position_from_its_application_form
#[test]
fn finds_the_position_from_its_application_form() {
    let (db, cid) = setup();
    let lever = positions::create(
        &db,
        &NewPosition {
            company_id: cid,
            title: "Backend".into(),
            url: "https://jobs.lever.co/acme/1234-abcd".into(),
            external_id: "1234-abcd".into(),
            prep_answers: vec![QuestionAnswer {
                question: "Why Acme?".into(),
                answer: "Because.".into(),
            }],
            ..Default::default()
        },
    )
    .unwrap();
    let gh = positions::create(
        &db,
        &NewPosition {
            company_id: cid,
            title: "Data".into(),
            url: "https://job-boards.greenhouse.io/acme/jobs/98765432".into(),
            external_id: "98765432".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let find = |u: &str| find_position_by_url(&db, u).unwrap().map(|i| i.position.id);
    assert_eq!(
        find("https://jobs.lever.co/acme/1234-abcd/apply?lever-source=x"),
        Some(lever.id)
    );
    assert_eq!(find("https://acme.com/careers/job?gh_jid=98765432"), Some(gh.id));
    assert_eq!(
        find("https://job-boards.greenhouse.io/embed/job_app/98765432"),
        Some(gh.id)
    );
    assert_eq!(find("https://example.com/jobs/1"), None);
    assert_eq!(find(""), None);

    // The external-id-in-path fallback skips applied positions that were never prepared.
    positions::update(
        &db,
        gh.id,
        &PositionPatch {
            status: Some(PositionStatus::Applied),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(find("https://job-boards.greenhouse.io/embed/job_app/98765432"), None);
    // ...but an exact URL match still works.
    assert_eq!(
        find("https://job-boards.greenhouse.io/acme/jobs/98765432/"),
        Some(gh.id)
    );
}

#[test]
fn prepared_position_wins_on_duplicate_urls() {
    let (db, cid) = setup();
    let other = companies::create(
        &db,
        &NewCompany {
            name: "Other".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let url = "https://jobs.lever.co/acme/1";
    let a = positions::create(
        &db,
        &NewPosition {
            company_id: cid,
            title: "A".into(),
            url: url.into(),
            ..Default::default()
        },
    )
    .unwrap();
    positions::create(
        &db,
        &NewPosition {
            company_id: other.id,
            title: "B".into(),
            url: url.into(),
            ..Default::default()
        },
    )
    .unwrap();
    positions::mark_prepared(&db, a.id, None, None).unwrap();
    assert_eq!(
        find_position_by_url(&db, url).unwrap().map(|i| i.position.id),
        Some(a.id)
    );
}

// ----------------------------------------------------------------------- contact and autofill

#[test]
fn application_fields_fall_back_to_profile_and_base_cv() {
    let (db, _) = setup();
    profile::update(
        &db,
        &ProfilePatch {
            application_fields: Some(json!({"first_name": "Ada", "last_name": "Lovelace", "email": "ada@example.com"})),
            ..Default::default()
        },
    )
    .unwrap();
    let f = application_fields(&db).unwrap();
    assert_eq!(f["full_name"], "Ada Lovelace");
    assert_eq!(f["email"], "ada@example.com");
    assert_eq!(f["phone"], "");
    assert_eq!(f.len(), APPLICATION_FIELDS.len() + 1);

    profile::update(
        &db,
        &ProfilePatch {
            application_fields: Some(json!({})),
            data: Some(json!({"name": "Marco Filippo Zzi", "location": "Bologna"})),
            ..Default::default()
        },
    )
    .unwrap();
    documents::create(
        &db,
        &NewDocument {
            kind: DocumentKind::Cv,
            position_id: None,
            is_base: true,
            based_on_id: None,
            source: "\\href{mailto:me@example.org}{me@example.org}".into(),
        },
    )
    .unwrap();
    let (name, contact) = candidate_contact(&db).unwrap();
    assert_eq!(
        (name.as_str(), contact.as_str()),
        ("Marco Filippo Zzi", "me@example.org | Bologna")
    );
    let f = application_fields(&db).unwrap();
    assert_eq!(
        (f["first_name"].as_str(), f["last_name"].as_str()),
        (Some("Marco"), Some("Filippo Zzi"))
    );
    assert_eq!(f["email"], "me@example.org");
    assert_eq!(f["full_name"], "Marco Filippo Zzi");
}

// ---------------------------------------------------------------------------- tailor / prep

#[test]
fn tailor_context_and_prep_selection() {
    let (db, cid) = setup();
    profile::apply_extracted(&db, json!({"name": "Ada"})).unwrap();
    let now = Utc::now();
    let mk = |title: &str, score: i32, days: i64, desc: &str| {
        positions::create(
            &db,
            &NewPosition {
                company_id: cid,
                title: title.into(),
                match_score: Some(score),
                posted_at: Some(now - Duration::days(days)),
                description: desc.into(),
                url: format!("https://x.test/{title}"),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let fresh = mk("Fresh", 72, 1, "d");
    let old = mk("Old", 78, 30, "d");
    mk("Low", 50, 1, "d");
    mk("Empty", 90, 1, "");
    let picked = select_prep_positions(&db, 8, 70).unwrap();
    assert_eq!(
        picked
            .iter()
            .map(|p| (p.position.title.as_str(), p.priority))
            .collect::<Vec<_>>(),
        [("Fresh", 82), ("Old", 68)]
    );
    positions::mark_prepared(&db, fresh.id, None, None).unwrap();
    assert_eq!(select_prep_positions(&db, 8, 70).unwrap().len(), 1);
    assert_eq!(prep_positions_by_ids(&db, &[fresh.id, old.id]).unwrap().len(), 2);

    comments::create(&db, old.id, "ask about on-call").unwrap();
    let ctx = tailor_context(&db, old.id).unwrap();
    assert_eq!(ctx.position.company, "Acme");
    assert_eq!(ctx.comments, ["ask about on-call"]);
    assert_eq!(ctx.profile, json!({"name": "Ada"}));
    assert!(!ctx.tailored_cv.exists);
    let doc = documents::create(
        &db,
        &NewDocument {
            kind: DocumentKind::Cv,
            position_id: Some(old.id),
            is_base: false,
            based_on_id: None,
            source: "x".into(),
        },
    )
    .unwrap();
    let rev = documents::add_revision(&db, doc.id, "x", "created", false).unwrap();
    assert!(!cv_sent(&db, old.id).unwrap());
    documents::mark_sent(&db, rev.id, "/tmp/rev.pdf").unwrap();
    let ctx = tailor_context(&db, old.id).unwrap();
    assert_eq!(
        (
            ctx.tailored_cv.exists,
            ctx.tailored_cv.document_id,
            ctx.tailored_cv.revisions,
            ctx.tailored_cv.sent
        ),
        (true, Some(doc.id), 1, true)
    );
    assert!(cv_sent(&db, old.id).unwrap());
    let v = serde_json::to_value(&ctx).unwrap();
    assert!(v.get("match").is_some());
}

#[test]
fn style_examples_prefer_sent_letters_longer_than_300_chars() {
    let (db, cid) = setup();
    let letter = |title: &str, body: String, sent: bool| {
        let p = positions::create(
            &db,
            &NewPosition {
                company_id: cid,
                title: title.into(),
                ..Default::default()
            },
        )
        .unwrap();
        let d = documents::create(
            &db,
            &NewDocument {
                kind: DocumentKind::CoverLetter,
                position_id: Some(p.id),
                is_base: false,
                based_on_id: None,
                source: body.clone(),
            },
        )
        .unwrap();
        let r = documents::add_revision(&db, d.id, &body, "save", false).unwrap();
        if sent {
            documents::mark_sent(&db, r.id, "/tmp/x.pdf").unwrap();
        }
    };
    letter("Sent", "s".repeat(400), true);
    letter("Draft", "d".repeat(400), false);
    letter("Short", "short".into(), false);
    letter("Padded", format!("   {}   ", "p".repeat(299)), false);
    let ex = style_examples(&db, 3).unwrap();
    assert_eq!(
        ex.iter().map(|e| (e.title.as_str(), e.sent)).collect::<Vec<_>>(),
        [("Sent", true), ("Draft", false)]
    );
    assert_eq!(ex[0].company, "Acme");
    assert_eq!(style_examples(&db, 1).unwrap().len(), 1);
}
