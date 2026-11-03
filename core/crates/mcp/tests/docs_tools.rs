//! Document tools and prompts over an in-memory db. Compiles go through the real `tectonic` when it is
//! installed; assertions on compile results are skipped (with a note) when it is not.

use std::sync::Arc;

use mcp::docs_tools::{self, NO_BASE_CV};
use mcp::{call_tool, prompts, Core, NoHttp, PROMPT_NAMES};
use model::companies::NewCompany;
use model::positions::NewPosition;
use serde_json::json;
use types::domain::{DocumentKind, Id, PositionStatus, QuestionAnswer};
use types::mcp::{
    ApplyPrepInput, ApplyTailorInput, CompileLatexInput, ExportPrepInput, ExportTailorInput, FindPositionsInput,
};
use types::Error;

const BASE_CV: &str =
    "\\documentclass{article}\n\\begin{document}\nJane Doe -- jane@example.com\n\nRust, Python.\n\\end{document}\n";

fn tectonic_available() -> bool {
    let ok = docs::TectonicCli::from_env().is_available();
    if !ok {
        eprintln!("tectonic not found; skipping compile assertions");
    }
    ok
}

struct Fixture {
    core: Core,
    _dir: tempfile::TempDir,
}

fn core() -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let core = Core::with_http(
        model::Db::open_in_memory().expect("db"),
        dir.path().to_path_buf(),
        Arc::new(NoHttp),
    );
    Fixture { core, _dir: dir }
}

fn company(core: &Core, name: &str) -> Id {
    model::companies::create(
        &core.db,
        &NewCompany {
            name: name.into(),
            careers_url: String::new(),
            website: String::new(),
            notes: String::new(),
        },
    )
    .expect("company")
    .id
}

fn position(core: &Core, company_id: Id, title: &str, score: Option<i32>, description: &str) -> Id {
    model::positions::create(
        &core.db,
        &NewPosition {
            company_id,
            title: title.into(),
            url: format!("https://jobs.example.com/{}", title.replace(' ', "-")),
            location: "Zürich".into(),
            description: description.into(),
            match_score: score,
            ..Default::default()
        },
    )
    .expect("position")
    .id
}

/// The upload flow: store the .tex, then create or update the base CV from it. A name in the profile, since
/// the letter template (like latex.py's) fails to compile with an empty name line.
fn with_base_cv(core: &Core) {
    model::profile::update(
        &core.db,
        &model::profile::ProfilePatch {
            data: Some(json!({"name": "Jane Doe", "location": "Zürich"})),
            ..Default::default()
        },
    )
    .expect("profile");
    model::profile::set_cv(&core.db, "cv/base.tex", BASE_CV).expect("cv");
    core.documents().apply_uploaded_cv("base.tex").expect("base cv");
}

#[test]
fn find_positions_ands_words_over_company_and_title() {
    let f = core();
    let acme = company(&f.core, "Acme Robotics");
    let globex = company(&f.core, "Globex");
    let a = position(&f.core, acme, "Backend Engineer", Some(60), "");
    let b = position(&f.core, acme, "Frontend Engineer", Some(90), "");
    let c = position(&f.core, globex, "Backend Engineer", Some(80), "");

    let ids = |q: &str, limit: Option<usize>| -> Vec<Id> {
        docs_tools::find_positions(&f.core, FindPositionsInput { query: q.into(), limit })
            .expect("find")
            .into_iter()
            .map(|p| p.id)
            .collect()
    };
    assert_eq!(ids("acme backend", None), vec![a]);
    assert_eq!(ids("ENGINEER", None), vec![b, c, a]);
    assert_eq!(ids("backend", None), vec![c, a]);
    assert_eq!(ids("engineer", Some(1)), vec![b]);
    assert!(ids("acme designer", None).is_empty());

    let out = call_tool(&f.core, "find_positions", json!({"query": "globex"})).expect("tool");
    assert_eq!(out[0]["company"], "Globex");
    assert_eq!(out[0]["score"], 80);
    assert_eq!(out[0]["status"], "new");
}

