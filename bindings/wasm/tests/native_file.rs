//! The `.kcad` file (feature cad.file.native, `kdm_model::file`): a new drawing made for a `.kcad`
//! has its document id from the start; it saves as the replica's content and opens again as the
//! same document with the same objects; an unchanged drawing saves the same bytes; a DXF still
//! saves as DXF and becomes a `.kcad` through `kcad_bytes` (File › Save as Kition Drawing); a file
//! that is neither is refused, never read as a DXF.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::json;

fn entities(doc: &mut CadDocument) -> u64 {
    doc.inspect().unwrap()["entities"].as_u64().unwrap_or(0)
}

#[test]
fn a_new_drawing_saves_as_kcad_and_opens_as_the_same_document() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let id = doc.doc_id().expect("a drawing made for a .kcad has its document from the start");
    doc.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap();
    doc.execute("circle.add", json!({ "center": [50, 50], "radius": 20 })).unwrap();
    let bytes = doc.save(Some("Plan.kcad")).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"), "a .kcad is a ZIP");
    assert_eq!(kdm_model::file::doc_id_of(&bytes).as_deref(), Some(id.as_str()));

    let mut again = CadDocument::open("Plan.kcad", &bytes).unwrap();
    assert_eq!(again.doc_id().as_deref(), Some(id.as_str()), "the same document");
    assert_eq!(entities(&mut again), entities(&mut doc));
    assert_eq!(again.save(Some("Plan.kcad")).unwrap(), bytes, "an unchanged drawing saves the same bytes");
    again.execute("circle.add", json!({ "center": [10, 10], "radius": 2 })).unwrap();
    let edited = again.save(Some("Plan.kcad")).unwrap();
    assert_ne!(edited, bytes);
    assert_eq!(kdm_model::file::doc_id_of(&edited).as_deref(), Some(id.as_str()), "saved again under the same document");
}

#[test]
fn a_dxf_saves_as_dxf_and_becomes_a_kcad_on_request() {
    let mut doc = CadDocument::create("Plan.dxf", 420, 297).unwrap();
    doc.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap();
    let dxf = doc.save(Some("Plan.dxf")).unwrap();
    assert!(!kdm_model::file::is_file(&dxf));
    let native = doc.kcad_bytes().unwrap();
    assert!(kdm_model::file::is_file(&native));
    let mut opened = CadDocument::open("Plan.kcad", &native).unwrap();
    assert_eq!(entities(&mut opened), 1);
    assert_eq!(opened.doc_id(), doc.doc_id(), "the .kcad holds the drawing's own replica");
    assert!(doc.save(Some("Plan.dwg")).is_err(), "neither .kcad nor .dxf");
}

#[test]
fn a_damaged_kcad_is_refused_not_read_as_a_dxf() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    doc.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap();
    let bytes = doc.save(Some("Plan.kcad")).unwrap();
    let cut = &bytes[..bytes.len() / 2];
    assert!(CadDocument::open("Plan.kcad", cut).is_err());
}
