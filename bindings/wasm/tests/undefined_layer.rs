//! A file whose objects name a layer it does not define, in the person's editor: an edit made there
//! and the save that follows keep the objects on that layer.
#![allow(clippy::unwrap_used)]

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::json;

fn missing(doc: &CadDocument) -> Vec<String> {
    doc.check().into_iter().filter(|d| d.code == "cad.missing-layer").map(|d| d.message).collect()
}

#[test]
fn an_edit_in_the_editor_keeps_the_layers_name() {
    let file = include_bytes!("../../../conformance/check-missing-layer.dxf");
    let mut doc = CadDocument::open("Plan.dxf", file).unwrap();
    let name = missing(&doc).first().unwrap().split('"').nth(1).unwrap().to_owned();
    let on = |doc: &mut CadDocument| {
        let answer = doc.execute("object.query", json!({})).unwrap();
        answer["entities"].as_array().unwrap().iter().filter(|e| e.to_string().contains(&format!("\"{name}\""))).count()
    };
    let before = on(&mut doc);
    assert!(before > 0, "the objects are on `{name}`");
    for (command, params) in [
        ("line.add", json!({ "points": [[20, 10], [80, 10]] })),
        ("layer.add", json!({ "name": "Notes" })),
        ("layer.delete", json!({ "name": "Notes" })),
        ("edit.undo", json!({})),
    ] {
        doc.execute(command, params).unwrap();
        doc.snapshot().unwrap();
        assert_eq!(on(&mut doc), before, "after {command}");
    }
    let saved = doc.save(Some("Plan.dxf")).unwrap();
    let mut again = CadDocument::open("Plan.dxf", &saved).unwrap();
    assert_eq!(on(&mut again), before, "in the saved file");
}

/// The check says what the file lacks until a save writes it; AUDIT with `fix` leaves it to save,
/// and its undo takes that back.
#[test]
fn the_check_reports_the_layer_until_a_save_writes_it() {
    let mut doc = CadDocument::open("Plan.dxf", include_bytes!("../../../conformance/check-missing-layer.dxf")).unwrap();
    assert!(!doc.dirty(), "opening leaves nothing to save");
    let audit = doc.execute("file.audit", json!({})).unwrap();
    assert_eq!((audit["errors"].as_u64(), audit["fixed"].as_u64()), (Some(1), Some(0)), "{audit}");
    assert!(!doc.dirty() && missing(&doc).len() == 1, "an audit without fix changes nothing");
    let audit = doc.execute("file.audit", json!({ "fix": true })).unwrap();
    assert_eq!((audit["errors"].as_u64(), audit["fixed"].as_u64()), (Some(1), Some(1)), "{audit}");
    assert!(doc.dirty() && missing(&doc).is_empty(), "the repair is to save");
    doc.execute("edit.undo", json!({})).unwrap();
    assert!(!doc.dirty() && missing(&doc).len() == 1, "the undo takes it back");
    doc.execute("file.audit", json!({ "fix": true })).unwrap();
    let saved = doc.save(Some("Plan.dxf")).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty() && missing(&doc).is_empty(), "saved");
    assert!(missing(&CadDocument::open("Plan.dxf", &saved).unwrap()).is_empty(), "the file defines the layer");
}