#[test]
fn export_tailor_needs_a_base_cv_then_returns_the_bundle() {
    let f = core();
    let acme = company(&f.core, "Acme");
    let pid = position(&f.core, acme, "Rust Engineer", Some(85), "Build things in Rust.");
    model::comments::create(&f.core.db, pid, "ask about remote").expect("comment");

    match docs_tools::export_tailor(&f.core, ExportTailorInput { position_id: pid }) {
        Err(Error::Invalid(m)) => assert_eq!(m, NO_BASE_CV),
        other => panic!("expected the no-base-CV error, got {other:?}"),
    }
    assert!(matches!(
        docs_tools::export_tailor(&f.core, ExportTailorInput { position_id: 999 }),
        Err(Error::NotFound(_))
    ));

    with_base_cv(&f.core);
    let b = docs_tools::export_tailor(&f.core, ExportTailorInput { position_id: pid }).expect("bundle");
    assert!(b.base_tex.contains("Jane Doe"));
    assert_eq!(b.current_tex, b.base_tex);
    assert!(!b.tailored_cv_exists);
    assert_eq!(b.company, "Acme");
    assert_eq!(b.title, "Rust Engineer");
    assert_eq!(b.description_chars, "Build things in Rust.".len());
    assert_eq!(b.context.position.id, pid);
    assert_eq!(b.context.match_info.score, Some(85));
    assert_eq!(b.context.comments, vec!["ask about remote".to_string()]);
    assert!(!b.context.tailored_cv.exists);

    let tailored = format!("{}% tailored\n", b.base_tex);
    docs_tools::apply_tailor(
        &f.core,
        ApplyTailorInput {
            position_id: pid,
            tex: tailored.clone(),
            note: "x".into(),
        },
    )
    .expect("apply");
    let b = docs_tools::export_tailor(&f.core, ExportTailorInput { position_id: pid }).expect("bundle");
    assert!(b.tailored_cv_exists);
    assert_eq!(b.current_tex, tailored);
    assert!(b.context.tailored_cv.exists);
    assert_eq!(b.context.tailored_cv.revisions, 2);
}

#[test]
fn apply_tailor_creates_then_changes_then_is_a_no_op() {
    let f = core();
    with_base_cv(&f.core);
    let acme = company(&f.core, "Acme");
    let pid = position(&f.core, acme, "Rust Engineer", Some(85), "desc");
    let tex = BASE_CV.replace("Rust, Python.", "Rust (5 years), Python.");

    let input = |tex: &str, note: &str| ApplyTailorInput {
        position_id: pid,
        tex: tex.into(),
        note: note.into(),
    };
    let first = docs_tools::apply_tailor(&f.core, input(&tex, "lead with Rust")).expect("first");
    assert!(first.created);
    assert!(first.changed);
    let v = serde_json::to_value(&first).expect("json");
    assert_eq!(v["created"], true);

    let second = docs_tools::apply_tailor(&f.core, input(&format!("{tex}% v2\n"), &"n".repeat(400))).expect("second");
    assert_eq!(second.document_id, first.document_id);
    assert!(!second.created);
    assert!(second.changed);

    let third = docs_tools::apply_tailor(&f.core, input(&format!("{tex}% v2\n"), "again")).expect("third");
    assert!(!third.created);
    assert!(!third.changed);
    let v = serde_json::to_value(&third).expect("json");
    assert!(v.get("created").is_none() && v.get("changed").is_none());

    let revs = model::documents::list_revisions(&f.core.db, first.document_id).expect("revs");
    let notes: Vec<&str> = revs.iter().map(|r| r.note.as_str()).collect();
    assert!(notes.contains(&"/tailor: lead with Rust"), "{notes:?}");
    assert!(notes.contains(&"created from base CV"), "{notes:?}");
    let long = notes.iter().find(|n| n.starts_with("/tailor: nnn")).expect("long note");
    assert_eq!(long.chars().count(), 300);
    assert_eq!(revs.len(), 3);

    if tectonic_available() {
        assert_eq!(third.status, "ok", "errors: {:?}", third.errors);
        assert_eq!(third.page_count, Some(1));
    }
}

#[test]
fn compile_latex_reports_errors_without_saving() {
    let f = core();
    if !tectonic_available() {
        return;
    }
    let bad = "\\documentclass{article}\n\\begin{document}\n\\undefinedmacro\n\\end{document}\n";
    let out = docs_tools::compile_latex(&f.core, CompileLatexInput { tex: bad.into() }).expect("compile");
    assert!(!out.ok);
    assert!(!out.errors.is_empty());
    assert!(
        out.errors
            .iter()
            .any(|e| e.message.contains("Undefined control sequence")),
        "{:?}",
        out.errors
    );
    assert!(out.log_tail.chars().count() <= 4000);
    assert_eq!(out.page_count, None);

    let ok = docs_tools::compile_latex(&f.core, CompileLatexInput { tex: BASE_CV.into() }).expect("compile");
    assert!(ok.ok, "{:?}", ok.errors);
    assert_eq!(ok.page_count, Some(1));
    assert!(model::documents::base_cv(&f.core.db).expect("db").is_none());
}

