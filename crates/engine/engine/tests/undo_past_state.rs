//! Undo and Redo are offered while the drawing's KDM state holds the step, which it does for the
//! last hundred of each history (the person's, the agents'): an older step is not offered, and
//! nothing changes. A KDM state that is left (it refused a change) hands its comment threads to the
//! next, and the drawing goes back by its own snapshots only while they have what others did.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kdm_model::kition_kit::comments::Caller;
use kition_cad_engine::doc::{EntityKind, Handle};
use kition_cad_engine::{Origin, Session, UndoScope};
use serde_json::{Value, json};

/// The steps of a history the KDM state keeps.
const KEPT: usize = 100;
/// More steps than that.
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

fn lines(s: &Session) -> usize {
    s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Line(_))).count()
}

/// Another person's session on the same drawing draws a circle, and `s` takes it in.
fn collaborators_circle(s: &mut Session) {
    // What a running command drew so far is in the KDM state first, for the circle to follow it.
    s.preview_state().unwrap();
    let mut other = Session::empty();
    other.open_snapshot(&s.snapshot().unwrap()).unwrap();
    other.execute("circle.add", &json!({ "center": [20, 10], "radius": 3 })).unwrap();
    let changes = other.export_changes(&s.version().unwrap()).unwrap();
    s.import_changes(&changes).unwrap();
}

/// Takes back every step of the person that is offered: each moves the line back by one.
fn undo_all(s: &mut Session, line: Handle) -> usize {
    let mut taken = 0;
    while s.can_undo_in(UndoScope::Person) {
        let before = x(s, line);
        s.undo_in(UndoScope::Person).unwrap();
        assert_eq!(x(s, line), before - 1.0, "an undo that is offered takes a move back");
        taken += 1;
        assert!(taken <= MOVES);
    }
    taken
}

/// The drawing is what its KDM state holds: what a save and a collaborator get.
fn assert_holds(s: &Session, what: &str) {
    let held = kdm_model::read_document(s.kdm().unwrap().kdm_state()).unwrap().0;
    assert_eq!(kdm_model::canonical(s.doc().unwrap()), kdm_model::canonical(&held), "{what}");
}

#[test]
fn a_hundred_steps_go_back_and_the_next_is_not_offered() {
    let (mut s, line) = moved();
    assert_eq!(undo_all(&mut s, line), KEPT);
    let (left, revision) = ((MOVES - KEPT) as f64, s.state().unwrap().revision);
    // The older ones are not offered, and asking for one changes nothing.
    assert_eq!(s.undo().unwrap(), None);
    let answer = s.execute("edit.undoStep", &json!({})).unwrap();
    assert!(answer.get("undone").is_none(), "nothing to undo: {answer}");
    assert_eq!((x(&s, line), s.state().unwrap().revision), (left, revision));
    assert_holds(&s, "after every undo");
    for done in 1..=KEPT {
        assert!(s.can_redo_in(UndoScope::Person), "{done}");
        s.redo().unwrap();
        assert_eq!(x(&s, line), left + done as f64, "one move is made again");
    }
    assert!(!s.can_redo_in(UndoScope::Person));
    assert_eq!(s.redo().unwrap(), None);
    assert_holds(&s, "after every redo");
    // A new step on top is one more the state keeps.
    s.execute("object.move", &json!({ "ids": [line.hex()], "delta": [5, 0] })).unwrap();
    s.undo().unwrap();
    assert_eq!(x(&s, line), MOVES as f64);
    assert_eq!(s.kdm_resets(), 0);
}

#[test]
fn a_collaborators_edit_stays_through_every_undo() {
    let (mut s, line) = moved();
    collaborators_circle(&mut s);
    assert_eq!(undo_all(&mut s, line), KEPT);
    assert_eq!((circles(&s), s.undo().unwrap()), (1, None), "the collaborator's circle stays");
    assert_holds(&s, "at the end of the history");
}

/// The person's history and the agents' are kept apart: one that has come to its end leaves the
/// other what it had, before a collaborator's edit and after.
#[test]
fn each_history_ends_by_itself() {
    let agent = Origin::agent("test");
    let mut s = Session::new();
    s.execute_as("circle.add", &json!({ "center": [40, 10], "radius": 3 }), &agent).unwrap();
    let line = s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap()["ids"][0].as_str().unwrap().to_owned();
    for _ in 0..MOVES {
        s.execute("object.move", &json!({ "ids": [line], "delta": [1, 0] })).unwrap();
    }
    let line = Handle::parse_hex(&line).unwrap();
    assert_eq!(undo_all(&mut s, line), KEPT);
    collaborators_circle(&mut s);
    assert!(!s.can_undo_in(UndoScope::Person) && s.can_undo_in(UndoScope::Agent));
    s.undo_in(UndoScope::Agent).unwrap();
    assert_eq!((circles(&s), x(&s, line)), (1, (MOVES - KEPT) as f64), "the agent's circle goes, nothing else");
    s.redo_in(UndoScope::Agent).unwrap();
    assert_eq!(circles(&s), 2);
    // An agent's new step takes no redo of the person's.
    s.execute_as("circle.add", &json!({ "center": [60, 10], "radius": 3 }), &agent).unwrap();
    assert!(s.can_redo_in(UndoScope::Person));
    s.redo_in(UndoScope::Person).unwrap();
    assert_eq!((circles(&s), x(&s, line)), (3, (MOVES - KEPT + 1) as f64));
    assert_holds(&s, "after both");
}

