//! Undo is offered only while it takes something back, also beyond the steps the drawing's KDM
//! state keeps (it keeps fewer than the engine's history), and never takes back what others did;
//! and a KDM state that is left (it refused a change) hands its comment threads to the next.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kdm_model::kition_kit::comments::Caller;
use kition_cad_engine::doc::{EntityKind, Handle};
use kition_cad_engine::{Origin, Session, UndoScope};
use serde_json::{Value, json};

/// More steps than the KDM state keeps.
const MOVES: usize = 130;

/// A drawing with one line moved `MOVES` times by 1, each a step.
fn moved() -> (Session, Handle) {
    let mut s = Session::new();
    let line = s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap()["ids"][0].as_str().unwrap().to_owned();
    for _ in 0..MOVES {
        s.execute("object.move", &json!({ "ids": [line], "delta": [1, 0] })).unwrap();
    }
    (s, Handle::parse_hex(&line).unwrap())
}

fn x(s: &Session, line: Handle) -> f64 {
    match &s.doc().unwrap().entity(line).expect("the line").kind {
        EntityKind::Line(l) => l.a.x,
        other => panic!("{other:?}"),
    }
}

fn circles(s: &Session) -> usize {
    s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Circle(_))).count()
}

/// The drawing is what its KDM state holds: what a save and a collaborator get.
fn assert_holds(s: &Session, what: &str) {
    let held = kdm_model::read_document(s.kdm().unwrap().kdm_state()).unwrap().0;
    assert_eq!(kdm_model::canonical(s.doc().unwrap()), kdm_model::canonical(&held), "{what}");
}

#[test]
fn every_undo_and_redo_offered_changes_the_drawing() {
    let (mut s, line) = moved();
    for left in (0..MOVES).rev() {
        assert!(s.can_undo_in(UndoScope::Person), "{left} steps are left");
        s.undo().unwrap();
        assert_eq!(x(&s, line), left as f64, "one move is taken back");
    }
    assert_holds(&s, "after every undo");
    for done in 1..=MOVES {
        assert!(s.can_redo_in(UndoScope::Person), "{done}");
        s.redo().unwrap();
        assert_eq!(x(&s, line), done as f64, "one move is made again");
    }
    assert!(!s.can_redo_in(UndoScope::Person));
    assert_holds(&s, "after every redo");
    // A new step on top is one more the state keeps.
    s.execute("object.move", &json!({ "ids": [line.hex()], "delta": [5, 0] })).unwrap();
    s.undo().unwrap();
    assert_eq!(x(&s, line), MOVES as f64);
    assert_eq!(s.kdm_resets(), 0);
}

/// A step the KDM state does not hold cannot be taken back without a collaborator's edit since: it
/// is not offered, and the edit stays.
#[test]
fn undo_ends_before_it_would_take_back_a_collaborators_edit() {
    let (mut s, line) = moved();
    let mut other = Session::empty();
    other.open_snapshot(&s.snapshot().unwrap()).unwrap();
    other.execute("circle.add", &json!({ "center": [20, 10], "radius": 3 })).unwrap();
    let changes = other.export_changes(&s.version().unwrap()).unwrap();
    s.import_changes(&changes).unwrap();
    assert_eq!(circles(&s), 1);
    let mut taken = 0;
    while s.can_undo_in(UndoScope::Person) {
        let before = x(&s, line);
        s.undo().unwrap();
        assert_eq!(x(&s, line), before - 1.0, "an undo that is offered takes a move back");
        taken += 1;
        assert!(taken <= MOVES);
    }
    assert!((1..MOVES).contains(&taken), "{taken} steps the KDM state holds");
    assert_eq!(circles(&s), 1, "the collaborator's circle stays");
    assert_eq!(s.undo().unwrap(), None);
    assert_holds(&s, "at the end of the history");
}

