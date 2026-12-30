//! A save as DWG tells what of the drawing properties the file goes without before it writes it.
#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_engine::Session;
use kition_cad_engine::cmd::file::{IoHooks, set_io};
use kition_cad_engine::doc::{Common, Drawing, EntityKind, HVal, RawTag, Space, Unknown};
use kition_cad_geom::Vec3;
use serde_json::{Value, json};

/// The real file formats, and a folder of its own for the test `name`.
fn folder(name: &str) -> std::path::PathBuf {
    set_io(IoHooks {
        read: |bytes, name| kition_cad_io::read_file(bytes, name).map_err(|e| e.to_string()),
        write: |d, name| kition_cad_io::write(d, name).map_err(|e| e.to_string()),
    });
    let dir = std::env::temp_dir().join(format!("kition-cad-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `d` saved as a DWG by the command: its result, and the drawing read from the file.
fn saved_as_dwg(s: &mut Session, dir: &std::path::Path) -> (Value, Drawing) {
    let path = dir.join("Saved.dwg");
    let result = s.execute("file.saveAs", &json!({ "path": path.to_string_lossy() })).unwrap();
    (result, kition_cad_io::read(&std::fs::read(&path).unwrap(), "Saved.dwg").unwrap())
}

/// A drawing property set by the command is text, also one of digits, and is in the file.
#[test]
fn a_property_of_digits_is_in_the_dwg() {
    let dir = folder("dwg-digits");
    let mut s = Session::empty();
    s.open_drawing(Drawing::new_metric(), "New.dxf", None);
    for (name, value) in
        [("TITLE", json!("2026")), ("REVISIONNUMBER", json!(7)), ("CUSTOMPROPERTYTAG1", json!("Job")), ("CUSTOMPROPERTY1", json!("007"))]
    {
        s.execute("variable.set", &json!({ "name": name, "value": value })).unwrap();
    }
    assert_eq!(s.execute("variable.get", &json!({ "name": "TITLE" })).unwrap()["value"], "2026");
    let (result, back) = saved_as_dwg(&mut s, &dir);
    assert!(result.get("notSavedProperties").is_none(), "{result}");
    for (name, text) in [("TITLE", "2026"), ("REVISIONNUMBER", "7"), ("CUSTOMPROPERTYTAG1", "Job"), ("CUSTOMPROPERTY1", "007")] {
        assert_eq!(back.header.str(name, "(none)"), text, "{name}");
    }
    // One set to digits is too long like any other, and told.
    s.execute("variable.set", &json!({ "name": "TITLE", "value": "1".repeat(70_000) })).unwrap();
    assert_eq!(saved_as_dwg(&mut s, &dir).0["notSavedProperties"], json!({ "bytes of TITLE": 4466 }));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A property is one with the `$` of its header variable too.
#[test]
fn a_property_named_as_the_header_does_is_text() {
    let dir = folder("dwg-dollar");
    let mut s = Session::empty();
    s.open_drawing(Drawing::new_metric(), "New.dxf", None);
    for (name, value) in [("$TITLE", json!("007")), ("$customproperty1", json!(12)), (" $CustomPropertyTag1 ", json!("Job"))] {
        s.execute("variable.set", &json!({ "name": name, "value": value })).unwrap();
    }
    assert_eq!(s.execute("variable.get", &json!({ "name": "$TITLE" })).unwrap()["value"], "007");
    let (result, back) = saved_as_dwg(&mut s, &dir);
    assert!(result.get("notSavedProperties").is_none(), "{result}");
    for (name, text) in [("TITLE", "007"), ("CUSTOMPROPERTYTAG1", "Job"), ("CUSTOMPROPERTY1", "12")] {
        assert_eq!(back.header.str(name, "(none)"), text, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A property set to what it is leaves the drawing as it is, and what is undone can be done again: set to
/// a number, to its text, and where the drawing holds a number.
#[test]
fn a_property_set_to_what_it_is_keeps_the_redo() {
    for held_as_number in [false, true] {
        for again in [json!(7), json!("7"), json!(7.0)] {
            let mut d = Drawing::new_metric();
            if held_as_number {
                d.header.set_i64("TITLE", 7);
            }
            let mut s = Session::empty();
            s.open_drawing(d, "New.dxf", None);
            s.execute("variable.set", &json!({ "name": "TITLE", "value": 7 })).unwrap();
            s.cmdline("circle 4,4 1").unwrap();
            s.undo().unwrap();
            assert_eq!(s.doc().unwrap().model.iter().count(), 0);
            let set = s.execute("variable.set", &json!({ "name": "TITLE", "value": again })).unwrap();
            assert_eq!(set["value"], "7");
            s.redo().unwrap();
            assert_eq!(s.doc().unwrap().model.iter().count(), 1, "{held_as_number} {again}");
        }
    }
}

/// Zero is one number, with a sign or without: set to the other one, a property stays as it is.
#[test]
fn a_property_of_zero_set_to_zero_keeps_the_redo() {
    for held_as_number in [false, true] {
        for (first, again) in [(0.0, -0.0), (-0.0, 0.0)] {
            let mut d = Drawing::new_metric();
            if held_as_number {
                d.header.set_f64("TITLE", first);
            }
            let mut s = Session::empty();
            s.open_drawing(d, "New.dxf", None);
            s.execute("variable.set", &json!({ "name": "TITLE", "value": first })).unwrap();
            s.cmdline("circle 4,4 1").unwrap();
            s.undo().unwrap();
            assert_eq!(s.doc().unwrap().model.iter().count(), 0);
            let held = s.execute("variable.get", &json!({ "name": "TITLE" })).unwrap();
            let set = s.execute("variable.set", &json!({ "name": "TITLE", "value": again })).unwrap();
            assert_eq!(set["value"], held["value"]);
            // A text keeps its sign; a number is held in the drawing's KDM state, where zero has none.
            assert_eq!(set["value"], if first.is_sign_negative() && !held_as_number { "-0" } else { "0" });
            s.redo().unwrap();
            assert_eq!(s.doc().unwrap().model.iter().count(), 1, "{held_as_number} {first} {again}");
        }
    }
}

/// A drawing may hold a point where a property has its text: the DWG goes without it, and that is told by
/// the property's name, and by its number where it is a custom one.
#[test]
fn a_property_that_holds_a_point_is_told() {
    let dir = folder("dwg-point");
    let mut d = Drawing::new_metric();
    let point = HVal::Point(Vec3::new(1.0, 2.0, 3.0));
    d.header.set("TITLE", point.clone());
    d.header.set_str("CUSTOMPROPERTYTAG1", "Origin");
    d.header.set("CUSTOMPROPERTY1", point.clone());
    d.header.set("CUSTOMPROPERTY2", point.clone());
    // Two names that begin alike, of which one is told.
    let long = "a".repeat(40);
    d.header.set_str("CUSTOMPROPERTYTAG3", &long);
    d.header.set_str("CUSTOMPROPERTY3", "text");
    d.header.set_str("CUSTOMPROPERTYTAG4", &format!("{long}b"));
    d.header.set("CUSTOMPROPERTY4", point);
    d.header.set_str("AUTHOR", "Ann");
    let mut s = Session::empty();
    s.open_drawing(d, "New.dxf", None);
    let (result, back) = saved_as_dwg(&mut s, &dir);
    let fourth = format!("point of CUSTOMPROPERTY4 ({long})");
    let lost = json!({ "point of TITLE": 1, "point of CUSTOMPROPERTY1 (Origin)": 1, "point of CUSTOMPROPERTY2": 1, fourth.as_str(): 1 });
    assert_eq!(result["notSavedProperties"], lost);
    let line =
        format!("Not saved of the drawing properties: 1 point of CUSTOMPROPERTY1 (Origin), 1 point of CUSTOMPROPERTY2, 1 {fourth}, 1 point of TITLE");
    assert!(s.log.contains(&line), "{:?}", s.log);
    assert_eq!((back.header.str("AUTHOR", ""), back.header.str("CUSTOMPROPERTYTAG1", "")), ("Ann".to_owned(), "Origin".to_owned()));
    assert!(back.header.get("TITLE").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A DXF has a property as text too: one that holds a point is told, by a save and with the bytes alone.
#[test]
fn a_save_as_dxf_tells_the_property_that_holds_a_point() {
    let dir = folder("dxf-point");
    let mut d = Drawing::new_metric();
    d.header.set("TITLE", HVal::Point(Vec3::new(1.0, 2.0, 3.0)));
    d.header.set_str("AUTHOR", "Ann");
    let mut s = Session::empty();
    s.open_drawing(d, "Old.dxf", None);
    let path = dir.join("Saved.dxf");
    let result = s.execute("file.saveAs", &json!({ "path": path.to_string_lossy() })).unwrap();
    let lost = json!({ "point of TITLE": 1 });
    assert_eq!(result["notSavedProperties"], lost);
    assert!(result.get("notSaved").is_none(), "{result}");
    assert!(s.log.iter().any(|l| l == "Not saved of the drawing properties: 1 point of TITLE"), "{:?}", s.log);
    assert_eq!(s.execute("file.bytes", &json!({})).unwrap()["notSavedProperties"], lost);
    let back = kition_cad_io::read(&std::fs::read(&path).unwrap(), "Saved.dxf").unwrap();
    assert!(back.header.get("TITLE").is_none() && back.header.str("AUTHOR", "") == "Ann");
    // What was read back holds no point any more.
    s.open_drawing(back, "Saved.dxf", None);
    assert!(s.execute("file.bytes", &json!({})).unwrap().get("notSavedProperties").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// An object type may have any name, also that of what is told of a property: each has its own list.
#[test]
fn objects_and_properties_that_are_not_saved_are_told_apart() {
    let dir = folder("dwg-one-name");
    let mut d = Drawing::new_metric();
    d.header.set_str("TITLE", &"a".repeat(70_000));
    let kind = Unknown { dxf_type: "bytes of TITLE".into(), tags: vec![RawTag { code: 8, value: "0".into() }] };
    d.add(&Space::Model, Common::default(), EntityKind::Unknown(kind)).unwrap();
    let mut s = Session::empty();
    s.open_drawing(d, "New.dxf", None);
    let result = saved_as_dwg(&mut s, &dir).0;
    assert_eq!(result["notSaved"], json!({ "bytes of TITLE": 1 }));
    assert_eq!(result["notSavedProperties"], json!({ "bytes of TITLE": 4466 }));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_as_dwg_tells_what_it_goes_without_before_the_file_is_written() {
    let dir = folder("dwg-tells");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();

    // A DXF with three properties that are too long, a custom one among them, 257 custom ones and one
    // more that is empty.
    let mut d = Drawing::new_metric();
    d.header.set_str("COMMENTS", &"a".repeat(70_000));
    d.header.set_str("TITLE", &format!("{}\\U+0041", "a".repeat(65_528)));
    for i in 1..=258 {
        let (name, value) = if i == 2 { (String::new(), String::new()) } else { (format!("Own {i}"), format!("Value {i}")) };
        d.header.set_str(&format!("CUSTOMPROPERTYTAG{i}"), &name);
        d.header.set_str(&format!("CUSTOMPROPERTY{i}"), &value);
    }
    // Seven bytes each: the DWG's code page does not have them.
    d.header.set_str("CUSTOMPROPERTY3", &"\u{56fe}".repeat(10_000));
    std::fs::write(path("Site.dxf"), kition_cad_io::write(&d, "Site.dxf").unwrap()).unwrap();
    let mut s = Session::new();
    s.execute("file.open", &json!({ "path": path("Site.dxf") })).unwrap();

    let line = "Not saved of the drawing properties: 4466 bytes of COMMENTS, 13 bytes of TITLE, \
                4466 bytes of the custom property Own 3, 1 custom property (no name, no value), 1 custom property (past 256)";
    let lost = json!({
        "bytes of COMMENTS": 4466,
        "bytes of TITLE": 13,
        "bytes of the custom property Own 3": 4466,
        "custom property (no name, no value)": 1,
        "custom property (past 256)": 1,
    });
    let times = |s: &Session| s.log.iter().filter(|l| *l == line).count();

    // It is told while there is no file: this one cannot be written.
    s.execute("file.saveAs", &json!({ "path": path("no such folder/Site.dwg") })).unwrap_err();
    assert_eq!(times(&s), 1, "{:?}", s.log);

    let saved = s.execute("file.saveAs", &json!({ "path": path("Site.dwg") })).unwrap();
    assert_eq!((times(&s), &saved["notSavedProperties"]), (2, &lost));
    let back = kition_cad_io::read(&std::fs::read(path("Site.dwg")).unwrap(), "Site.dwg").unwrap();
    assert!(back.header.str("COMMENTS", "") == "a".repeat(65_534) && back.header.str("TITLE", "") == "a".repeat(65_528));
    assert_eq!(back.header.str("CUSTOMPROPERTYTAG1", ""), "Own 1");
    // The empty one is not there, so the third is the second.
    assert_eq!(back.header.str("CUSTOMPROPERTYTAG2", ""), "Own 3");
    assert!(back.header.str("CUSTOMPROPERTY2", "") == "\u{56fe}".repeat(9_362));
    assert_eq!(back.header.str("CUSTOMPROPERTYTAG256", ""), "Own 257");
    assert_eq!(back.header.str("CUSTOMPROPERTY256", ""), "Value 257");
    assert!(back.header.get("CUSTOMPROPERTYTAG257").is_none());

    // The drawing still has all of them, so a save over the DWG and its bytes tell the same.
    assert_eq!(s.execute("file.save", &json!({})).unwrap()["notSavedProperties"], lost);
    assert_eq!(s.execute("file.bytes", &json!({ "format": "dwg" })).unwrap()["notSavedProperties"], lost);
    assert_eq!(times(&s), 4);

    // A DXF has all of them.
    assert!(s.execute("file.saveAs", &json!({ "path": path("All.dxf") })).unwrap().get("notSavedProperties").is_none());
    assert_eq!(times(&s), 4);
    let _ = std::fs::remove_dir_all(&dir);
}
