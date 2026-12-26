//! An agent's command that would leave some of its entities as they are names them and changes
//! nothing; the person's commands go on passing over them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_engine::doc::{Common, Drawing, EntityKind, Handle, RawTag, Space, Unknown};
use kition_cad_engine::{Session, agent};
use serde_json::{Value, json};

fn call(s: &mut Session, command: &str, params: Value) -> Result<Value, String> {
    s.execute(agent::CALL, &agent::wrap(command, params)).map_err(|e| e.to_string())
}

/// A line, a line on the locked layer Held, and an MLINE, which the drawing keeps as it came.
fn drawing() -> (Session, [String; 3]) {
    let mut s = Session::new();
    s.execute("layer.add", &json!({ "name": "Held" })).unwrap();
    let id = |v: Value| format!("entity:{}", v["ids"][0].as_str().unwrap());
    let free = id(s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap());
    s.execute("layer.setCurrent", &json!({ "name": "Held" })).unwrap();
    let locked = id(s.execute("line.add", &json!({ "points": [[0, 5], [10, 5]] })).unwrap());
    s.execute("layer.setCurrent", &json!({ "name": "0" })).unwrap();
    let kept = s
        .doc_mut()
        .unwrap()
        .add(
            &Space::Model,
            Common::default(),
            EntityKind::Unknown(Unknown { dxf_type: "MLINE".into(), tags: vec![RawTag { code: 2, value: "WALL".into() }] }),
        )
        .unwrap();
    s.execute("layer.set", &json!({ "name": "Held", "locked": true })).unwrap();
    (s, [free, locked, format!("entity:{}", kept.hex())])
}

fn refused(s: &mut Session, command: &str, params: Value, names: &[&str], spares: &str) {
    let (before, steps): (Drawing, usize) = (s.doc().unwrap().clone(), s.state().unwrap().undo.len());
    let error = call(s, command, params.clone()).map(|answer| panic!("{command} {params} answered {answer}")).unwrap_err();
    for name in names {
        assert!(error.contains(name), "{command}: {error} does not name {name}");
    }
    assert!(!error.contains(spares), "{command}: {error} names {spares}");
    assert_eq!((s.doc().unwrap(), s.state().unwrap().undo.len()), (&before, steps), "{command} {params} changed the drawing");
}

#[test]
fn what_cannot_be_changed_is_named_and_nothing_is_changed() {
    let (mut s, [free, locked, kept]) = drawing();
    let all = json!([free, locked, kept]);
    let point = json!({ "x": 0, "y": 0 });
    for (command, more) in [
        ("object.move", json!({ "delta": { "x": 100, "y": 0 } })),
        ("object.rotate", json!({ "base": point, "angle": 90 })),
        ("object.scale", json!({ "base": point, "factor": 2 })),
        ("object.mirror", json!({ "p1": point, "p2": { "x": 0, "y": 1 }, "erase": true })),
    ] {
        let mut params = more;
        params["ids"] = all.clone();
        refused(&mut s, command, params, &[&locked, "layer:", "locked", &kept, "MLINE"], &free);
    }
    // A copy leaves its originals: only what the drawing cannot draw elsewhere is refused.
    for (command, more) in [
        ("edit.duplicate", json!({ "delta": { "x": 100, "y": 0 } })),
        ("object.mirror", json!({ "p1": point, "p2": { "x": 0, "y": 1 } })),
        ("object.array", json!({ "kind": "rectangular", "rows": 1, "cols": 3, "rowSpacing": 1, "colSpacing": 20 })),
    ] {
        let mut params = more;
        params["ids"] = all.clone();
        refused(&mut s, command, params.clone(), &[&kept, "MLINE"], &locked);
        params["ids"] = json!([free, locked]);
        let made = call(&mut s, command, params).unwrap();
        assert!(!made["ids"].as_array().unwrap().is_empty(), "{command}: {made}");
    }
    refused(&mut s, "edit.delete", json!({ "ids": [free, locked] }), &[&locked], &free);
    call(&mut s, "object.move", json!({ "ids": [free], "delta": { "x": 100, "y": 0 } })).unwrap();
    call(&mut s, "edit.delete", json!({ "ids": [free, kept] })).unwrap();
}

/// A copy in place moves nothing, so what the drawing only keeps is copied with the rest: every copy
/// of it was refused, also one without a `delta`.
#[test]
fn a_copy_in_place_also_copies_what_the_drawing_only_keeps() {
    let (mut s, [free, _, kept]) = drawing();
    let kind = |s: &Session, id: &str| {
        let handle = Handle::parse_hex(id.trim_start_matches("entity:")).unwrap();
        s.doc().unwrap().entity(handle).unwrap().kind.clone()
    };
    for params in [json!({ "ids": [free, kept] }), json!({ "ids": [free, kept], "delta": { "x": 0, "y": 0 } })] {
        let made = call(&mut s, "edit.duplicate", params).unwrap();
        let [line, copy] = made["ids"].as_array().unwrap().as_slice() else { panic!("two copies: {made}") };
        let (line, copy) = (line.as_str().unwrap(), copy.as_str().unwrap());
        assert!(copy != kept && kind(&s, copy) == kind(&s, &kept), "{copy} has all of {kept}");
        assert_eq!(kind(&s, line), kind(&s, &free));
    }
    refused(&mut s, "edit.duplicate", json!({ "ids": [free, kept], "delta": { "x": 0, "y": 0.5 } }), &[&kept, "MLINE"], &free);
}

/// The person's Move of a selection takes what it can, as before.
#[test]
fn a_persons_move_passes_over_what_is_locked() {
    let (mut s, ids) = drawing();
    let ids: Vec<&str> = ids.iter().take(2).map(|id| id.trim_start_matches("entity:")).collect();
    assert_eq!(s.execute("object.move", &json!({ "ids": ids, "delta": [100, 0] })).unwrap()["moved"], 1);
}

/// A height or a width factor of 0 or less is refused, for a text as for an attribute definition,
/// and so is a member one of the entities does not have: the answer counts what was changed.
#[test]
fn a_height_or_width_factor_not_above_0_is_refused() {
    let (mut s, [line, ..]) = drawing();
    let text = call(&mut s, "text.add", json!({ "at": { "x": 0, "y": 30 }, "text": "Room", "height": 2 })).unwrap()["id"].clone();
    let tag = call(&mut s, "attribute.define", json!({ "at": { "x": 80, "y": 0 }, "tag": "CODE", "height": 2 })).unwrap()["id"].clone();
    for ids in [json!([tag]), json!([text]), json!([text, tag])] {
        for (member, value) in [("height", 0.0), ("height", -2.0), ("widthFactor", 0.0), ("widthFactor", -1.0)] {
            let mut params = json!({ "ids": ids, "rotation": 30 });
            params[member] = json!(value);
            refused(&mut s, "object.set", params, &[&format!("`{member}`"), "above 0"], "entity:");
        }
    }
    refused(&mut s, "object.set", json!({ "ids": [text, line], "height": 3 }), &["`height` does not apply to", &line], text.as_str().unwrap());
    let answer = call(&mut s, "object.set", json!({ "ids": [text, tag], "height": 3, "widthFactor": 0.5 })).unwrap();
    assert_eq!(answer["changed"], 2);
    let heights: Vec<(f64, f64)> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Text(t) => Some((t.height, t.width_factor)),
            EntityKind::AttDef(a) => Some((a.text.height, a.text.width_factor)),
            _ => None,
        })
        .collect();
    assert_eq!(heights, vec![(3.0, 0.5), (3.0, 0.5)]);
}