/// A LINE an agent's command ran in the middle of, taken back by the person, stays taken back
/// through every undo of the agent's: its step's own snapshot has the LINE's first segment.
#[test]
fn an_agents_undo_brings_nothing_back_the_person_took_back() {
    let agent = Origin::agent("test");
    let mut s = Session::new();
    for text in ["line", "0,0", "10,0"] {
        s.cmdline(text).unwrap();
    }
    s.execute_as("circle.add", &json!({ "center": [20, 10], "radius": 3 }), &agent).unwrap();
    for text in ["20,0", ""] {
        s.cmdline(text).unwrap();
    }
    assert_eq!(lines(&s), 2);
    s.undo_in(UndoScope::Person).unwrap();
    assert_eq!((lines(&s), circles(&s)), (0, 1));
    for i in 0..KEPT {
        s.execute_as("circle.add", &json!({ "center": [i, 30], "radius": 1 }), &agent).unwrap();
    }
    let mut taken = 0;
    while s.can_undo_in(UndoScope::Agent) {
        s.undo_in(UndoScope::Agent).unwrap();
        taken += 1;
        assert!(taken <= KEPT);
        assert_eq!((lines(&s), circles(&s)), (0, 1 + KEPT - taken));
    }
    assert_eq!(taken, KEPT, "the first circle is a step older than those kept");
    assert_holds(&s, "after every undo of the agent's");
    s.redo_in(UndoScope::Person).unwrap();
    assert_eq!(lines(&s), 2, "the LINE is the person's to redo");
}

