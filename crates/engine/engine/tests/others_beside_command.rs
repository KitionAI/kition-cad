//! What others do to a drawing while the person's interactive command runs stays when that command
//! is refused (a locked layer, coordinates too large, an internal error: the last is tested in
//! `guard.rs`), takes one of its own steps back, or draws nothing. Only the command's own edits go
//! back, and the person's history has none of the others'. A refused command ends.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_engine::doc::{Drawing, Entity, EntityKind, Handle};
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

    /// The command ended with nothing of its own left: the drawing is `before` with the others'
    /// circle, the person's history is `history` as before the command, and Undo takes its last step
    /// back, not theirs.
    fn assert_only_theirs(&mut self, before: &Drawing, history: &[String], what: &str) {
        let s = &mut self.person;
        assert!(s.running.is_none(), "{what}: {}", s.prompt_text());
        assert_eq!(circles(s), 1, "{what}: the others' circle stays");
        let mut expected = before.clone();
        expected.model.push(theirs(s).clone());
        assert_eq!(kdm_model::canonical(s.doc().unwrap()), kdm_model::canonical(&expected), "{what}: and all else is as it was");
        assert_holds(s, what);
        assert_eq!(steps(s), history, "{what}: the command left no step");
        assert_eq!(s.undo_in(UndoScope::Person).unwrap(), history.last().cloned(), "{what}: Undo takes the step before the command");
        assert_eq!(circles(s), 1, "{what}: and not the others' circle");
        assert_holds(s, what);
        assert_eq!(s.kdm_resets(), 0, "{what}: the drawing keeps its KDM state");
    }
}

/// A circle of radius 3: the others' ([`Room::circle`]).
fn is_theirs(e: &Entity) -> bool {
    matches!(&e.kind, EntityKind::Circle(c) if c.radius == 3.0)
}

fn circles(s: &Session) -> usize {
    s.doc().unwrap().model.iter().filter(|e| is_theirs(e)).count()
}

fn theirs(s: &Session) -> &Entity {
    s.doc().unwrap().model.iter().find(|e| is_theirs(e)).expect("the others' circle")
}

/// What the command line said when it refused the last command.
fn refusal(s: &Session) -> &str {
    s.log.iter().rev().find(|l| l.contains("too large") || l.contains("locked layer")).map_or("", String::as_str)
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
        let (before, history) = (room.person.doc().unwrap().clone(), steps(&room.person));
        room.person.set_selection(vec![Handle::parse_hex(&free).unwrap()]);
        room.typed(&["move", "0,0"]);
        room.circle(by);
        room.typed(&["2,3"]);
        assert!(room.person.log.iter().any(|l| l.contains("locked layer")), "{by:?}: {:?}", room.person.log);
        assert_eq!(ends(&room.person, &free), [(0.0, 0.0), (10.0, 0.0)], "{by:?}: the move is taken back");
        assert_eq!(ends(&room.person, &held), [(10.0, 0.0), (20.0, 0.0)], "{by:?}");
        room.assert_only_theirs(&before, &history, &format!("a move refused, beside a circle by {by:?}"));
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
        let (before, history) = (room.person.doc().unwrap().clone(), steps(&room.person));
        let at = ends(&room.person, &far);
        room.typed(&["move", "all", "", "0,0"]);
        room.circle(by);
        room.typed(&["1e308,1e308"]);
        assert!(room.person.log.iter().any(|l| l.contains("too large")), "{by:?}: {:?}", room.person.log);
        assert_eq!(ends(&room.person, &far), at, "{by:?}: the move is taken back");
        room.assert_only_theirs(&before, &history, &format!("a move refused, beside a circle by {by:?}"));
    }
}

/// COPY makes a copy at every point: some that are fine, before and after the others' change, and
/// one too far out. All of its copies go, none of the others' work, and the command ends.
#[test]
fn copies_refused_for_their_coordinates_go_and_what_others_did_stays() {
    /// The points typed before and after the others' change.
    const POINTS: [(&[&str], &[&str]); 3] = [(&[], &["1e308,1e308"]), (&["5,5"], &["1e308,1e308"]), (&["5,5", "6,6"], &["7,7", "1e308,1e308"])];
    for by in BOTH {
        for (first, then) in POINTS {
            let what = format!("copies {first:?}, a circle by {by:?}, copies {then:?}");
            let mut room = Room::new(far_out().0);
            let (before, history) = (room.person.doc().unwrap().clone(), steps(&room.person));
            room.typed(&["copy", "all", "", "0,0"]);
            room.typed(first);
            room.circle(by);
            room.typed(then);
            let said = refusal(&room.person);
            assert!(said.contains("too large") && said.ends_with("Nothing was changed"), "{what}: {said}");
            room.assert_only_theirs(&before, &history, &what);
        }
    }
}

