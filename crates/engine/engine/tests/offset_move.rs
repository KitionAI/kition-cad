//! OFFSET Erase/Layer/Multiple/Undo and the MOVE/COPY Displacement option at the command line.

use kition_cad_engine::Session;
use kition_cad_engine::doc::EntityKind;
use serde_json::json;

/// Every line as ((ax, ay), (bx, by), layer), sorted by the first y.
fn lines(s: &Session) -> Vec<((f64, f64), (f64, f64), String)> {
    let mut v: Vec<_> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| if let EntityKind::Line(l) = &e.kind { Some(((l.a.x, l.a.y), (l.b.x, l.b.y), e.common.layer.clone())) } else { None })
        .collect();
    v.sort_by(|a, b| a.0.1.total_cmp(&b.0.1).then(a.0.0.total_cmp(&b.0.0)));
    v
}

fn one_line() -> Session {
    let mut s = Session::new();
    s.cmdline("LINE 0,0 10,0").unwrap();
    s.cmdline("").unwrap();
    s
}

fn l(a: (f64, f64), b: (f64, f64), layer: &str) -> ((f64, f64), (f64, f64), String) {
    (a, b, layer.to_string())
}

#[test]
fn offset_erase_source() {
    let mut s = one_line();
    s.script("OFFSET E Y 2 5,0 5,1\n\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((0.0, 2.0), (10.0, 2.0), "0")]);
    // The choice is remembered: the next OFFSET erases the source too, until No.
    s.script("OFFSET 2 5,2 5,3\n\n").unwrap();
    assert_eq!(lines(&s), vec![l((0.0, 4.0), (10.0, 4.0), "0")]);
    s.script("OFFSET E N 2 5,4 5,5\n\n").unwrap();
    assert_eq!(lines(&s).len(), 2);
}

#[test]
fn offset_layer_current() {
    let mut s = one_line();
    s.execute("layer.add", &json!({ "name": "Other", "current": true })).unwrap();
    s.script("OFFSET L C 2 5,0 5,1\n\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((0.0, 0.0), (10.0, 0.0), "0"), l((0.0, 2.0), (10.0, 2.0), "Other")]);
    // Source (the default) keeps the source object's layer.
    s.script("OFFSET L S 2 5,0 5,-1\n\n").unwrap();
    assert_eq!(lines(&s).first(), Some(&l((0.0, -2.0), (10.0, -2.0), "0")));
}

#[test]
fn offset_multiple_and_undo() {
    let mut s = one_line();
    // Multiple: each side point offsets the newest copy again; Undo takes the last one back.
    s.script("OFFSET 2 5,0 M 5,1 5,3 5,5 U\n\n\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((0.0, 0.0), (10.0, 0.0), "0"), l((0.0, 2.0), (10.0, 2.0), "0"), l((0.0, 4.0), (10.0, 4.0), "0")]);
}

#[test]
fn offset_json_erase_and_layer() {
    let mut s = one_line();
    s.execute("layer.add", &json!({ "name": "Other", "current": true })).unwrap();
    let h = s.doc().unwrap().model.iter().next().unwrap().handle.hex();
    s.execute("object.offset", &json!({ "id": h, "distance": 2, "side": [5, 1], "erase": true, "layer": "current" })).unwrap();
    assert_eq!(lines(&s), vec![l((0.0, 2.0), (10.0, 2.0), "Other")]);
}

#[test]
fn move_displacement() {
    // The Displacement keyword asks for the displacement directly.
    let mut s = one_line();
    s.script("MOVE 5,0  D 3,4\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((3.0, 4.0), (13.0, 4.0), "0")]);
    // Enter at the base point prompt does the same.
    let mut s = one_line();
    s.script("MOVE 5,0\n\n\n3,4\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((3.0, 4.0), (13.0, 4.0), "0")]);
    // Base and second point still work.
    let mut s = one_line();
    s.script("MOVE 5,0  1,1 2,3\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((1.0, 2.0), (11.0, 2.0), "0")]);
}

#[test]
fn copy_displacement() {
    let mut s = one_line();
    s.script("COPY 5,0  D 0,3\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(lines(&s), vec![l((0.0, 0.0), (10.0, 0.0), "0"), l((0.0, 3.0), (10.0, 3.0), "0")]);
}

/// The options COPY offers after its base point: Undo takes the last copies back, one point at a
/// time, and Array puts so many items at even steps, the second (or with Fit the last) at the point.
#[test]
fn copy_undo_and_array() {
    let at = |ys: &[f64]| ys.iter().map(|y| l((0.0, *y), (10.0, *y), "0")).collect::<Vec<_>>();
    let mut s = one_line();
    s.script("COPY 5,0  0,0 0,3 0,6 U").unwrap();
    assert_eq!(lines(&s), at(&[0.0, 3.0]), "{:?}", s.log);
    s.script("0,9 U U U").unwrap();
    assert_eq!(lines(&s), at(&[0.0]), "{:?}", s.log);
    assert!(s.log.last().is_some_and(|l| l.contains("Nothing to undo.")), "{:?}", s.log);
    // The number is asked again until it makes a row.
    s.script("A 1 x 4 0,2").unwrap();
    assert_eq!(lines(&s), at(&[0.0, 2.0, 4.0, 6.0]), "{:?}", s.log);
    s.script("U A 4 F 0,9 0,20\n\n").unwrap();
    assert_eq!(lines(&s), at(&[0.0, 3.0, 6.0, 9.0, 20.0]), "{:?}", s.log);
    assert!(s.running.is_none(), "{}", s.prompt_text());
    // The whole command is one step.
    s.undo().unwrap();
    assert_eq!(lines(&s), at(&[0.0]));
    // Too many are refused before any is made.
    s.script("COPY 5,0  0,0 A 4000000000").unwrap();
    assert!(s.log.last().is_some_and(|l| l.contains("MAXARRAY")), "{:?}", s.log);
    s.cancel();
    assert_eq!(lines(&s), at(&[0.0]));
}

/// A COPY whose copies its own Undo took back did nothing: it is no step for Undo, and what was undone
/// before it can still be redone. The same goes for any other command with an Undo of its own.
#[test]
fn a_command_with_all_its_steps_taken_back_leaves_undo_and_redo() {
    let mut s = one_line();
    s.script("LINE 0,50 10,50\n\n").unwrap();
    s.undo().unwrap();
    let steps = |s: &Session| (s.state().unwrap().undo.len(), s.state().unwrap().redo.len());
    let (before, drawn) = (steps(&s), lines(&s));
    assert_eq!((before.1, drawn.len()), (1, 1));
    for command in ["COPY 5,0  0,0 0,3 0,6 U U\n\n", "COPY 5,0  0,0 A 4 0,2 U\n\n"] {
        s.script(command).unwrap();
        assert!(s.running.is_none(), "{command}: {}", s.prompt_text());
        assert_eq!((steps(&s), lines(&s)), (before, drawn.clone()), "{command}");
    }
    s.redo().unwrap();
    assert_eq!(lines(&s).len(), 2, "{:?}", s.log);
    // With one copy left it is a step, and there is nothing left to redo.
    s.undo().unwrap();
    s.script("COPY 5,0  0,0 0,3 0,6 U\n\n").unwrap();
    assert_eq!((steps(&s), lines(&s).len()), ((before.0 + 1, 0), 2));
}

/// What shows is drawn again when the last copy is taken back, though the drawing is then the very
/// one the command began on (`copy_undo_and_array` checks the drawing itself).
#[test]
fn copy_undo_and_array_are_drawn_when_nothing_is_left() {
    let mut s = one_line();
    s.script("COPY 5,0  0,0 0,3\n").unwrap();
    assert!(s.running.is_some(), "{}", s.prompt_text());
    let (shown, copied) = (s.state().unwrap().revision, lines(&s).len());
    assert_eq!(copied, 2);
    s.cmdline("U").unwrap();
    assert_eq!(lines(&s).len(), 1);
    assert_ne!(s.state().unwrap().revision, shown, "the copy still shows");
}