/// The view the person gives a viewport after an agent's step is a step of neither: the agent's
/// Undo takes its own back, the person's their own, and the view stays.
#[test]
fn the_view_of_a_viewport_stays_through_undo() {
    let mut s = Session::new();
    s.new_drawing(true);
    s.viewport_px = (1600.0, 900.0);
    s.execute("line.add", &json!({ "points": [[0, 0], [1000, 0]] })).unwrap();
    s.execute("layout.set", &json!({ "name": "Layout1" })).unwrap();
    let viewport = s.execute("viewport.add", &json!({ "p1": [20, 20], "p2": [120, 100] })).unwrap()["viewports"][0].as_str().unwrap().to_owned();
    s.execute("viewport.modelSpace", &json!({ "id": viewport })).unwrap();
    s.execute("line.add", &json!({ "points": [[0, 5], [1000, 5]] })).unwrap();
    s.execute_as("circle.add", &json!({ "center": [20, 10], "radius": 3 }), &Origin::agent("test")).unwrap();
    let view = |s: &Session| {
        let (_, viewport) = s.state().unwrap().active_viewport().expect("the viewport");
        (viewport.view_center, viewport.view_height)
    };
    let was = view(&s);
    s.cmdline("zoom 2x").unwrap();
    let zoomed = view(&s);
    assert_ne!(zoomed, was);
    s.undo_in(UndoScope::Person).unwrap();
    assert_eq!((lines(&s), circles(&s), view(&s)), (1, 1, zoomed), "the person's line goes");
    assert!(s.can_undo_in(UndoScope::Agent));
    s.undo_in(UndoScope::Agent).unwrap();
    assert_eq!((lines(&s), circles(&s), view(&s)), (1, 0, zoomed), "the agent's circle goes");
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
    comment(&mut s, json!({ "page": "Sheet", "point": { "x": 5, "y": 5 } }), "A title here");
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

/// A drawing that has left its KDM state goes back by its own snapshots, all of them, until the
/// next edit gives it another, which holds the steps from then on.
#[test]
fn a_drawing_without_a_kdm_state_goes_back_by_its_own_snapshots() {
    let (mut s, line) = moved();
    s.doc_mut()
        .unwrap()
        .modify_entity(line, |e| {
            if let EntityKind::Line(l) = &mut e.kind {
                l.b.x = f64::NAN
            }
        })
        .unwrap();
    s.sync_kdm();
    assert!(s.kdm().is_none(), "the state is left");
    for left in (0..MOVES).rev() {
        assert!(s.can_undo_in(UndoScope::Person), "{left}");
        s.undo().unwrap();
        assert_eq!(x(&s, line), left as f64);
    }
    s.redo().unwrap();
    assert_eq!(x(&s, line), 1.0);
    s.execute("object.move", &json!({ "ids": [line.hex()], "delta": [5, 0] })).unwrap();
    assert!(s.kdm().is_some(), "the next state");
    s.undo().unwrap();
    assert_eq!((x(&s, line), s.can_undo_in(UndoScope::Person)), (1.0, false), "the older steps are not the new state's");
    assert_holds(&s, "after the undo");
}

/// Makes the drawing leave its KDM state: a number that is not finite is one it refuses to hold.
fn leave_kdm_state(s: &mut Session, line: Handle) {
    s.doc_mut()
        .unwrap()
        .modify_entity(line, |e| {
            if let EntityKind::Line(l) = &mut e.kind {
                l.b.x = f64::NAN
            }
        })
        .unwrap();
    s.sync_kdm();
    assert!(s.kdm().is_none(), "the state is left");
}

fn line_at_0(s: &mut Session) -> Handle {
    let line = s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    Handle::parse_hex(line["ids"][0].as_str().unwrap()).unwrap()
}

fn move_by_1(s: &mut Session, line: Handle) {
    s.execute("object.move", &json!({ "ids": [line.hex()], "delta": [1, 0] })).unwrap();
}

/// The snapshots from before a collaborator's edit do not have it: going back to one took it out of
/// the drawing.
#[test]
fn a_drawing_without_a_kdm_state_keeps_what_a_collaborator_did() {
    let mut s = Session::new();
    let line = line_at_0(&mut s);
    move_by_1(&mut s, line);
    collaborators_circle(&mut s);
    move_by_1(&mut s, line);
    leave_kdm_state(&mut s, line);
    // The move since then goes back, and forth.
    s.undo().unwrap();
    assert_eq!((x(&s, line), circles(&s)), (1.0, 1));
    s.redo().unwrap();
    assert_eq!((x(&s, line), circles(&s)), (2.0, 1));
    s.undo().unwrap();
    // The steps from before the collaborator's circle do not.
    assert!(!s.can_undo_in(UndoScope::Person), "its snapshot has no circle");
    assert_eq!(s.undo().unwrap(), None);
    assert_eq!((x(&s, line), circles(&s)), (1.0, 1), "the collaborator's circle stays");
}

/// A running command's snapshot is from before it started: what a collaborator or an agent did while
/// it ran is not in it.
#[test]
fn a_command_others_worked_beside_does_not_go_back_without_a_kdm_state() {
    let agent = |s: &mut Session| {
        s.execute_as("circle.add", &json!({ "center": [20, 10], "radius": 3 }), &Origin::agent("test")).unwrap();
    };
    for (who, beside) in [("a collaborator", collaborators_circle as fn(&mut Session)), ("an agent", agent as fn(&mut Session))] {
        let mut s = Session::new();
        let line = line_at_0(&mut s);
        for text in ["line", "0,5", "10,5"] {
            s.cmdline(text).unwrap();
        }
        beside(&mut s);
        for text in ["20,5", ""] {
            s.cmdline(text).unwrap();
        }
        assert_eq!((lines(&s), circles(&s)), (3, 1), "{who}");
        leave_kdm_state(&mut s, line);
        assert!(!s.can_undo_in(UndoScope::Person), "{who}: the LINE's snapshot has no circle");
        s.undo_in(UndoScope::Person).unwrap();
        assert_eq!((lines(&s), circles(&s)), (3, 1), "{who}");
    }
}

/// The person's history and the agents' are two: a snapshot of one has what the other took back
/// since, or lacks what it added.
#[test]
fn a_drawing_without_a_kdm_state_keeps_what_the_other_scope_did() {
    let agent = Origin::agent("test");
    let circle = |s: &mut Session, x: i32, origin: &Origin| s.execute_as("circle.add", &json!({ "center": [x, 10], "radius": 3 }), origin).unwrap();
    // The person took a circle back under the agent's.
    let mut s = Session::new();
    let line = line_at_0(&mut s);
    circle(&mut s, 20, &Origin::person("person:local"));
    circle(&mut s, 40, &agent);
    s.undo_in(UndoScope::Person).unwrap();
    let agents = s.doc().unwrap().model.iter().find(|e| matches!(e.kind, EntityKind::Circle(_))).unwrap().handle;
    leave_kdm_state(&mut s, line);
    assert!(!s.can_undo_in(UndoScope::Agent), "its snapshot has the circle the person took back");
    s.undo_in(UndoScope::Agent).unwrap();
    assert!(circles(&s) == 1 && s.doc().unwrap().entity(agents).is_some(), "the agent's circle stays, the person's does not come back");
    // The person went on after the agent's undo.
    let mut s = Session::new();
    let line = line_at_0(&mut s);
    circle(&mut s, 40, &agent);
    s.undo_in(UndoScope::Agent).unwrap();
    move_by_1(&mut s, line);
    leave_kdm_state(&mut s, line);
    assert!(!s.can_redo_in(UndoScope::Agent), "its snapshot has the line where it was");
    s.redo_in(UndoScope::Agent).unwrap();
    assert_eq!((x(&s, line), circles(&s)), (1.0, 0), "the person's move stays");
}