/// A command written to the KDM state as it goes (its preview is) and refused after more steps than
/// the KDM state keeps: they are one step there, and all of it goes back.
#[test]
fn a_command_of_many_steps_goes_back_whole() {
    for by in [None, Some(By::Agent), Some(By::Colleague)] {
        let what = format!("120 copies, a circle by {by:?}");
        let mut room = Room::new(far_out().0);
        let (before, history) = (room.person.doc().unwrap().clone(), steps(&room.person));
        room.typed(&["copy", "all", "", "0,0"]);
        for i in 1..=120 {
            room.typed(&[format!("{i},5").as_str()]);
            room.person.preview_state().unwrap();
            if let Some(by) = by.filter(|_| i == 60) {
                room.circle(by);
            }
        }
        room.typed(&["1e308,1e308"]);
        let said = refusal(&room.person);
        assert!(said.ends_with("Nothing was changed"), "{what}: {said}");
        if by.is_some() {
            room.assert_only_theirs(&before, &history, &what);
        } else {
            let s = &room.person;
            assert_eq!(kdm_model::canonical(s.doc().unwrap()), kdm_model::canonical(&before), "{what}");
            assert_holds(s, &what);
            assert_eq!(steps(s), history, "{what}");
        }
    }
}

/// Others who work beside a command again and again, more often than the KDM state keeps steps: it
/// has not all of the command's any more. What cannot be taken back stays, and the refusal says so.
#[test]
fn a_refusal_says_when_something_of_the_command_stays() {
    let mut room = Room::new(far_out().0);
    room.typed(&["copy", "all", "", "0,0"]);
    for i in 1..=102 {
        room.typed(&[format!("{i},5").as_str()]);
        room.others(By::Agent, &[("circle.add", json!({ "center": [i, 30], "radius": 3 }))]);
    }
    room.typed(&["1e308,1e308"]);
    let s = &mut room.person;
    assert!(s.running.is_none());
    assert_eq!(circles(s), 102, "the others' circles stay");
    let copies = s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Line(_))).count() - 1;
    let said = refusal(s);
    assert!(copies == 2 && said.contains("could not be taken back and stays"), "{copies} copies: {said}");
    assert_holds(s, "after the refusal");
    assert!(!s.can_undo_in(UndoScope::Person), "no Undo is offered that takes them back");
    assert_eq!(s.kdm_resets(), 0);
}

/// OFFSET Multiple whose next copy is too far out: the command ends with its own Undo, which would
/// have put back the copies the refusal took.
#[test]
fn a_refused_command_ends_with_its_undo_option() {
    let mut s = Session::new();
    line(&mut s, [[0.0, 0.0], [10.0, 0.0]]);
    let before = kdm_model::canonical(s.doc().unwrap());
    for text in ["offset", "1e308", "5,0", "m", "5,1"] {
        s.cmdline(text).unwrap();
    }
    assert_eq!(s.doc().unwrap().model.len(), 2, "{:?}", s.log);
    s.cmdline("5,1.5e308").unwrap();
    assert!(refusal(&s).ends_with("Nothing was changed"), "{:?}", s.log);
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(kdm_model::canonical(s.doc().unwrap()), before);
    assert_holds(&s, "after the refusal");
    assert_eq!(s.undo_in(UndoScope::Person).unwrap().as_deref(), Some("Line"), "Undo takes the step before the command");
}