#[test]
fn export_prep_selects_like_the_command_and_has_no_side_effects() {
    let f = core();
    let acme = company(&f.core, "Acme");
    let top = position(&f.core, acme, "Staff Engineer", Some(95), "desc");
    let good = position(&f.core, acme, "Senior Engineer", Some(75), "desc");
    let low = position(&f.core, acme, "Junior Engineer", Some(50), "desc");
    let _no_desc = position(&f.core, acme, "Mystery Role", Some(90), "");
    let prepared = position(&f.core, acme, "Prepared Engineer", Some(99), "desc");
    model::positions::mark_prepared(&f.core.db, prepared, None, None).expect("prepare");
    model::answers::create(&f.core.db, "Notice period?", "1 month").expect("answer");

    let out = docs_tools::export_prep(&f.core, ExportPrepInput::default()).expect("export");
    let ids: Vec<Id> = out.positions.iter().map(|p| p.id).collect();
    assert_eq!(ids, vec![top, good]);
    assert_eq!(out.count, 2);
    assert_eq!(
        out.saved_answers,
        vec![QuestionAnswer {
            question: "Notice period?".into(),
            answer: "1 month".into()
        }]
    );
    assert!(out.cover_letter_examples.is_empty());
    let row = &out.positions[0];
    assert_eq!(row.score, Some(95));
    assert!(row.priority >= 95);
    assert!(row.posted.as_deref().is_some_and(|d| d.len() == 10));
    assert!(!row.already_prepared && !row.cv_sent && row.bundle.is_none());
    let v = serde_json::to_value(&out).expect("json");
    assert!(v["positions"][0].get("bundle").is_none());

    let out = docs_tools::export_prep(
        &f.core,
        ExportPrepInput {
            limit: Some(1),
            min_score: Some(40),
            ..Default::default()
        },
    )
    .expect("export");
    assert_eq!(out.positions.iter().map(|p| p.id).collect::<Vec<_>>(), vec![top]);

    let out = docs_tools::export_prep(
        &f.core,
        ExportPrepInput {
            min_score: Some(40),
            ..Default::default()
        },
    )
    .expect("export");
    assert_eq!(
        out.positions.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![top, good, low]
    );

    // Explicit ids: even prepared ones. Bundles need the base CV.
    let explicit = ExportPrepInput {
        position_ids: vec![prepared, low],
        include_bundles: true,
        ..Default::default()
    };
    assert!(matches!(
        docs_tools::export_prep(&f.core, explicit.clone()),
        Err(Error::Invalid(m)) if m == NO_BASE_CV
    ));
    with_base_cv(&f.core);
    let out = docs_tools::export_prep(&f.core, explicit).expect("export");
    assert_eq!(
        out.positions.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![prepared, low]
    );
    assert!(out.positions[0].already_prepared);
    let bundle = out.positions[0].bundle.as_ref().expect("bundle");
    assert_eq!(bundle.title, "Prepared Engineer");
    assert!(bundle.base_tex.contains("Jane Doe"));

    // Nothing changed state.
    let p = model::positions::get(&f.core.db, top).expect("position");
    assert!(p.prepared_at.is_none());
    assert_eq!(p.status, PositionStatus::New);
    assert!(model::documents::for_position(&f.core.db, top)
        .expect("docs")
        .is_empty());
}

