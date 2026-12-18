//! `changes`: what a recorded write logs, and how undo reverts it.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use types::domain::{Id, PositionStatus};

use crate::changes::{self, Actor, LOGGED};
use crate::companies::{self, NewCompany};
use crate::positions::{self, NewPosition, PositionFilter, PositionPatch};
use crate::profile::{self, ProfilePatch};
use crate::{answers, comments, Db};

fn setup() -> (Db, Id, Id) {
    let db = Db::open_in_memory().unwrap();
    let new = NewCompany {
        name: "Acme".into(),
        ..Default::default()
    };
    let company = companies::create(&db, &new).unwrap().id;
    let new = NewPosition {
        company_id: company,
        title: "Backend".into(),
        url: "https://acme.test/1".into(),
        ..Default::default()
    };
    let position = positions::create(&db, &new).unwrap().id;
    (db, company, position)
}

fn patch(status: PositionStatus, notes: &str) -> PositionPatch {
    PositionPatch {
        status: Some(status),
        notes: Some(notes.into()),
        ..Default::default()
    }
}

fn agent<T>(db: &Db, f: impl FnOnce() -> types::Result<T>) -> Id {
    changes::record(db, Actor::Agent, "test", || Ok((f()?, "test change".into())))
        .unwrap()
        .1
        .expect("a change was logged")
}

#[test]
fn an_update_logs_only_the_columns_that_changed() {
    let (db, _, p) = setup();
    let id = agent(&db, || positions::update(&db, p, &patch(PositionStatus::Looking, "")));
    let entries = changes::entries(&db, id).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (entries[0].kind.as_str(), entries[0].op.as_str()),
        ("position", "update")
    );
    assert_eq!(entries[0].before, Some(serde_json::json!({"status": "new"})));
    assert_eq!(entries[0].after, Some(serde_json::json!({"status": "looking"})));
    let set = changes::get(&db, id).unwrap();
    assert_eq!(
        (set.actor.as_str(), set.summary.as_str(), set.rows),
        ("agent", "test change", 1)
    );
}

#[test]
fn a_write_that_changes_nothing_is_not_logged() {
    let (db, _, p) = setup();
    let (_, id) = changes::record(&db, Actor::Agent, "test", || {
        positions::update(&db, p, &patch(PositionStatus::New, ""))?;
        Ok(((), "nothing".into()))
    })
    .unwrap();
    assert_eq!(id, None);
    assert!(changes::list(&db, 10, None).unwrap().is_empty());
}

#[test]
fn writes_outside_record_are_not_logged() {
    let (db, _, p) = setup();
    positions::update(&db, p, &patch(PositionStatus::Looking, "x")).unwrap();
    let id = agent(&db, || comments::create(&db, p, "hi"));
    assert_eq!(changes::entries(&db, id).unwrap().len(), 1);
}

#[test]
fn a_failed_write_keeps_nothing() {
    let (db, _, p) = setup();
    let err = changes::record(&db, Actor::Agent, "test", || -> types::Result<((), String)> {
        positions::update(&db, p, &patch(PositionStatus::Looking, "x"))?;
        Err(types::Error::Invalid("boom".into()))
    });
    assert!(err.is_err());
    assert_eq!(positions::get(&db, p).unwrap().status, PositionStatus::New);
    assert!(changes::list(&db, 10, None).unwrap().is_empty());
    // The log is not left switched on.
    positions::update(&db, p, &patch(PositionStatus::Looking, "x")).unwrap();
    assert!(changes::list(&db, 10, None).unwrap().is_empty());
}

#[test]
fn undo_reverts_an_update_and_can_itself_be_undone() {
    let (db, _, p) = setup();
    let id = agent(&db, || {
        positions::update(&db, p, &patch(PositionStatus::Applied, "sent"))
    });
    let applied = positions::get(&db, p).unwrap();
    assert!(applied.applied_at.is_some());

    let (undone, undo_id) = changes::undo(&db, Actor::Agent, id).unwrap();
    assert!(undone.undone_at.is_some());
    let back = positions::get(&db, p).unwrap();
    assert_eq!(
        (back.status, back.notes.as_str(), back.applied_at),
        (PositionStatus::New, "", None)
    );
    let undo_id = undo_id.unwrap();
    assert_eq!(changes::get(&db, undo_id).unwrap().undoes, Some(id));

    let err = changes::undo(&db, Actor::Agent, id).unwrap_err().to_string();
    assert!(err.contains(&format!("undo change {undo_id} to redo it")), "{err}");

    changes::undo(&db, Actor::Agent, undo_id).unwrap();
    assert_eq!(positions::get(&db, p).unwrap().status, PositionStatus::Applied);
    assert_eq!(changes::get(&db, id).unwrap().undone_at, None);
}

#[test]
fn undo_refuses_when_a_field_changed_since_and_changes_nothing() {
    let (db, _, p) = setup();
    let new = NewPosition {
        company_id: positions::get(&db, p).unwrap().company_id,
        title: "Frontend".into(),
        ..Default::default()
    };
    let other = positions::create(&db, &new).unwrap().id;
    let id = agent(&db, || {
        positions::update(&db, p, &patch(PositionStatus::Looking, "a"))?;
        positions::update(&db, other, &patch(PositionStatus::Looking, "b"))
    });
    positions::update(&db, p, &patch(PositionStatus::Interviewed, "a")).unwrap();

    let err = changes::undo(&db, Actor::Agent, id).unwrap_err().to_string();
    assert!(err.contains(&format!("position {p} changed since")), "{err}");
    assert!(
        err.contains("status is now \"interviewed\" instead of \"looking\""),
        "{err}"
    );
    // All or nothing: the other position keeps the change too.
    assert_eq!(positions::get(&db, other).unwrap().status, PositionStatus::Looking);
    assert_eq!(changes::get(&db, id).unwrap().undone_at, None);
}

