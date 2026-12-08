//! A `id`/`ids` param that can't be read is an error. It never falls back to the current
//! selection, and bad entries are never dropped without a word.

use kition_cad_engine::Session;
use serde_json::{Value, json};

fn circles(s: &mut Session) -> Vec<Value> {
    s.execute("object.query", &json!({ "kind": "circle" })).unwrap()["entities"].as_array().cloned().unwrap_or_default()
}

#[test]
fn malformed_handles_are_rejected_instead_of_using_the_selection() {
    let mut s = Session::new();
    let a = s.execute("circle.add", &json!({ "center": [0, 0], "radius": 1 })).unwrap()["id"].as_str().unwrap().to_string();
    s.execute("circle.add", &json!({ "center": [10, 0], "radius": 1 })).unwrap();
    s.execute("select.quick", &json!({ "kind": "circle" })).unwrap();
    assert_eq!(s.selection().len(), 2);

    for (cmd, params) in [
        ("object.delete", json!({ "id": format!("#{a}") })),
        ("object.delete", json!({ "id": "" })),
        ("object.delete", json!({ "id": -1 })),
        ("object.delete", json!({ "ids": a })),
        ("object.delete", json!({ "ids": [a, "#102"] })),
        ("object.move", json!({ "ids": a, "delta": [5, 5] })),
        ("object.move", json!({ "id": "0x101", "delta": [5, 5] })),
    ] {
        let e = s.execute(cmd, &params).expect_err(&format!("{cmd} {params}"));
        assert!(e.to_string().contains("id"), "{cmd} {params}: {e}");
        let c = circles(&mut s);
        assert_eq!(c.len(), 2, "{cmd} {params} must change nothing");
        assert!(c.iter().all(|e| e["geometry"]["center"]["y"] == json!(0.0)), "{cmd} {params} must move nothing");
    }

    // Well-formed handles act on exactly those objects; without either key the selection is used.
    assert_eq!(s.execute("object.move", &json!({ "id": a, "delta": [0, 5] })).unwrap()["moved"], 1);
    assert_eq!(s.execute("object.delete", &json!({ "ids": [a] })).unwrap()["erased"], 1);
    s.execute("select.quick", &json!({ "kind": "circle" })).unwrap();
    assert_eq!(s.execute("object.delete", &json!({ "ids": null })).unwrap()["erased"], 1);
    assert!(circles(&mut s).is_empty());
}
