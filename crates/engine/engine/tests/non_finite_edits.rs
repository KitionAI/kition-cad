//! Edits whose result would have infinite or undefined coordinates fail and leave the drawing as it
//! was, whether they come as JSON (MCP) or are typed at the command line.

use kition_cad_engine::Session;
use serde_json::{Value, json};

fn circle(s: &mut Session) -> String {
    s.execute("circle.add", &json!({"center": [0, 0], "radius": 1})).unwrap()["id"].as_str().unwrap().to_string()
}

fn snapshot(s: &mut Session) -> (Value, usize) {
    let i = s.execute("file.inspect", &json!({})).unwrap();
    let undo = i["undo"].as_array().map_or(0, Vec::len);
    (i["entities"].clone(), undo)
}

#[test]
fn json_transforms_that_overflow_are_refused() {
    let huge = [1e308, 1e308];
    let cases: Vec<(&str, Value)> = vec![
        ("object.move", json!({"delta": huge})),
        ("object.copy", json!({"delta": huge})),
        ("object.scale", json!({"base": [0, 0], "factor": 1e308})),
        ("object.rotate", json!({"base": [-1e308, -1e308], "angle": 180})),
        ("object.mirror", json!({"p1": [-1e308, -1e308], "p2": [-1e308, 0]})),
        ("object.arrayRectangular", json!({"rows": 3, "cols": 1, "rowSpacing": 1e308, "colSpacing": 1})),
        ("object.stretch", json!({"window": [[-2, -2], [1.7e308, 1.7e308]], "delta": huge})),
        ("object.offset", json!({"distance": 1e308, "side": [1.7e308, 1.7e308]})),
    ];
    for (cmd, p) in cases {
        let mut s = Session::new();
        let h = circle(&mut s);
        // Put it where the edit overflows: far out, then once more.
        s.execute("object.move", &json!({"ids": [h], "delta": huge})).unwrap();
        let before = snapshot(&mut s);
        let mut p = p;
        p["ids"] = json!([h]);
        p["id"] = json!(h);
        let r = s.execute(cmd, &p);
        let err = r.expect_err(&format!("{cmd} {p} must fail"));
        assert!(err.to_string().contains("too large"), "{cmd}: {err}");
        assert_eq!(snapshot(&mut s), before, "{cmd} must leave the drawing and undo history unchanged");
    }
}

#[test]
fn typed_move_that_overflows_is_refused() {
    let mut s = Session::new();
    circle(&mut s);
    s.script("MOVE ALL\n\n0,0 1e308,1e308\n").unwrap();
    let before = snapshot(&mut s);
    s.script("MOVE ALL\n\n0,0 1e308,1e308\n").unwrap();
    assert_eq!(snapshot(&mut s), before);
    assert!(s.log.iter().any(|l| l.contains("too large")), "{:?}", s.log);
    assert!(s.running.is_none());
}

/// A block reference with all it shows past what a number holds has no extents that could tell: it is
/// refused like one that is partly there.
#[test]
fn a_block_reference_out_of_reach_is_refused() {
    let mut s = Session::new();
    let line = s.execute("line.add", &json!({"points": [[2, 0], [3, 0]]})).unwrap()["ids"][0].clone();
    s.execute("block.addDialog", &json!({"name": "Bar", "base": [0, 0], "ids": [line], "keep": "delete"})).unwrap();
    let near = s.execute("block.insert", &json!({"name": "Bar", "at": [0, 0]})).unwrap()["id"].clone();
    let before = snapshot(&mut s);
    let err = s.execute("block.insert", &json!({"name": "Bar", "at": [0, 0], "scale": 1e308})).unwrap_err().to_string();
    assert!(err.contains("too large"), "{err}");
    let err = s.execute("object.scale", &json!({"ids": [near], "base": [0, 0], "factor": 1e308})).unwrap_err().to_string();
    assert!(err.contains("too large"), "{err}");
    assert_eq!(snapshot(&mut s), before);
    s.script("-INSERT Bar 0,0 1e308 1e308 0\n").unwrap();
    assert!(s.log.iter().any(|l| l.contains("too large")), "{:?}", s.log);
    s.cancel();
    assert_eq!(snapshot(&mut s).0, before.0);
    // One as far out as a number goes is kept.
    s.execute("block.insert", &json!({"name": "Bar", "at": [0, 0], "scale": 1e307})).unwrap();
}
