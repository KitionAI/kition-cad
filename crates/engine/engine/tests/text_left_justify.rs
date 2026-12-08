//! Properties moves justified TEXT by its alignment point: a TL text (placed by its alignment
//! point) lands where its new position says.

use kition_cad_engine::Session;
use kition_cad_engine::doc::{EntityKind, entity_bounds};
use serde_json::json;

#[test]
fn moving_top_left_text_through_properties_moves_it() {
    let mut s = Session::new();
    let r = s.execute("text.add", &json!({ "at": [5, 5], "text": "TL", "height": 1, "align": "left", "verticalAlign": "top" })).unwrap();
    let h = r["id"].as_str().unwrap().to_string();
    s.execute("object.setProperties", &json!({ "ids": [h], "position": [20, 20] })).unwrap();
    let d = s.doc().unwrap();
    let b = d.model.iter().find_map(|e| matches!(e.kind, EntityKind::Text(_)).then(|| entity_bounds(d, e, 0))).unwrap();
    assert!((b.max.y - 20.0).abs() < 1e-9 && (b.min.x - 20.0).abs() < 1e-9, "moved text {b:?}");
}
