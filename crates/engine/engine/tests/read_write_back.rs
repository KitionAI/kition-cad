//! A value a readout gives goes back unchanged to the command that writes the same thing, and
//! the drawing does not change: an object's lineweight from object.properties to
//! object.setProperties, a dimension style from dimensionStyle.list to dimensionStyle.override
//! and dimensionStyle.open, and variable.list's entries to variable.set.

use kition_cad_engine::Session;
use kition_cad_engine::doc::{Drawing, EntityKind, Handle};
use serde_json::{Value, json};

fn canonical(s: &Session) -> Value {
    kdm_model::canonical(s.doc().unwrap())
}

fn id(r: &Value) -> String {
    r["id"].as_str().or_else(|| r["ids"][0].as_str()).unwrap().to_string()
}

fn properties(s: &mut Session, id: &str) -> Value {
    s.execute("object.properties", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()
}

#[test]
fn a_lineweight_read_and_written_back_changes_nothing() {
    let mut s = Session::new();
    let line = id(&s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap());
    let circle = id(&s.execute("circle.add", &json!({ "center": [20, 0], "radius": 2 })).unwrap());
    let other = id(&s.execute("circle.add", &json!({ "center": [30, 0], "radius": 1 })).unwrap());
    s.execute("object.setProperties", &json!({ "ids": [circle], "lineweight": { "kind": "width", "width": 35 } })).unwrap();
    s.execute("object.setProperties", &json!({ "ids": [other], "lineweight": { "kind": "byBlock" } })).unwrap();
    for id in [&line, &circle, &other] {
        let before = properties(&mut s, id);
        let doc = canonical(&s);
        s.execute("object.setProperties", &json!({ "ids": [id], "lineweight": before["lineweight"] })).unwrap();
        assert_eq!(canonical(&s), doc, "writing back {} changed the drawing", before["lineweight"]);
        assert_eq!(properties(&mut s, id)["lineweight"], before["lineweight"]);
    }
}

fn the_dimension(d: &Drawing, h: &str) -> kition_cad_engine::doc::Dimension {
    let h = Handle::parse_hex(h).unwrap();
    match &d.entity(h).unwrap().kind {
        EntityKind::Dimension(dm) => dm.clone(),
        k => panic!("not a dimension: {k:?}"),
    }
}

#[test]
fn a_dimension_style_read_and_written_back_changes_nothing() {
    let mut s = Session::new();
    s.execute(
        "dimensionStyle.open",
        &json!({ "name": "Arch", "tickSize": 0.1, "linearUnit": "architectural", "textAbove": "above", "angularUnit": "degreesMinutesSeconds", "fractionFormat": "diagonal", "textJust": "nearFirstExtensionLine", "altUnit": "fractional", "dimLineColor": { "index": 3 } }),
    )
    .unwrap();
    let dim = id(&s.execute("dimension.addLinear", &json!({ "p1": [0, 0], "p2": [18.5, 0], "at": [5, 2] })).unwrap());
    let listed = s.execute("dimensionStyle.list", &json!({ "name": "Arch" })).unwrap()["style"].clone();
    let mut fields = listed.as_object().unwrap().clone();
    fields.remove("name");

    // Back to the style itself: the drawing does not change.
    let doc = canonical(&s);
    let mut open = fields.clone();
    open.insert("name".into(), json!("Arch"));
    s.execute("dimensionStyle.open", &Value::Object(open)).unwrap();
    assert_eq!(canonical(&s), doc, "dimensionStyle.open with the listed style changed the drawing");
    assert_eq!(s.execute("dimensionStyle.list", &json!({ "name": "Arch" })).unwrap()["style"], listed);

    // Onto a dimension of that style: every override reads back as written, and the dimension
    // draws with the same style.
    let mut over = fields.clone();
    over.insert("ids".into(), json!([dim]));
    let r = s.execute("dimensionStyle.override", &Value::Object(over)).unwrap();
    assert_eq!(r["ignored"], json!([]), "{r}");
    let d = s.doc().unwrap();
    let dm = the_dimension(d, &dim);
    for (k, v) in &fields {
        assert_eq!(dm.overrides.get(k), Some(v), "override {k}");
    }
    let style = d.dim_style("Arch").unwrap();
    assert_eq!(&style.with_overrides(&dm.overrides), style);
    assert_eq!(s.execute("dimensionStyle.list", &json!({ "name": "Arch" })).unwrap()["style"], listed);
}

#[test]
fn variable_list_entries_written_back_change_nothing() {
    let mut s = Session::new();
    s.execute("line.add", &json!({ "points": [[0, 0], [10, 5]] })).unwrap();
    s.execute("dimensionStyle.open", &json!({ "name": "Arch", "linearUnit": "architectural", "textAbove": "above" })).unwrap();
    let listed = s.execute("variable.list", &json!({})).unwrap()["variables"].as_array().unwrap().clone();
    assert!(!listed.is_empty());
    let doc = canonical(&s);
    for entry in &listed {
        let name = entry["name"].as_str().unwrap();
        if kition_cad_engine::sysvars::is_read_only(name) {
            continue;
        }
        s.execute("variable.set", &json!({ "name": name, "value": entry["value"] }))
            .unwrap_or_else(|e| panic!("variable.set refused {name} = {}: {e}", entry["value"]));
    }
    assert_eq!(canonical(&s), doc, "writing variable.list back changed the drawing");
    let again = s.execute("variable.list", &json!({})).unwrap()["variables"].as_array().unwrap().clone();
    let writable = |l: &[Value]| -> Vec<Value> {
        l.iter().filter(|e| !kition_cad_engine::sysvars::is_read_only(e["name"].as_str().unwrap())).cloned().collect()
    };
    assert_eq!(writable(&again), writable(&listed));
}