/// The same under an agent's later step; the agent's own Undo still takes its step back, and the
/// person's older steps are theirs again.
#[test]
fn undo_ends_before_it_would_take_back_the_agents_step() {
    let (mut s, line) = moved();
    s.execute_as("circle.add", &json!({ "center": [20, 10], "radius": 3 }), &Origin::agent("test")).unwrap();
    let mut taken = 0;
    while s.can_undo_in(UndoScope::Person) {
        let before = x(&s, line);
        s.undo().unwrap();
        assert_eq!(x(&s, line), before - 1.0);
        taken += 1;
        assert!(taken <= MOVES);
    }
    assert!((1..MOVES).contains(&taken), "{taken}");
    assert_eq!(circles(&s), 1);
    assert!(s.can_undo_in(UndoScope::Agent));
    s.undo_in(UndoScope::Agent).unwrap();
    assert_eq!((circles(&s), x(&s, line)), (0, (MOVES - taken) as f64));
    assert!(s.can_undo_in(UndoScope::Person));
    s.undo().unwrap();
    assert_eq!(x(&s, line), (MOVES - taken - 1) as f64);
    assert_holds(&s, "after both");
}

/// The current layer is each person's own and no change of the KDM state's: its step under an
/// agent's later one is taken back all the same.
#[test]
fn the_current_layer_goes_back_under_an_agents_step() {
    let mut s = Session::new();
    s.execute("layer.add", &json!({ "name": "Walls" })).unwrap();
    s.execute("layer.setCurrent", &json!({ "name": "Walls" })).unwrap();
    s.execute_as("circle.add", &json!({ "center": [20, 10], "radius": 3, "layer": "0" }), &Origin::agent("test")).unwrap();
    let current = |s: &Session| s.doc().unwrap().header.str("CLAYER", "0");
    assert_eq!(current(&s), "Walls");
    assert!(s.can_undo_in(UndoScope::Person));
    s.undo().unwrap();
    assert_eq!((current(&s).as_str(), circles(&s)), ("0", 1));
    s.redo().unwrap();
    assert_eq!((current(&s).as_str(), circles(&s)), ("Walls", 1));
}

fn comment(s: &mut Session, anchor: Value, body: &str) {
    let caller = Caller::of(&Origin::person("person:local"));
    s.write_comments("person:local", |model, tx| {
        kdm_model::comments::write(model, tx, "comment.add", &json!({ "anchor": anchor, "body": body }), &caller)
    })
    .unwrap();
}

/// Each thread's first words, where it shows and whether its place is gone.
fn threads(s: &Session) -> Vec<(String, Value, bool)> {
    let kdm = s.threads_kdm().expect("a KDM state with the threads");
    let listed = kdm_model::comments::list(kdm.model(), kdm.kdm_state(), &json!({})).unwrap();
    let mut out: Vec<(String, Value, bool)> = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["comments"][0]["body"].as_str().unwrap().to_owned(), json!([t["space"], t["at"]]), t["orphaned"] == true))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn a_kdm_state_that_is_left_hands_over_its_comment_threads() {
    let mut s = Session::new();
    let ids: Vec<String> = (0..2)
        .map(|i| s.execute("line.add", &json!({ "points": [[0, i * 5], [10, i * 5]] })).unwrap()["ids"][0].as_str().unwrap().to_owned())
        .collect();
    s.execute("layout.add", &json!({ "name": "Sheet" })).unwrap();
    comment(&mut s, json!({ "ids": [ids[0]] }), "Too thin?");
    comment(&mut s, json!({ "page": "Sheet", "point": [5, 5] }), "A title here");
    let (before, document) = (threads(&s), s.doc_id());
    assert!(before.iter().all(|(_, place, orphaned)| place[0].is_string() && !orphaned), "{before:?}");

    // A number that is not finite is one the KDM state refuses to hold.
    let line = Handle::parse_hex(&ids[1]).unwrap();
    let end = |s: &mut Session, x: f64| {
        let d = s.doc_mut().unwrap();
        d.modify_entity(line, |e| {
            if let EntityKind::Line(l) = &mut e.kind {
                l.b.x = x
            }
        })
        .unwrap();
        s.sync_kdm();
    };
    end(&mut s, f64::NAN);
    assert_eq!((s.kdm_resets(), s.kdm().is_none()), (1, true), "the state is left");
    assert_eq!(threads(&s), before, "the threads are still read");
    end(&mut s, 12.0);
    s.snapshot().unwrap();
    assert!(s.kdm().is_some(), "the next state");
    assert_eq!(s.doc_id(), document);
    assert_eq!(threads(&s), before, "with every thread on the object it was on");
    // The thread goes with its line, which is another object of the new state.
    s.execute("object.move", &json!({ "ids": [ids[0]], "delta": [3, 0] })).unwrap();
    assert_eq!(threads(&s)[1].1, json!(["Model", [13.0, 0.0]]));
}
