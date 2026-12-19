use super::*;

/// A core over a fresh temp dir. Compiles are pointed at a missing Tectonic binary so tests stay offline and
/// fast; documents then end up with status `error` ("tectonic is not installed").
fn open_core() -> (tempfile::TempDir, Arc<Core>) {
    std::env::set_var("JOBTRACKER_TECTONIC", "/nonexistent/tectonic");
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path().to_string_lossy().into_owned()).unwrap();
    (dir, core)
}

fn company_and_position(core: &Core) -> (CompanyRow, PositionDetail) {
    let c = core
        .create_company("Acme".into(), "https://jobs.acme.test".into(), String::new())
        .unwrap();
    let p = core
        .create_position(
            c.id,
            "Rust Engineer".into(),
            "https://jobs.acme.test/1".into(),
            "Remote".into(),
        )
        .unwrap();
    (c, p)
}

#[test]
fn companies_crud_with_counts() {
    let (_d, core) = open_core();
    let (c, _) = company_and_position(&core);
    assert_eq!(c.open_positions, 0);
    let listed = core.list_companies().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].open_positions, 1);
    let u = core
        .update_company(c.id, None, None, None, Some("paused".into()), Some("n".into()))
        .unwrap();
    assert_eq!((u.scrape_status.as_str(), u.notes.as_str()), ("paused", "n"));
    assert!(matches!(
        core.update_company(c.id, None, None, None, Some("bogus".into()), None),
        Err(CoreError::Invalid(_))
    ));
    core.mark_company_checked(c.id).unwrap();
    let dup = core.create_company("acme".into(), String::new(), String::new());
    assert!(matches!(dup, Err(CoreError::Invalid(m)) if m.contains("already exists")));
    core.delete_company(c.id).unwrap();
    assert!(matches!(core.delete_company(c.id), Err(CoreError::NotFound(_))));
    // Adding it again restores it.
    let back = core
        .create_company("Acme".into(), String::new(), String::new())
        .unwrap();
    assert_eq!(back.id, c.id);
}