/// A command of the same history beside the running one (the same person's from a panel, or one run
/// for another person): what the running command drew until then is a step of its own, below that
/// command's. A refusal later takes back what came after, keeps both and says so.
#[test]
fn a_command_of_the_same_history_parts_the_running_one() {
    for who in ["person:local", "user:42"] {
        for refused in [true, false] {
            let what = format!("a circle by {who}, then a copy, refused: {refused}");
            let (mut s, line) = far_out();
            let history = steps(&s);
            for text in ["copy", "all", "", "0,0", "5,5"] {
                s.cmdline(text).unwrap();
            }
            let first = s.doc().unwrap().model.last().unwrap().clone();
            s.execute_as("circle.add", &json!({ "center": [20, 30], "radius": 3 }), &Origin::person(who)).unwrap();
            let both = kdm_model::canonical(s.doc().unwrap());
            assert!(s.running.is_some(), "{what}: COPY goes on");
            s.cmdline(if refused { "1e308,1e308" } else { "6,6" }).unwrap();
            let mut names = [&history[..], &["Copy".to_owned(), "Circle".to_owned()]].concat();
            if refused {
                assert!(refusal(&s).contains("What it drew before the change made beside it stays"), "{what}: {:?}", s.log);
                assert!(s.running.is_none(), "{what}");
            } else {
                s.cmdline("").unwrap();
                names.push("Copy".to_owned());
                assert_eq!(steps(&s), names, "{what}");
                assert_eq!(s.doc().unwrap().model.len(), 4, "{what}");
                assert_eq!(s.undo_in(UndoScope::Person).unwrap().as_deref(), Some("Copy"), "{what}: the copy made after the circle");
                names.pop();
            }
            assert_eq!(steps(&s), names, "{what}");
            assert_eq!(kdm_model::canonical(s.doc().unwrap()), both, "{what}: the first copy and the circle are as they were");
            assert_holds(&s, &what);
            assert_eq!(s.undo_in(UndoScope::Person).unwrap().as_deref(), Some("Circle"), "{what}");
            assert_eq!(circles(&s), 0, "{what}: the circle goes");
            assert_eq!(s.doc().unwrap().entity(first.handle), Some(&first), "{what}: the copy stays");
            assert_eq!(s.undo_in(UndoScope::Person).unwrap().as_deref(), Some("Copy"), "{what}");
            let left: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
            assert_eq!(left, [line], "{what}: then the copy goes too");
            assert_holds(&s, &what);
            assert_eq!(s.kdm_resets(), 0, "{what}");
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
            let (before, history) = (room.person.doc().unwrap().clone(), steps(&room.person));
            room.typed(&["line", "0,20"]);
            room.circle(by);
            match end {
                "enter" => room.typed(&[""]),
                _ => room.person.cancel(),
            }
            room.assert_only_theirs(&before, &history, &format!("LINE with one point, {end}, beside a circle by {by:?}"));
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
            assert!(room.person.log.iter().any(|l| l.contains("Something else changed the drawing")), "{what}: {:?}", room.person.log);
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

/// PEDIT, SPLINEDIT, LENGTHEN and TEXTEDIT put the object back as it was before their last edit: not
/// when others changed it since, whose move would go too.
#[test]
fn the_undo_option_of_an_editing_command_keeps_what_others_did() {
    let vertices = json!({ "vertices": [[0, 0], [10, 0], [10, 10]] });
    let commands = [
        ("polyline.add", vertices.clone(), vec!["pedit", "5,0", "w", "2"]),
        ("spline.add", json!({ "control": [[0, 0], [2, 3], [4, 0], [6, 3]] }), vec!["splinedit", "0,0", "r"]),
        ("line.add", json!({ "points": [[0, 0], [10, 0]] }), vec!["lengthen", "de", "2", "9,0"]),
        ("text.add", json!({ "at": [0, 0], "height": 2, "text": "A" }), vec!["textedit", "0.5,0.5", "B"]),
    ];
    for by in BOTH {
        for (command, params, typed) in &commands {
            let what = format!("{typed:?}, the object moved by {by:?}");
            let mut s = Session::new();
            s.execute(command, params).unwrap();
            let object = s.doc().unwrap().model.last().unwrap().handle;
            let mut room = Room::new(s);
            let before = room.person.doc().unwrap().entity(object).unwrap().clone();
            room.typed(typed);
            assert_ne!(room.person.doc().unwrap().entity(object), Some(&before), "{what}: {:?}", room.person.log);
            room.others(by, &[("object.move", json!({ "ids": [object.hex()], "delta": [0, 5] }))]);
            let moved = kdm_model::canonical(room.person.doc().unwrap());
            room.typed(&["u"]);
            assert_eq!(kdm_model::canonical(room.person.doc().unwrap()), moved, "{what}: their move stays");
            assert!(room.person.log.iter().any(|l| l.contains("Something else changed the drawing")), "{what}: {:?}", room.person.log);
            room.person.cancel();
            assert_holds(&room.person, &what);
        }
        // Decurve goes back to the vertices PEDIT started with, unless others moved them.
        let mut s = Session::new();
        s.execute("polyline.add", &vertices).unwrap();
        let object = s.doc().unwrap().model.last().unwrap().handle;
        let mut room = Room::new(s);
        room.typed(&["pedit", "5,0"]);
        room.others(by, &[("object.move", json!({ "ids": [object.hex()], "delta": [0, 5] }))]);
        room.typed(&["d", ""]);
        let EntityKind::LwPolyline(p) = &room.person.doc().unwrap().entity(object).unwrap().kind else { panic!("a polyline") };
        let at: Vec<(f64, f64)> = p.vertices.iter().map(|v| (v.p.x, v.p.y)).collect();
        assert_eq!(at, [(0.0, 5.0), (10.0, 5.0), (10.0, 15.0)], "moved by {by:?}");
    }
}