#[test]
fn apply_prep_saves_cv_letter_answers_note_and_queues_the_position() {
    let f = core();
    with_base_cv(&f.core);
    let acme = company(&f.core, "Acme");
    let pid = position(&f.core, acme, "Rust Engineer", Some(85), "desc");

    assert!(matches!(
        docs_tools::apply_prep(
            &f.core,
            ApplyPrepInput {
                position_id: pid,
                note: Some("only a note".into()),
                ..Default::default()
            }
        ),
        Err(Error::Invalid(_))
    ));

    let letter = format!("  Dear Acme,\n\n{}\n\nJane  ", "I like Rust. ".repeat(30));
    let out = call_tool(
        &f.core,
        "apply_prep",
        json!({
            "position_id": pid,
            "cv_tex": BASE_CV.replace("Rust, Python.", "Rust first."),
            "cover_letter": letter,
            "answers": [
                {"question": " Why Acme? ", "answer": " Robots. "},
                {"question": "Empty?", "answer": ""}
            ],
            "note": "  check salary  "
        }),
    )
    .expect("apply_prep");
    assert_eq!(out["id"], pid);
    assert_eq!(out["company"], "Acme");
    assert_eq!(out["title"], "Rust Engineer");
    assert_eq!(out["answers"], 1);
    let cv_id = out["cv"]["document_id"].as_i64().expect("cv id");
    let letter_id = out["cover_letter"]["document_id"].as_i64().expect("letter id");

    let p = model::positions::get(&f.core.db, pid).expect("position");
    assert!(p.prepared_at.is_some());
    assert_eq!(p.status, PositionStatus::Looking);
    assert_eq!(p.prep_note, "check salary");
    assert_eq!(
        p.prep_answers,
        vec![QuestionAnswer {
            question: "Why Acme?".into(),
            answer: "Robots.".into()
        }]
    );

    let cv = model::documents::get(&f.core.db, cv_id).expect("cv");
    assert_eq!(cv.kind, DocumentKind::Cv);
    assert!(cv.source.contains("Rust first."));
    let revs = model::documents::list_revisions(&f.core.db, cv_id).expect("revs");
    assert!(revs.iter().any(|r| r.note == "/prep: tailored CV"));

    let doc = model::documents::get(&f.core.db, letter_id).expect("letter");
    assert_eq!(doc.kind, DocumentKind::CoverLetter);
    assert_eq!(doc.source, format!("{}\n", letter.trim()));
    let revs = model::documents::list_revisions(&f.core.db, letter_id).expect("revs");
    assert!(revs.iter().any(|r| r.note == "/prep: cover letter"));

    // Prepared now: out of the default selection, and its letter is a style example.
    let out = docs_tools::export_prep(&f.core, ExportPrepInput::default()).expect("export");
    assert!(out.positions.is_empty());
    assert_eq!(out.cover_letter_examples.len(), 1);
    assert_eq!(out.cover_letter_examples[0].company, "Acme");

    // A later status stays as it is.
    model::positions::update(
        &f.core.db,
        pid,
        &model::positions::PositionPatch {
            status: Some(PositionStatus::Applied),
            ..Default::default()
        },
    )
    .expect("update");
    docs_tools::apply_prep(
        &f.core,
        ApplyPrepInput {
            position_id: pid,
            answers: Some(vec![]),
            ..Default::default()
        },
    )
    .expect("apply again");
    assert_eq!(
        model::positions::get(&f.core.db, pid).expect("position").status,
        PositionStatus::Applied
    );

    if tectonic_available() {
        let cv = model::documents::get(&f.core.db, cv_id).expect("cv");
        assert_eq!(cv.status.as_str(), "ok", "{:?}", cv.errors);
        let doc = model::documents::get(&f.core.db, letter_id).expect("letter");
        assert_eq!(doc.status.as_str(), "ok", "{:?}", doc.errors);
    }
}

#[test]
fn cv_sent_shows_in_export_prep() {
    let f = core();
    with_base_cv(&f.core);
    let acme = company(&f.core, "Acme");
    let pid = position(&f.core, acme, "Rust Engineer", Some(85), "desc");
    let (doc, _) = f
        .core
        .documents()
        .get_or_create_position_document(pid, DocumentKind::Cv)
        .expect("cv");
    f.core.documents().snapshot_sent(doc.id, "sent").expect("sent");
    let out = docs_tools::export_prep(
        &f.core,
        ExportPrepInput {
            position_ids: vec![pid],
            ..Default::default()
        },
    )
    .expect("export");
    assert!(out.positions[0].cv_sent);
}

#[test]
fn every_docs_tool_is_registered() {
    let names: Vec<&str> = docs_tools::tools().iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        vec![
            "find_positions",
            "export_tailor",
            "apply_tailor",
            "compile_latex",
            "export_prep",
            "apply_prep"
        ]
    );
}

#[test]
fn prompts_have_the_right_names_arguments_and_render() {
    let all = prompts::prompts();
    let names: Vec<&str> = all.iter().map(|p| p.name).collect();
    assert_eq!(names, PROMPT_NAMES);
    let get = |n: &str| all.iter().find(|p| p.name == n).expect("prompt");

    let tailor = get("tailor");
    assert!(tailor.description.starts_with("Tailor the user's LaTeX CV"));
    assert_eq!(
        tailor.arguments,
        vec![(
            "position".to_string(),
            "Position id, or company/role words to search for.".to_string(),
            false
        )]
    );
    assert_eq!(get("match").arguments[0].0, "position_ids");
    assert_eq!(get("prep").arguments[0].0, "batch");
    assert!(get("scan").arguments.is_empty());
    assert!(get("profile").arguments.is_empty());
    assert!(get("skills").arguments.is_empty());

    let mut args = serde_json::Map::new();
    args.insert("position".into(), json!("42"));
    let text = prompts::render(tailor, &args);
    assert!(!text.contains("{{position}}"));
    assert!(text.contains("42"));
    let empty = prompts::render(tailor, &serde_json::Map::new());
    assert!(!empty.contains("{{position}}"));
    let k = tailor.text.matches("{{position}}").count();
    assert!(k >= 1);
    assert_eq!(text.len(), empty.len() + 2 * k);
}