#[test]
fn positions_list_filter_and_update_stamp_applied_date() {
    let (_d, core) = open_core();
    let (c, p) = company_and_position(&core);
    core.create_position(c.id, "Python Dev".into(), String::new(), "Milan".into())
        .unwrap();

    let all = core.list_positions(PositionFilter::default()).unwrap();
    assert_eq!(all.len(), 2);
    let rust = core
        .list_positions(PositionFilter {
            search: Some("rust".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(rust.len(), 1);
    assert_eq!(rust[0].company_name, "Acme");
    assert_eq!(rust[0].source, "manual");
    let page = PositionFilter {
        sort: Some("title".into()),
        limit: Some(1),
        ..Default::default()
    };
    assert_eq!(core.list_positions(page.clone()).unwrap()[0].title, "Python Dev");
    assert_eq!(core.count_positions(page).unwrap(), 2);
    assert!(matches!(
        core.list_positions(PositionFilter {
            sort: Some("nope".into()),
            ..Default::default()
        }),
        Err(CoreError::Invalid(_))
    ));

    // A cover letter exists: going to applied snapshots it as a sent revision.
    let letter = core.create_position_document(p.row.id, "cover_letter".into()).unwrap();
    let updated = core
        .update_position(
            p.row.id,
            PositionPatch {
                status: Some("applied".into()),
                notes: Some("sent via site".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.row.status, "applied");
    assert_eq!(updated.notes, "sent via site");
    let today = chrono::Local::now().date_naive().format("%Y-%m-%d").to_string();
    assert_eq!(updated.row.applied_at.as_deref(), Some(today.as_str()));
    let revs = core.list_revisions(letter.id).unwrap();
    assert!(revs.iter().any(|r| r.sent && r.note == "sent with application"));

    let filtered = core
        .list_positions(PositionFilter {
            status: Some("applied".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(core.applications().unwrap().len(), 1);

    // Explicit date, then cleared with "".
    let d = core
        .update_position(
            p.row.id,
            PositionPatch {
                applied_at: Some("2026-01-02".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(d.row.applied_at.as_deref(), Some("2026-01-02"));
    let d = core
        .update_position(
            p.row.id,
            PositionPatch {
                applied_at: Some(String::new()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(d.row.applied_at, None);

    let comment = core.add_comment(p.row.id, "called back".into()).unwrap();
    assert_eq!(core.get_position(p.row.id).unwrap().comments.len(), 1);
    core.delete_comment(comment.id).unwrap();
    assert!(core.apply_queue().unwrap().is_empty());
    core.delete_position(p.row.id).unwrap();
    assert!(matches!(core.get_position(p.row.id), Err(CoreError::NotFound(_))));
    assert!(core.applications().unwrap().is_empty());

    // Hidden, not gone: adding the same posting again restores it with its sent documents.
    let again = core
        .create_position(p.row.company_id, p.row.title.clone(), p.row.url.clone(), String::new())
        .unwrap();
    assert_eq!(again.row.id, p.row.id);
    assert_eq!(again.row.status, "applied");
    assert!(core.list_revisions(letter.id).unwrap().iter().any(|r| r.sent));
}

#[test]
fn profile_patch_bumps_version_and_keeps_application_fields() {
    let (_d, core) = open_core();
    let p0 = core.profile().unwrap();
    assert_eq!(p0.version, 0);
    assert_eq!(p0.application_fields_json, "{}");
    let p1 = core
        .update_profile(ProfilePatch {
            preferences: Some("Remote, Milan".into()),
            filter_keywords: Some(vec!["rust".into()]),
            application_fields_json: Some(r#"{"email":"a@b.c"}"#.into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(p1.version, 1);
    assert_eq!(p1.filter_keywords, ["rust"]);
    let fields: serde_json::Value = serde_json::from_str(&p1.application_fields_json).unwrap();
    assert_eq!(fields["email"], "a@b.c");
    // Filters alone do not bump the version.
    let p2 = core
        .update_profile(ProfilePatch {
            filter_locations: Some(vec!["Italy".into()]),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(p2.version, 1);
    assert!(matches!(
        core.update_profile(ProfilePatch {
            application_fields_json: Some("not json".into()),
            ..Default::default()
        }),
        Err(CoreError::Invalid(_))
    ));
}

#[test]
fn upload_tex_cv_creates_base_document() {
    let (dir, core) = open_core();
    let src = dir.path().join("incoming");
    std::fs::create_dir_all(&src).unwrap();
    let file = src.join("cv.tex");
    std::fs::write(&file, "\\documentclass{article}\\begin{document}Jane\\end{document}\n").unwrap();
    let p = core.upload_cv(file.to_string_lossy().into_owned()).unwrap();
    assert_eq!(p.cv_file, "cv/cv.tex");
    assert!(p.cv_text.contains("Jane"));
    assert!(p.needs_extraction);
    assert!(dir.path().join("uploads/cv/cv.tex").is_file());
    let base = core.base_cv().unwrap().unwrap();
    assert!(base.is_base);
    assert!(base.source.contains("Jane"));
    // Re-uploading the stored copy itself must not truncate it.
    let stored = dir.path().join("uploads/cv/cv.tex");
    let p = core.upload_cv(stored.to_string_lossy().into_owned()).unwrap();
    assert!(p.cv_text.contains("Jane"));
    assert!(matches!(
        core.upload_cv("/nonexistent/cv.pdf".into()),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn answers_crud() {
    let (_d, core) = open_core();
    let a = core
        .save_answer(None, "Notice period?".into(), "1 month".into())
        .unwrap();
    let b = core
        .save_answer(Some(a.id), "Notice period?".into(), "2 weeks".into())
        .unwrap();
    assert_eq!((b.id, b.answer.as_str()), (a.id, "2 weeks"));
    assert_eq!(core.list_answers().unwrap().len(), 1);
    assert!(matches!(
        core.save_answer(None, String::new(), "x".into()),
        Err(CoreError::Invalid(_))
    ));
    core.delete_answer(a.id).unwrap();
    assert!(core.list_answers().unwrap().is_empty());
}

#[test]
fn documents_create_save_revisions_restore() {
    let (_d, core) = open_core();
    let (_, p) = company_and_position(&core);
    let cv = core.create_position_document(p.row.id, "cv".into()).unwrap();
    assert_eq!(cv.kind, "cv");
    assert_eq!(cv.position_id, Some(p.row.id));
    // Without Tectonic the compile fails gracefully.
    assert!(matches!(cv.status.as_str(), "error" | "never"), "{}", cv.status);
    assert_eq!(cv.pdf_path, None);
    // Same document on a second call.
    assert_eq!(core.create_position_document(p.row.id, "cv".into()).unwrap().id, cv.id);
    assert!(matches!(
        core.create_position_document(p.row.id, "memo".into()),
        Err(CoreError::Invalid(_))
    ));

    let saved = core.save_document(cv.id, "v1".into(), String::new()).unwrap();
    assert_eq!(saved.source, "v1");
    let errors: serde_json::Value = serde_json::from_str(&saved.errors_json).unwrap();
    assert!(errors.is_array());
    core.save_document(cv.id, "v2".into(), "second".into()).unwrap();
    let revs = core.list_revisions(cv.id).unwrap();
    assert_eq!(revs.len(), 3, "created + two saves");
    assert_eq!(revs[0].note, "second");
    assert_eq!(revs[0].source_chars, 2);
    let v1 = revs.iter().find(|r| r.note == "save").unwrap();
    assert_eq!(core.revision_source(v1.id).unwrap(), "v1");

    let restored = core.restore_revision(v1.id).unwrap();
    assert_eq!(restored.source, "v1");
    assert!(core.list_revisions(cv.id).unwrap()[0]
        .note
        .starts_with("restored revision from"));

    let compiled = core.compile_document(cv.id).unwrap();
    assert!(matches!(compiled.status.as_str(), "error" | "never"));
    assert_eq!(core.get_document(cv.id).unwrap().source, "v1");
    assert_eq!(core.position_documents(p.row.id).unwrap().len(), 1);
    let detail = core.get_position(p.row.id).unwrap();
    assert!(detail.row.has_tailored_cv && !detail.row.has_cover_letter);

    core.delete_document(cv.id).unwrap();
    assert!(matches!(core.get_document(cv.id), Err(CoreError::NotFound(_))));
}

#[test]
fn skills_summary_and_set_level() {
    let (_d, core) = open_core();
    let (_, p) = company_and_position(&core);
    let input: types::mcp::ApplySkillsInput = serde_json::from_value(serde_json::json!({
        "skills": [{"name": "Rust", "category": "language"}],
        "positions": [{"id": p.row.id, "skills": [{"name": "Rust", "required": true}]}],
    }))
    .unwrap();
    model::skills::apply_skills(core.db(), &input).unwrap();

    let summary = core.skills(false).unwrap();
    assert_eq!(summary.positions_analysed, 1);
    let rust = summary.skills.iter().find(|s| s.name == "Rust").unwrap();
    assert_eq!((rust.positions, rust.required), (1, 1));

    let set = core.set_skill_level(rust.id, "learning".into()).unwrap();
    assert_eq!(set.level, "learning");
    assert!(set.level_set_by_user);
    assert_eq!(set.positions, 1);
    assert!(matches!(
        core.set_skill_level(rust.id, "guru".into()),
        Err(CoreError::Invalid(_))
    ));
    let detail = core.get_position(p.row.id).unwrap();
    assert_eq!(detail.skills.len(), 1);
    assert_eq!(detail.skills[0].level, "learning");
}

#[test]
fn scans_captures_and_stats() {
    let (_d, core) = open_core();
    assert!(core.list_scan_runs(10).unwrap().is_empty());
    assert!(core
        .list_snapshots(None, Some("needs_review".into()))
        .unwrap()
        .is_empty());
    assert!(matches!(
        core.list_snapshots(None, Some("bogus".into())),
        Err(CoreError::Invalid(_))
    ));
    assert!(core.list_captures(Some("pending".into())).unwrap().is_empty());
    let stats: serde_json::Value = serde_json::from_str(&core.stats_json().unwrap()).unwrap();
    assert_eq!(stats["companies"], 0);
}

#[test]
fn server_settings_without_starting() {
    let (_d, core) = open_core();
    let s = core.server_status().unwrap();
    assert!(!s.running);
    assert_eq!(s.port, server::DEFAULT_PORT);
    assert_eq!(s.token.len(), 64);
    let t = core.regenerate_token().unwrap();
    assert_ne!(t.token, s.token);
    let p = core.set_server_port(9234).unwrap();
    assert_eq!(p.port, 9234);
    assert_eq!(p.mcp_url, "http://127.0.0.1:9234/mcp");
    core.stop_server().unwrap();
}

/// Needs package 13 (`server::Server::start` is still `unimplemented!()` on main).
#[test]
fn server_start_on_port_zero_then_stop() {
    let (_d, core) = open_core();
    core.set_server_port(0).unwrap();
    let s = core.start_server().unwrap();
    assert!(s.running);
    assert_ne!(s.port, 0);
    assert!(core.server_status().unwrap().running);
    core.stop_server().unwrap();
    assert!(!core.server_status().unwrap().running);
}

#[test]
fn import_django_rejects_missing_folder() {
    let (dir, core) = open_core();
    let missing = dir.path().join("no-such-django-data");
    assert!(matches!(
        core.import_django(missing.to_string_lossy().into_owned()),
        Err(CoreError::Failed(_))
    ));
}

/// Everything the app can do, an agent can do: each method the app calls maps to an MCP tool, or to the reason
/// it has none (docs/mcp-full-control.md). A new `Core` method fails this test until it is listed.
#[test]
fn every_app_operation_has_an_mcp_tool_or_a_reason() {
    const PHASE_3: &str = "planned: documents, skills, captures and scan history (phase 3)";
    let map: &[(&str, Result<&str, &str>)] = &[
        ("open", Err("opens the data folder; not an operation on data")),
        (
            "change_counter",
            Err("tells the app when to refresh; not an operation on data"),
        ),
        ("stats_json", Ok("status")),
        ("list_companies", Ok("list_companies")),
        ("create_company", Ok("create_company")),
        ("update_company", Ok("update_company")),
        ("delete_company", Ok("delete_item")),
        ("mark_company_checked", Ok("update_company")),
        ("list_positions", Ok("list_positions")),
        ("count_positions", Ok("list_positions")),
        ("get_position", Ok("get_position")),
        ("create_position", Ok("create_position")),
        ("update_position", Ok("update_positions")),
        ("delete_position", Ok("delete_item")),
        ("add_comment", Ok("add_comment")),
        ("delete_comment", Ok("delete_item")),
        ("apply_queue", Ok("list_positions")),
        ("applications", Ok("list_positions")),
        ("profile", Ok("export_profile")),
        ("update_profile", Ok("update_profile")),
        ("upload_cv", Err(PHASE_3)),
        ("list_answers", Ok("list_answers")),
        ("save_answer", Ok("save_answer")),
        ("delete_answer", Ok("delete_item")),
        ("base_cv", Err(PHASE_3)),
        ("get_document", Err(PHASE_3)),
        ("position_documents", Ok("get_position")),
        ("create_position_document", Err(PHASE_3)),
        ("save_document", Err(PHASE_3)),
        ("compile_document", Err(PHASE_3)),
        ("list_revisions", Err(PHASE_3)),
        ("revision_source", Err(PHASE_3)),
        ("restore_revision", Err(PHASE_3)),
        ("delete_document", Err(PHASE_3)),
        ("skills", Ok("list_skills")),
        ("set_skill_level", Err(PHASE_3)),
        ("list_scan_runs", Ok("list_runs")),
        ("start_scan", Ok("start_scan")),
        ("start_fetch_details", Ok("start_fetch_details")),
        ("active_runs", Ok("list_runs")),
        ("cancel_run", Ok("cancel_run")),
        ("list_snapshots", Err(PHASE_3)),
        ("list_captures", Ok("list_captures")),
        ("delete_capture", Err(PHASE_3)),
        (
            "server_status",
            Err("server settings: an agent would cut its own connection"),
        ),
        (
            "start_server",
            Err("server settings: an agent would cut its own connection"),
        ),
        (
            "stop_server",
            Err("server settings: an agent would cut its own connection"),
        ),
        (
            "regenerate_token",
            Err("server settings: an agent would cut its own connection"),
        ),
        (
            "set_server_port",
            Err("server settings: an agent would cut its own connection"),
        ),
        (
            "import_django",
            Err("one-time import of the old app's data, from the app or the CLI"),
        ),
    ];
    // A Windows checkout has CRLF line endings.
    let source = include_str!("lib.rs").replace("\r\n", "\n");
    let start = source.find("#[uniffi::export]\nimpl Core {").expect("exported impl");
    let block = &source[start..];
    let end = block.find("\n}\n").expect("end of impl");
    let methods: Vec<&str> = block[..end]
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pub fn "))
        .map(|l| &l[..l.find('(').expect("signature")])
        .collect();
    assert!(methods.len() > 30, "found only {methods:?}");
    for m in &methods {
        assert!(
            map.iter().any(|(name, _)| name == m),
            "Core::{m} has no MCP tool and no reason listed here"
        );
    }
    for (name, tool) in map {
        assert!(methods.contains(name), "{name} is listed but is not a Core method");
        if let Ok(tool) = tool {
            assert!(mcp::TOOL_NAMES.contains(tool), "{name}: no tool {tool}");
        }
    }
}

#[test]
fn scans_start_in_the_background_and_report_progress() {
    let (_d, core) = open_core();
    // A closed local port: the fetch fails at once, offline.
    core.create_company("Closed".into(), "http://127.0.0.1:9/jobs".into(), String::new())
        .unwrap();
    let started = core.start_scan(vec![], false).unwrap();
    assert!(!started.already_running);
    assert_eq!((started.run.kind.as_str(), started.run.total), ("scan", 1));

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !core.active_runs().unwrap().is_empty() {
        assert!(std::time::Instant::now() < deadline, "the scan did not end");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let runs = core.list_scan_runs(10).unwrap();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!((run.id, run.status.as_str()), (started.run.id, "finished"));
    assert_eq!((run.total, run.done, run.failed), (1, 1, 1));
    assert!(run.finished_at.is_some());
    assert!(run.summary_json.contains("\"errors\":1"), "{}", run.summary_json);
    // Stopping an ended run changes nothing.
    let same = core.cancel_run(run.id).unwrap();
    assert_eq!((same.status.as_str(), same.cancel_requested), ("finished", false));

    // Nothing to download: the description fetch ends at once, and is not a scan run.
    let details = core.start_fetch_details(false, 50).unwrap();
    assert_eq!((details.run.kind.as_str(), details.run.total), ("details", 0));
    assert_eq!(core.list_scan_runs(10).unwrap().len(), 1);
    assert!(matches!(core.cancel_run(9999), Err(CoreError::NotFound(_))));
}
