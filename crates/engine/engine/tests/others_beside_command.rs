//! What others do to a drawing while the person's interactive command runs stays when that command
//! is refused in the end (a locked layer, coordinates too large, an internal error: the last is
//! tested in `guard.rs`), takes one of its own steps back, or draws nothing. Only the command's own
//! edits go back, and the person's history has none of the others'.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_engine::doc::{EntityKind, Handle};
use kition_cad_engine::{Origin, Session, UndoScope};
use serde_json::{Value, json};

/// Who changes the drawing beside the person's command.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    /// An agent, with a command on the same session.
    Agent,
    /// A colleague, whose changes come in from another session.
    Colleague,
}

const BOTH: [By; 2] = [By::Agent, By::Colleague];

/// The person's session and a colleague's on the same drawing.
struct Room {
    person: Session,
    colleague: Session,
}

impl Room {
    fn new(mut person: Session) -> Self {
        let mut colleague = Session::empty();
        colleague.open_snapshot(&person.snapshot().unwrap()).unwrap();
        Self { person, colleague }
    }

    /// `by` runs `commands` on the drawing.
    fn others(&mut self, by: By, commands: &[(&str, Value)]) {
        match by {
            By::Agent => {
                for (id, params) in commands {
                    self.person.execute_as(id, params, &Origin::agent("test")).unwrap();
                }
            }
            By::Colleague => {
                // The colleague has what the person's command drew so far: their changes follow it.
                self.person.preview_state().unwrap();
                let since = self.colleague.version().unwrap();
                self.colleague.import_changes(&self.person.export_changes(&since).unwrap()).unwrap();
                let since = self.colleague.version().unwrap();
                for (id, params) in commands {
                    self.colleague.execute(id, params).unwrap();
                }
                let changes = self.colleague.export_changes(&since).unwrap();
                self.person.import_changes(&changes).unwrap();
            }
        }
    }

    fn circle(&mut self, by: By) {
        self.others(by, &[("circle.add", json!({ "center": [20, 30], "radius": 3 }))]);
    }

    fn typed(&mut self, lines: &[&str]) {
        for text in lines {
            self.person.cmdline(text).unwrap();
        }
    }

    /// The command ended with nothing of its own left: the others' circle is there, the person's
    /// history is `history` as before the command, and Undo takes its last step back, not theirs.
    fn assert_only_theirs(&mut self, history: &[String], what: &str) {
        let s = &mut self.person;
        assert!(s.running.is_none(), "{what}: {}", s.prompt_text());
        assert_eq!(circles(s), 1, "{what}: the others' circle stays");
        assert_holds(s, what);
        assert_eq!(steps(s), history, "{what}: the command left no step");
        assert_eq!(s.undo_in(UndoScope::Person).unwrap(), history.last().cloned(), "{what}: Undo takes the step before the command");
        assert_eq!(circles(s), 1, "{what}: and not the others' circle");
        assert_holds(s, what);
        assert_eq!(s.kdm_resets(), 0, "{what}: the drawing keeps its KDM state");
    }
}

/// The circles of radius 3: the others' ([`Room::circle`]).
fn circles(s: &Session) -> usize {
    s.doc().unwrap().model.iter().filter(|e| matches!(&e.kind, EntityKind::Circle(c) if c.radius == 3.0)).count()
}

/// The labels of the person's undo steps.
fn steps(s: &Session) -> Vec<String> {
    s.state().unwrap().undo.iter().filter(|u| u.scope == UndoScope::Person).map(|u| u.label.clone()).collect()
}

fn ends(s: &Session, line: &str) -> [(f64, f64); 2] {
    match &s.doc().unwrap().entity(Handle::parse_hex(line).unwrap()).expect("the line").kind {
        EntityKind::Line(l) => [(l.a.x, l.a.y), (l.b.x, l.b.y)],
        other => panic!("{other:?}"),
    }
}

/// The drawing is what its KDM state holds: what a save and a colleague get.
fn assert_holds(s: &Session, what: &str) {
    let held = kdm_model::read_document(s.kdm().unwrap().kdm_state()).unwrap().0;
    assert_eq!(kdm_model::canonical(s.doc().unwrap()), kdm_model::canonical(&held), "{what}");
}

fn line(s: &mut Session, points: [[f64; 2]; 2]) -> String {
    s.execute("line.add", &json!({ "points": points })).unwrap()["ids"][0].as_str().unwrap().to_owned()
}