#[test]
fn undo_brings_back_deleted_rows() {
    let (db, company, p) = setup();
    let comment = comments::create(&db, p, "nice team").unwrap();
    let id = agent(&db, || {
        comments::delete(&db, comment.id)?;
        companies::delete(&db, company)
    });
    assert!(positions::get(&db, p).is_err());

    changes::undo(&db, Actor::App, id).unwrap();
    assert_eq!(positions::get(&db, p).unwrap().title, "Backend");
    // Same id, same text, same date.
    assert_eq!(comments::get(&db, comment.id).unwrap(), comment);
}

#[test]
fn undoing_a_create_removes_it_softly_for_positions() {
    let (db, company, _) = setup();
    let mut created = 0;
    let id = agent(&db, || {
        let new = NewPosition {
            company_id: company,
            title: "Data".into(),
            ..Default::default()
        };
        created = positions::create(&db, &new)?.id;
        answers::create(&db, "Notice period?", "One month")
    });
    changes::undo(&db, Actor::Agent, id).unwrap();
    assert!(positions::get(&db, created).is_err());
    assert!(answers::list(&db).unwrap().is_empty());
    // A soft delete: re-adding restores the same row.
    let new = NewPosition {
        company_id: company,
        title: "Data".into(),
        ..Default::default()
    };
    assert_eq!(positions::create(&db, &new).unwrap().id, created);
}

#[test]
fn undoing_a_create_refuses_when_the_row_was_edited() {
    let (db, _, _) = setup();
    let mut answer = 0;
    let id = agent(&db, || {
        answer = answers::create(&db, "Notice period?", "One month")?.id;
        Ok(())
    });
    answers::update(&db, answer, None, Some("Two months")).unwrap();
    let err = changes::undo(&db, Actor::Agent, id).unwrap_err().to_string();
    assert!(err.contains(&format!("answer {answer} was edited since")), "{err}");
}

#[test]
fn profile_changes_are_logged_and_undone() {
    let (db, _, _) = setup();
    let id = agent(&db, || {
        let p = ProfilePatch {
            preferences: Some("Remote".into()),
            ..Default::default()
        };
        profile::update(&db, &p)
    });
    assert_eq!(profile::get(&db).unwrap().version, 1);
    changes::undo(&db, Actor::Agent, id).unwrap();
    let p = profile::get(&db).unwrap();
    assert_eq!((p.preferences.as_str(), p.version), ("", 0));
}

#[test]
fn nested_records_join_the_outer_change() {
    let (db, _, p) = setup();
    let id = agent(&db, || {
        let inner = changes::record(&db, Actor::Agent, "inner", || {
            Ok((comments::create(&db, p, "hi")?, "inner".into()))
        })?;
        assert_eq!(inner.1, None);
        positions::update(&db, p, &patch(PositionStatus::Looking, ""))
    });
    assert_eq!(changes::get(&db, id).unwrap().rows, 2);
    assert_eq!(changes::list(&db, 10, None).unwrap().len(), 1);
}

#[test]
fn other_threads_wait_for_a_recorded_write() {
    let (db, _, p) = setup();
    let db = Arc::new(db);
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let writer = {
        let db = Arc::clone(&db);
        thread::spawn(move || {
            agent(&db, || {
                started_tx.send(()).unwrap();
                thread::sleep(Duration::from_millis(100));
                positions::update(&db, p, &patch(PositionStatus::Looking, "agent"))
            })
        })
    };
    started_rx.recv().unwrap();
    // Not logged, and not mixed into the agent's change: it runs after it.
    positions::update(&db, p, &patch(PositionStatus::Interviewed, "app")).unwrap();
    let id = writer.join().unwrap();
    assert_eq!(changes::entries(&db, id).unwrap().len(), 1);
    assert_eq!(positions::get(&db, p).unwrap().notes, "app");
}

#[test]
fn list_filters_by_actor_newest_first() {
    let (db, _, p) = setup();
    let a = agent(&db, || comments::create(&db, p, "a"));
    let (_, b) = changes::record(&db, Actor::App, "t", || {
        Ok((comments::create(&db, p, "b")?, "b".into()))
    })
    .unwrap();
    let ids: Vec<Id> = changes::list(&db, 10, None).unwrap().iter().map(|s| s.id).collect();
    assert_eq!(ids, [b.unwrap(), a]);
    let agent_only = changes::list(&db, 10, Some(Actor::Agent)).unwrap();
    assert_eq!(agent_only.len(), 1);
    assert_eq!(positions::count(&db, &PositionFilter::default()).unwrap(), 1);
}

#[test]
fn every_logged_table_has_its_triggers() {
    let db = Db::open_in_memory().unwrap();
    let n: i64 = db
        .with(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'change_log_%'",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(n, 3 * LOGGED.len() as i64);
}
