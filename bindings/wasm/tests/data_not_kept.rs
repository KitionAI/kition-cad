//! A DXF that holds data Kition CAD does not keep (other applications' XDATA and named records,
//! custom drawing properties) says so: when it is opened, and again once it is changed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kit::diagnostics::{Diagnostic, check_diagnostics};
use serde_json::json;

/// A DXF of `header` variables, `entities` and `objects`, each a list of `code value` pairs.
fn dxf(header: &[&str], entities: &[&str], objects: &[&str]) -> Vec<u8> {
    let section = |name: &str, body: &[&str]| {
        let pairs: String = body.iter().map(|pair| pair.replacen(' ', "\n", 1) + "\n").collect();
        format!("0\nSECTION\n2\n{name}\n{pairs}0\nENDSEC\n")
    };
    (section("HEADER", header) + &section("ENTITIES", entities) + &section("OBJECTS", objects) + "0\nEOF\n").into_bytes()
}

fn line(more: &[&'static str]) -> Vec<&'static str> {
    [&["0 LINE", "5 A1", "8 0", "10 0", "20 0", "11 10", "21 0"], more].concat()
}

fn foreign() -> Vec<u8> {
    dxf(
        &["9 $ACADVER", "1 AC1032", "9 $CUSTOMPROPERTYTAG", "1 Project", "9 $CUSTOMPROPERTY", "1 P-7"],
        &line(&["102 {ACAD_XDICTIONARY", "360 B1", "102 }", "1001 ACME", "1000 part-42"]),
        &[
            "0 DICTIONARY",
            "5 C",
            "330 0",
            "3 MYROOT",
            "350 D1",
            "0 DICTIONARY",
            "5 B1",
            "330 A1",
            "3 MYRECORD",
            "360 B2",
            "0 XRECORD",
            "5 B2",
            "330 B1",
            "1 hello",
            "0 XRECORD",
            "5 D1",
            "330 C",
            "1 root data",
        ],
    )
}

fn warnings(doc: &CadDocument) -> Vec<Diagnostic> {
    let found = doc.check();
    check_diagnostics(&found).unwrap();
    found.into_iter().filter(|d| d.code == "cad.data-not-kept").collect()
}

#[test]
fn opening_and_changing_say_what_a_save_drops() {
    let mut doc = CadDocument::open("Part.dxf", &foreign()).unwrap();
    let opened = warnings(&doc);
    assert_eq!(opened.len(), 1, "{opened:?}");
    for name in ["ACME", "MYROOT", "MYRECORD", "Project"] {
        assert!(opened[0].message.contains(name), "{name}: {}", opened[0].message);
    }
    // The person reads it on the command line's history.
    let history = doc.inspect().unwrap()["drafting"]["commandLine"]["history"]["lines"].to_string();
    assert!(history.contains("does not keep") && history.contains("ACME"), "{history}");
    doc.execute("circle.add", json!({ "center": [5, 5], "radius": 1 })).unwrap();
    let changed = warnings(&doc);
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert_ne!(changed[0].target, changed[1].target, "the second is new to whoever changed the drawing");
    let saved = String::from_utf8(doc.save(Some("Part.dxf")).unwrap()).unwrap();
    for name in ["ACME", "MYROOT", "MYRECORD", "Project"] {
        assert!(!saved.contains(name), "{name} is named as dropped, and kept");
    }
    // The answer of a call that saved says it too.
    doc.mark_saved();
    assert_eq!(warnings(&doc), changed);
}

#[test]
fn data_that_is_kept_or_is_autocads_own_is_not_reported() {
    let header = ["9 $ACADVER", "1 AC1032"];
    // An object Kition CAD does not know is written back with its XDATA.
    let unknown = ["0 ACME_WIDGET", "5 A2", "8 0", "1001 ACME", "1000 part-42"];
    let entities = [line(&["1001 ACAD", "1000 note"]), unknown.to_vec()].concat();
    let objects = ["0 DICTIONARY", "5 C", "330 0", "3 ACAD_GROUP", "350 D", "3 AcDbVariableDictionary", "350 E"];
    let doc = CadDocument::open("Plan.dxf", &dxf(&header, &entities, &objects)).unwrap();
    assert_eq!(warnings(&doc), Vec::new());
}