/// Two lines that meet at 10,0 and are kept together there, the second on a locked layer.
fn held_together() -> (Session, [String; 2]) {
    let mut s = Session::new();
    s.execute("layer.add", &json!({ "name": "Held" })).unwrap();
    let free = line(&mut s, [[0.0, 0.0], [10.0, 0.0]]);
    s.execute("layer.setCurrent", &json!({ "name": "Held" })).unwrap();
    let held = line(&mut s, [[10.0, 0.0], [20.0, 0.0]]);
    s.execute("constraint.coincident", &json!({ "id1": free, "p1": "end", "id2": held, "p2": "start" })).unwrap();
    s.execute("layer.setCurrent", &json!({ "name": "0" })).unwrap();
    s.execute("layer.set", &json!({ "name": "Held", "locked": true })).unwrap();
    (s, [free, held])
}

/// The move takes the line on the locked layer with it, which shows only when the constraints are
/// solved at the end of the command.
#[test]
fn a_move_refused_for_a_locked_layer_keeps_what_others_did() {
    for by in BOTH {
        let (s, [free, held]) = held_together();
        let mut room = Room::new(s);
        let history = steps(&room.person);
        room.person.set_selection(vec![Handle::parse_hex(&free).unwrap()]);
        room.typed(&["move", "0,0"]);
        room.circle(by);
        room.typed(&["2,3"]);
        assert!(room.person.log.iter().any(|l| l.contains("locked layer")), "{by:?}: {:?}", room.person.log);
        assert_eq!(ends(&room.person, &free), [(0.0, 0.0), (10.0, 0.0)], "{by:?}: the move is taken back");
        assert_eq!(ends(&room.person, &held), [(10.0, 0.0), (20.0, 0.0)], "{by:?}");
        room.assert_only_theirs(&history, &format!("a move refused, beside a circle by {by:?}"));
    }
}

/// A line far out, where moving it by as much again gives infinite coordinates.
fn far_out() -> (Session, String) {
    let mut s = Session::new();
    let far = line(&mut s, [[0.0, 0.0], [10.0, 0.0]]);
    s.execute("object.move", &json!({ "ids": [far], "delta": [1e308, 1e308] })).unwrap();
    (s, far)
}

#[test]
fn a_move_refused_for_its_coordinates_keeps_what_others_did() {
    for by in BOTH {
        let (s, far) = far_out();
        let mut room = Room::new(s);
        let history = steps(&room.person);
        let before = ends(&room.person, &far);
        room.typed(&["move", "all", "", "0,0"]);
        room.circle(by);
        room.typed(&["1e308,1e308"]);
        assert!(room.person.log.iter().any(|l| l.contains("too large")), "{by:?}: {:?}", room.person.log);
        assert_eq!(ends(&room.person, &far), before, "{by:?}: the move is taken back");
        room.assert_only_theirs(&history, &format!("a move refused, beside a circle by {by:?}"));
    }
}

/// COPY makes a copy at every point: one that is fine, before and after the others' change, and one
/// too far out, before or after it too. All of its copies go, none of the others' work.
#[test]
fn copies_refused_for_their_coordinates_go_and_what_others_did_stays() {
    /// The points typed before and after the others' change.
    const POINTS: [(&[&str], &[&str]); 4] = [
        (&["5,5"], &["1e308,1e308"]),
        (&["5,5", "6,6"], &["7,7", "1e308,1e308"]),
        (&["1e308,1e308"], &[]),
        (&["5,5", "1e308,1e308"], &["1e308,1e308"]),
    ];
    for by in BOTH {
        for (before, after) in POINTS {
            let what = format!("copies {before:?}, a circle by {by:?}, copies {after:?}");
            let mut room = Room::new(far_out().0);
            let history = steps(&room.person);
            room.typed(&["copy", "all", "", "0,0"]);
            room.typed(before);
            room.circle(by);
            room.typed(after);
            room.typed(&[""]);
            assert!(room.person.log.iter().any(|l| l.contains("too large")), "{what}: {:?}", room.person.log);
            assert_eq!(room.person.doc().unwrap().model.len(), 2, "{what}: the line and the others' circle");
            room.assert_only_theirs(&history, &what);
        }
    }
}

/// A command that ends or is cancelled with nothing drawn has nothing to undo, whatever came in
/// while it ran.
#[test]
fn a_command_that_draws_nothing_leaves_no_step_beside_what_others_did() {
    for by in BOTH {
        for end in ["enter", "cancel"] {
            let (s, _) = held_together();
            let mut room = Room::new(s);
            let history = steps(&room.person);
            room.typed(&["line", "0,20"]);
            room.circle(by);
            match end {
                "enter" => room.typed(&[""]),
                _ => room.person.cancel(),
            }
            room.assert_only_theirs(&history, &format!("LINE with one point, {end}, beside a circle by {by:?}"));
        }
    }
}

