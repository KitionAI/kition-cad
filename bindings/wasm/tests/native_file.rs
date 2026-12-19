//! The `.kcad` file (feature cad.file.native, `kdm_model::file`): a new drawing made for a `.kcad`
//! has its document id from the start; it saves as the KDM state's content and opens again as the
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
    assert_eq!(opened.doc_id(), doc.doc_id(), "the .kcad holds the drawing's own KDM state");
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

/// Feature cad.document.identity: a DXF carries the document id (`KITION_CAD_DOCUMENT`); opening
/// it makes the KDM state under that id, so a copy is the same document; a DXF another program wrote
/// opens as a new one, which its first save names.
#[test]
fn a_dxf_names_its_document_and_opens_as_it() {
    let mut doc = CadDocument::create("Plan.dxf", 420, 297).unwrap();
    doc.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap();
    let id = doc.doc_id().expect("an edited drawing has its KDM state");
    let dxf = doc.save(Some("Plan.dxf")).unwrap();
    assert_eq!(kition_cad_io::doc_id(&dxf).as_deref(), Some(id.as_str()));

    let mut copy = CadDocument::open("Copy.dxf", &dxf).unwrap();
    copy.version().unwrap();
    assert_eq!(copy.doc_id().as_deref(), Some(id.as_str()), "a copy of the file is the same document");
    assert_eq!(copy.save(Some("Copy.dxf")).unwrap(), dxf, "an unchanged drawing saves the same bytes");

    let foreign = kition_cad_io::write(&kition_cad_io::read(&dxf, "Plan.dxf").unwrap(), "Plan.dxf").unwrap();
    assert_eq!(kition_cad_io::doc_id(&foreign), None);
    let mut other = CadDocument::open("Other.dxf", &foreign).unwrap();
    let saved = other.save(Some("Other.dxf")).unwrap();
    let named = kition_cad_io::doc_id(&saved).expect("the first save names the document");
    assert_ne!(named, id);
    other.version().unwrap();
    assert_eq!(other.doc_id(), Some(named), "the KDM state is the document the file names");

    // A file of another document than a stored KDM state's opens as that document.
    let stored = doc.snapshot().unwrap();
    let mut reopened = CadDocument::open_with_kdm_state("Other.dxf", &saved, &stored, &[]).unwrap();
    reopened.version().unwrap();
    assert_eq!(kition_cad_io::doc_id(&saved), reopened.doc_id());
    let mut same = CadDocument::open_with_kdm_state("Plan.dxf", &dxf, &stored, &[]).unwrap();
    same.version().unwrap();
    assert_eq!(same.doc_id().as_deref(), Some(id.as_str()));
}

/// New makes a DXF (the format Kition Desktop creates, kit.json `creates`): the unedited new
/// drawing's first save already names its document, the file opens again as that document, its
/// KDM state takes the id, an unchanged drawing saves the same bytes, and an edit keeps the id.
#[test]
fn a_new_dxf_saves_and_reopens_as_the_same_document() {
    let new = CadDocument::create("Untitled CAD.dxf", 420, 297).unwrap();
    let bytes = new.save(None).unwrap();
    assert!(!kdm_model::file::is_file(&bytes), "New writes a DXF, not a .kcad");
    let id = kition_cad_io::doc_id(&bytes).expect("the first save names the document");
    assert_eq!(new.save(None).unwrap(), bytes, "an unchanged new drawing saves the same bytes");

    let mut opened = CadDocument::open("Untitled CAD.dxf", &bytes).unwrap();
    opened.version().unwrap();
    assert_eq!(opened.doc_id().as_deref(), Some(id.as_str()), "the same document");
    assert_eq!(opened.save(Some("Untitled CAD.dxf")).unwrap(), bytes, "and the same bytes");
    opened.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap();
    let edited = opened.save(Some("Untitled CAD.dxf")).unwrap();
    assert_eq!(kition_cad_io::doc_id(&edited).as_deref(), Some(id.as_str()), "an edit and a save keep it");
    let mut again = CadDocument::open("Untitled CAD.dxf", &edited).unwrap();
    again.version().unwrap();
    assert_eq!(again.doc_id().as_deref(), Some(id.as_str()));
    assert_eq!(entities(&mut again), 1);

    let mut first_edit = CadDocument::create("Untitled CAD.dxf", 420, 297).unwrap();
    let named = kition_cad_io::doc_id(&first_edit.save(None).unwrap());
    first_edit.execute("line.add", json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    assert_eq!(first_edit.doc_id(), named, "the KDM state made on the first edit is the document its file names");
    assert_ne!(named.as_deref(), Some(id.as_str()), "each new drawing is its own");
}
