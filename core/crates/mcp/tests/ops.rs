//! `ops`: who gets logged, and undo across everything one write implies (sent revisions, tools' change ids).

use std::sync::Arc;

use mcp::ops::{self, Actor};
use mcp::{call_tool, Core, NoHttp};
use model::changes;
use model::companies::NewCompany;
use model::documents::NewDocument;
use model::positions::{NewPosition, PositionPatch};
use serde_json::json;
use types::domain::{DocumentKind, Id, PositionStatus};

struct Fixture {
    core: Core,
    _dir: tempfile::TempDir,
}

/// A position with a cover letter (not compiled: no Tectonic needed).
fn setup() -> (Fixture, Id, Id) {
    let dir = tempfile::tempdir().expect("tempdir");
    let core = Core::with_http(
        model::Db::open_in_memory().expect("db"),
        dir.path().to_path_buf(),
        Arc::new(NoHttp),
    );
    let new = NewCompany {
        name: "Acme".into(),
        ..Default::default()
    };
    let company = model::companies::create(&core.db, &new).unwrap().id;
    let new = NewPosition {
        company_id: company,
        title: "Backend".into(),
        url: "https://acme.test/1".into(),
        ..Default::default()
    };
    let position = model::positions::create(&core.db, &new).unwrap().id;
    let letter = NewDocument {
        kind: DocumentKind::CoverLetter,
        position_id: Some(position),
        is_base: false,
        based_on_id: None,
        source: "Dear Acme".into(),
    };
    let letter = model::documents::create(&core.db, &letter).unwrap().id;
    (Fixture { core, _dir: dir }, position, letter)
}

fn applied() -> PositionPatch {
    PositionPatch {
        status: Some(PositionStatus::Applied),
        ..Default::default()
    }
}

fn sent(core: &Core, document: Id) -> usize {
    model::documents::list_revisions(&core.db, document)
        .unwrap()
        .iter()
        .filter(|r| r.sent)
        .count()
}

#[test]
fn undoing_applied_removes_the_sent_revisions_it_made() {
    let (f, p, letter) = setup();
    let (_, id) = ops::update_position(&f.core, Actor::Agent, p, applied()).unwrap();
    assert_eq!(sent(&f.core, letter), 1);
    let id = id.unwrap();
    let set = changes::get(&f.core.db, id).unwrap();
    assert_eq!(set.summary, "Edited Backend at Acme: status (status applied)");
    assert_eq!(set.rows, 2);

    ops::undo_change(&f.core, Actor::Agent, id).unwrap();
    let pos = model::positions::get(&f.core.db, p).unwrap();
    assert_eq!((pos.status, pos.applied_at), (PositionStatus::New, None));
    assert_eq!(sent(&f.core, letter), 0);
    assert!(!model::services::cv_sent(&f.core.db, p).unwrap());
}

#[test]
fn undo_leaves_sent_revisions_of_other_changes_alone() {
    let (f, p, letter) = setup();
    ops::update_position(&f.core, Actor::App, p, applied()).unwrap();
    let notes = PositionPatch {
        notes: Some("followed up".into()),
        ..Default::default()
    };
    let (_, id) = ops::update_position(&f.core, Actor::Agent, p, notes).unwrap();
    ops::undo_change(&f.core, Actor::Agent, id.unwrap()).unwrap();
    assert_eq!(sent(&f.core, letter), 1);
    assert_eq!(
        model::positions::get(&f.core.db, p).unwrap().status,
        PositionStatus::Applied
    );
}

#[test]
fn agents_are_logged_the_app_only_for_deletes_the_extension_never() {
    let (f, p, _) = setup();
    let notes = |s: &str| PositionPatch {
        notes: Some(s.into()),
        ..Default::default()
    };
    assert!(ops::update_position(&f.core, Actor::App, p, notes("a"))
        .unwrap()
        .1
        .is_none());
    assert!(ops::update_position(&f.core, Actor::Extension, p, notes("b"))
        .unwrap()
        .1
        .is_none());
    assert!(ops::update_position(&f.core, Actor::Agent, p, notes("c"))
        .unwrap()
        .1
        .is_some());

    let comment = model::comments::create(&f.core.db, p, "hi").unwrap();
    let (_, id) = ops::delete_comment(&f.core, Actor::App, comment.id).unwrap();
    let (_, pid) = ops::delete_position(&f.core, Actor::App, p).unwrap();
    let all = changes::list(&f.core.db, 10, None).unwrap();
    let summaries: Vec<&str> = all.iter().map(|s| s.summary.as_str()).collect();
    assert_eq!(
        summaries,
        [
            "Deleted position Backend at Acme",
            "Deleted a comment on Backend at Acme",
            "Edited Backend at Acme: notes"
        ]
    );
    assert_eq!(all[0].actor, "app");

    ops::undo_change(&f.core, Actor::App, pid.unwrap()).unwrap();
    ops::undo_change(&f.core, Actor::App, id.unwrap()).unwrap();
    assert_eq!(model::comments::list(&f.core.db, p).unwrap().len(), 1);
}

#[test]
fn deleting_a_company_says_how_many_positions_went_with_it() {
    let (f, p, _) = setup();
    let company = model::positions::get(&f.core.db, p).unwrap().company_id;
    let (_, id) = ops::delete_company(&f.core, Actor::Agent, company).unwrap();
    let set = changes::get(&f.core.db, id.unwrap()).unwrap();
    assert_eq!(
        (set.summary.as_str(), set.rows),
        ("Deleted company Acme and its 1 position", 1)
    );
}

#[test]
fn write_tools_return_a_change_id_that_undoes_them() {
    let (f, _, _) = setup();
    let created = call_tool(&f.core, "create_company", json!({"name": "Globex"})).unwrap();
    let company = created["company"]["id"].as_i64().unwrap();
    let edit = json!({"company_id": company, "notes": "met at a meetup"});
    let edited = call_tool(&f.core, "update_company", edit).unwrap();
    assert_eq!(edited["notes"], "met at a meetup");

    ops::undo_change(&f.core, Actor::Agent, edited["change_id"].as_i64().unwrap()).unwrap();
    assert_eq!(model::companies::get(&f.core.db, company).unwrap().notes, "");
    ops::undo_change(&f.core, Actor::Agent, created["change_id"].as_i64().unwrap()).unwrap();
    assert!(model::companies::get(&f.core.db, company).is_err());

    // Already there: nothing changed, nothing to undo.
    let again = call_tool(&f.core, "create_company", json!({"name": "acme"})).unwrap();
    assert_eq!(again["created"], false);
    assert!(again.get("change_id").is_none());

    let profile = call_tool(&f.core, "apply_profile", json!({"profile": {"name": "Jane"}})).unwrap();
    ops::undo_change(&f.core, Actor::Agent, profile["change_id"].as_i64().unwrap()).unwrap();
    let p = model::profile::get(&f.core.db).unwrap();
    assert_eq!((p.version, p.data), (0, json!({})));
}