/// Others may unlock the layer, change what is on it and lock it again: that is no change of the
/// command's, which goes on.
#[test]
fn what_others_changed_on_a_locked_layer_does_not_refuse_the_command() {
    for by in BOTH {
        let (mut s, _) = held_together();
        s.execute("layer.add", &json!({ "name": "Notes" })).unwrap();
        let other = line(&mut s, [[0.0, 50.0], [10.0, 50.0]]);
        s.execute("object.setProperties", &json!({ "ids": [other], "layer": "Notes" })).unwrap();
        s.execute("layer.set", &json!({ "name": "Notes", "locked": true })).unwrap();
        let mut room = Room::new(s);
        let history = steps(&room.person);
        room.typed(&["line", "0,20", "10,20"]);
        room.others(
            by,
            &[
                ("layer.set", json!({ "name": "Notes", "locked": false })),
                ("object.move", json!({ "ids": [other], "delta": [0, 5] })),
                ("layer.set", json!({ "name": "Notes", "locked": true })),
            ],
        );
        room.typed(&["10,30", ""]);
        let s = &mut room.person;
        assert!(!s.log.iter().any(|l| l.contains("locked layer")), "{by:?}: {:?}", s.log);
        assert_eq!(ends(s, &other), [(0.0, 55.0), (10.0, 55.0)], "{by:?}: their move stays");
        assert_eq!(s.doc().unwrap().model.len(), 5, "{by:?}: both segments are drawn");
        assert_eq!(steps(s).len(), history.len() + 1, "{by:?}: the LINE is one step");
        assert_eq!(s.undo_in(UndoScope::Person).unwrap().as_deref(), Some("Line"), "{by:?}");
        assert_eq!(s.doc().unwrap().model.len(), 3, "{by:?}: which takes both segments back");
        assert_eq!(ends(s, &other), [(0.0, 55.0), (10.0, 55.0)], "{by:?}: and not their move");
        assert_holds(s, "after the undo");
        assert_eq!(s.kdm_resets(), 0);
    }
}

/// The Undo option inside TRIM, OFFSET and FILLET puts the drawing back as it was before the last
/// object: not when others changed it since, which it would take back too.
#[test]
fn the_undo_option_inside_a_command_keeps_what_others_did() {
    for by in BOTH {
        for start in ["trim -3,0", "offset 2 5,0 5,1", "fillet R 1 M 5,0 10,5"] {
            let what = format!("{start}, beside a circle by {by:?}");
            let mut s = Session::new();
            line(&mut s, [[0.0, -5.0], [0.0, 5.0]]);
            line(&mut s, [[-5.0, 0.0], [10.0, 0.0]]);
            line(&mut s, [[10.0, 0.0], [10.0, 10.0]]);
            let mut room = Room::new(s);
            let (history, before) = (steps(&room.person), kdm_model::canonical(room.person.doc().unwrap()));
            room.typed(&[start]);
            let made = kdm_model::canonical(room.person.doc().unwrap());
            assert_ne!(made, before, "{what}: {:?}", room.person.log);
            room.circle(by);
            room.typed(&["u"]);
            assert_eq!(circles(&room.person), 1, "{what}: the others' circle stays");
            assert!(room.person.log.iter().any(|l| l.contains("Others changed the drawing")), "{what}: {:?}", room.person.log);
            // One of its own after that is taken back as ever.
            if start.starts_with("offset") {
                let objects = room.person.doc().unwrap().model.len();
                room.typed(&["5,0 5,-1"]);
                assert_eq!(room.person.doc().unwrap().model.len(), objects + 1, "{what}");
                room.typed(&["u"]);
                assert_eq!(room.person.doc().unwrap().model.len(), objects, "{what}");
            }
            room.typed(&[""]);
            assert!(room.person.running.is_none(), "{what}: {}", room.person.prompt_text());
            assert_holds(&room.person, &what);
            assert_eq!(steps(&room.person).len(), history.len() + 1, "{what}: the command is one step");
            room.person.undo_in(UndoScope::Person).unwrap();
            assert_eq!(circles(&room.person), 1, "{what}: Undo keeps the circle");
            assert_eq!(room.person.doc().unwrap().model.len(), 4, "{what}: and takes the command back");
            assert_eq!(room.person.kdm_resets(), 0, "{what}");
        }
    }
}
