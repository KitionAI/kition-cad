//! How a drawing and the DXF it was opened from differ, told before the file is written over. What
//! the file holds and the drawing does not (text in a code page that is not known, a spline off the
//! drawing plane) keeps the file from being saved over; what a DXF of ours goes without (a later
//! release, solids, objects, dimension settings, extended data and classes of other programs) is
//! told, by the check and in the editor's state, and the save goes on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

/// A drawing another program wrote: R2018, with a class, an object, an entity's extended data and a
/// solid whose geometry is in a section of its own.
const FOREIGN: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n0\nENDSEC\n0\nSECTION\n2\nCLASSES\n0\nCLASS\n1\nROOM_TAG\n2\nAcDbRoomTag\n3\nRooms\n90\n0\n91\n1\n280\n0\n281\n0\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\nA1\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n1001\nROOM_SCHEDULE\n1000\nRoom 12\n0\n3DSOLID\n5\nA2\n100\nAcDbEntity\n8\n0\n100\nAcDbModelerGeometry\n290\n1\n2\n{B7A7D3C5}\n0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n0\nDICTIONARY\n5\nC\n100\nAcDbDictionary\n281\n1\n3\nROOMS\n350\nD0\n0\nROOM_TABLE\n5\nD0\n330\nC\n0\nENDSEC\n0\nSECTION\n2\nACDSDATA\n70\n2\n71\n2\n0\nENDSEC\n0\nEOF\n";

/// A drawing in a code page this reader does not know, with a spline that climbs.
const UNREAD: &[u8] = b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$DWGCODEPAGE\n3\nANSI_1361\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\nA1\n8\n0\n10\n0.0\n20\n0.0\n40\n2.5\n1\n\xb0\xa1\n0\nSPLINE\n5\nB1\n8\n0\n70\n8\n71\n3\n72\n8\n73\n4\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1\n10\n0\n20\n0\n30\n0\n10\n1\n20\n2\n30\n1\n10\n3\n20\n2\n30\n2\n10\n4\n20\n0\n30\n3\n0\nENDSEC\n0\nEOF\n";

fn told(doc: &CadDocument) -> Vec<String> {
    doc.check().into_iter().filter(|d| d.code == "cad.not-kept").map(|d| d.message).collect()
}

fn kinds(doc: &CadDocument, key: &str) -> Vec<String> {
    let state = doc.inspect().unwrap();
    state[key].as_array().map(|list| list.iter().map(|loss| loss["kind"].as_str().unwrap().to_owned()).collect()).unwrap_or_default()
}

/// Whether the editor is told that the next save over the file is refused.
fn save_refused(doc: &CadDocument) -> bool {
    doc.inspect().unwrap()["saveRefused"] == json!(true)
}

fn edit(doc: &mut CadDocument) {
    doc.execute("line.add", json!({ "points": [[0, 5], [10, 5]] })).unwrap();
}

#[test]
fn a_file_of_another_program_is_told_before_it_is_saved_without_it() {
    let mut doc = CadDocument::open("Site.dxf", FOREIGN.as_bytes()).unwrap();
    let said = told(&doc);
    assert_eq!(said.len(), 1, "one diagnostic: {said:?}");
    for word in ["R2018", "a solid", "ROOM_TABLE", "ROOM_SCHEDULE", "ROOM_TAG", ".kcad"] {
        assert!(said[0].contains(word), "{word}: {}", said[0]);
    }
    // The editor has nothing to say until there is a change to save.
    assert_eq!((kinds(&doc, "unread"), kinds(&doc, "notKept")), (vec![], vec![]));
    edit(&mut doc);
    assert_eq!(kinds(&doc, "notKept"), ["release", "solids", "objects", "xdata", "classes"]);
    // The save goes on, and the file is ours from then on.
    let saved = doc.save(Some("Site.dxf")).unwrap();
    doc.mark_saved();
    edit(&mut doc);
    assert_eq!((kinds(&doc, "notKept"), told(&doc)), (vec![], vec![]));
    let again = CadDocument::open("Site.dxf", &saved).unwrap();
    assert_eq!(told(&again), Vec::<String>::new());
}

/// The writer writes `ACAD` data of its own on a dimension (its overrides), so that application's data
/// passed for held wherever it stood, and a save left it out unsaid.
#[test]
fn extended_data_is_held_only_where_it_is_written_again() {
    let file = |entity: &str, data: &str| {
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\n{entity}\n1001\nACAD\n{data}0\nENDSEC\n0\nEOF\n"
        )
    };
    let line = "LINE\n5\nA1\n8\n0\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0";
    let dimension = "DIMENSION\n5\nA2\n8\n0\n10\n0.0\n20\n5.0\n70\n1\n13\n0.0\n23\n0.0\n14\n10.0\n24\n0.0";
    let (size, unknown) = ("1070\n41\n1040\n3.5\n", "1070\n289\n1070\n2\n");
    let overrides = |list: &str| format!("1000\nDSTYLE\n1002\n{{\n{list}1002\n}}\n");
    for (what, entity, data, said) in [
        ("another program's data on a line", line, "1000\nRoom 12\n".to_owned(), true),
        ("a dimension's overrides", dimension, overrides(size), false),
        ("an override the drawing does not have", dimension, overrides(&format!("{size}{unknown}")), true),
        ("other data on a dimension", dimension, "1000\nRoom 12\n1070\n1\n1070\n2\n".to_owned(), true),
    ] {
        let mut doc = CadDocument::open("Site.dxf", file(entity, &data).as_bytes()).unwrap();
        edit(&mut doc);
        let expected: &[&str] = if said { &["xdata"] } else { &[] };
        assert_eq!(kinds(&doc, "notKept"), expected, "{what}");
        assert_eq!(told(&doc).iter().any(|text| text.contains("the extended data of ACAD")), said, "{what}");
        let saved = String::from_utf8(doc.save(Some("Site.dxf")).unwrap()).unwrap();
        assert!(!saved.contains("Room 12"), "{what}: what is told is what the save leaves out");
    }
}

/// A dimension style holds the settings it has a field for. The file's others were left out of the
/// save and nothing said so. One that is as it would be unsaid is no loss.
#[test]
fn a_dimension_styles_other_settings_are_told() {
    let file = |settings: &str| {
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nDIMSTYLE\n0\nDIMSTYLE\n105\n27\n100\nAcDbSymbolTableRecord\n100\nAcDbDimStyleTableRecord\n2\nSite\n70\n0\n{settings}0\nENDTAB\n0\nENDSEC\n0\nEOF\n"
        )
    };
    let held = "41\n2.5\n77\n1\n173\n1\n340\n11\n";
    let unsaid = "172\n0\n283\n1\n289\n3\n345\n0\n371\n-2\n";
    let other = "172\n1\n289\n2\n345\n1F\n371\n30\n";
    for (what, settings, said) in [
        ("settings it holds", held.to_owned(), None),
        ("others as they are unsaid", format!("{held}{unsaid}"), None),
        ("others", format!("{held}{other}"), Some("DIMATFIT, DIMLTYPE, DIMLWD, DIMTOFL")),
    ] {
        let mut doc = CadDocument::open("Site.dxf", file(&settings).as_bytes()).unwrap();
        edit(&mut doc);
        let state = doc.inspect().unwrap();
        let named =
            state["notKept"].as_array().and_then(|list| list.iter().find(|loss| loss["kind"] == "dimStyles")).map(|loss| loss["name"].clone());
        assert_eq!(named, said.map(Value::from), "{what}");
        assert_eq!(told(&doc).iter().any(|text| text.contains("the dimension style settings DIMATFIT")), said.is_some(), "{what}");
        let saved = doc.save(Some("Site.dxf")).unwrap();
        assert_eq!(told(&CadDocument::open("Site.dxf", &saved).unwrap()), Vec::<String>::new(), "{what}: the saved file has none of them");
    }
}

/// The header has the settings for new dimensions too, the current style's and what overrides them.
/// Those a DXF of ours does not write are told with the styles'.
#[test]
fn the_headers_other_dimension_settings_are_told() {
    let file = |settings: &str| {
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n{settings}0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nDIMSTYLE\n0\nDIMSTYLE\n105\n27\n100\nAcDbSymbolTableRecord\n100\nAcDbDimStyleTableRecord\n2\nSite\n70\n0\n172\n1\n0\nENDTAB\n0\nENDSEC\n0\nEOF\n"
        )
    };
    let held = "9\n$DIMSCALE\n40\n50.0\n9\n$DIMSTYLE\n2\nSite\n9\n$DIMTXT\n40\n3.5\n9\n$DIMBLK\n1\n_Oblique\n9\n$DIMTAD\n70\n1\n";
    let unsaid = "9\n$DIMASO\n70\n1\n9\n$DIMSHO\n70\n1\n9\n$DIMTIX\n70\n0\n9\n$DIMATFIT\n70\n3\n9\n$DIMASSOC\n280\n2\n9\n$DIMLDRBLK\n1\n\n9\n$DIMLTYPE\n6\n\n9\n$DIMLWD\n70\n-2\n";
    let other = "9\n$DIMTIX\n70\n1\n9\n$DIMATFIT\n70\n1\n9\n$DIMASSOC\n280\n0\n9\n$DIMLDRBLK\n1\n_Dot\n9\n$DIMTOFL\n70\n1\n";
    // DIMTOFL is the style's own as well: it is told once.
    for (what, settings, said) in [
        ("settings a save writes", held.to_owned(), "DIMTOFL"),
        ("others as they are unsaid", format!("{held}{unsaid}"), "DIMTOFL"),
        ("others", format!("{held}{other}"), "DIMASSOC, DIMATFIT, DIMLDRBLK, DIMTIX, DIMTOFL"),
    ] {
        let mut doc = CadDocument::open("Site.dxf", file(&settings).as_bytes()).unwrap();
        edit(&mut doc);
        assert_eq!(told(&doc).len(), 1, "{what}");
        assert!(told(&doc)[0].contains(&format!("the dimension style settings {said}")), "{what}: {:?}", told(&doc));
        assert_eq!(kinds(&doc, "notKept"), ["dimStyles"], "{what}: the editor is told");
        let saved = doc.save(Some("Site.dxf")).unwrap();
        assert_eq!(told(&CadDocument::open("Site.dxf", &saved).unwrap()), Vec::<String>::new(), "{what}: the saved file has none of them");
    }
}

/// What is not told is in the save: the settings of a style and of the header with their values, and the
/// arrow blocks and the text font by what their handles name.
#[test]
fn the_settings_nothing_is_told_of_are_in_the_save() {
    let record = |kind: &str, handle: &str, name: &str, rest: &str| format!("0\n{kind}\n5\n{handle}\n2\n{name}\n{rest}");
    let table = |kind: &str, records: &str| format!("0\nTABLE\n2\n{kind}\n{records}0\nENDTAB\n");
    let settings = "40\n2.0\n41\n2.5\n77\n1\n173\n1\n271\n3\n340\n11\n342\n1B\n343\n1C\n344\n1B\n";
    let header = "9\n$DIMSCALE\n40\n50.0\n9\n$DIMTXT\n40\n3.5\n9\n$DIMTAD\n70\n1\n9\n$DIMBLK\n1\n_Oblique\n";
    let tables = [
        table("STYLE", &record("STYLE", "11", "Notes", "3\nromans.shx\n")),
        table("DIMSTYLE", &format!("0\nDIMSTYLE\n105\n27\n2\nSite\n70\n0\n{settings}")),
        table("BLOCK_RECORD", &[record("BLOCK_RECORD", "1B", "_Oblique", ""), record("BLOCK_RECORD", "1C", "_Dot", "")].concat()),
    ];
    let file =
        format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n{header}0\nENDSEC\n0\nSECTION\n2\nTABLES\n{}0\nENDSEC\n0\nEOF\n", tables.concat());
    let mut doc = CadDocument::open("Site.dxf", file.as_bytes()).unwrap();
    edit(&mut doc);
    assert_eq!(kinds(&doc, "notKept"), Vec::<String>::new());
    let saved = String::from_utf8(doc.save(Some("Site.dxf")).unwrap()).unwrap();
    let lines: Vec<&str> = saved.lines().map(str::trim).collect();
    let groups: Vec<(&str, &str)> = lines.chunks(2).filter_map(|pair| Some((*pair.first()?, *pair.get(1)?))).collect();
    // The groups of the record of this type and name, and the name of the record with a handle.
    let record_of = |kind: &str, name: &str| -> Vec<(&str, &str)> {
        let starts = groups.iter().enumerate().filter(|(_, group)| **group == ("0", kind)).map(|(i, _)| i + 1);
        let mut found = starts.map(|start| groups[start..].iter().copied().take_while(|(code, _)| *code != "0").collect::<Vec<_>>());
        found.find(|record| record.contains(&("2", name))).unwrap_or_else(|| panic!("no {kind} {name}"))
    };
    let style = record_of("DIMSTYLE", "Site");
    let value = |code: &str| style.iter().find(|group| group.0 == code).map(|group| group.1).unwrap_or_default();
    for (code, held) in [("40", "2.0"), ("41", "2.5"), ("77", "1"), ("173", "1"), ("271", "3")] {
        assert_eq!(value(code), held, "group {code} of the style");
    }
    for (code, kind, name) in
        [("340", "STYLE", "Notes"), ("342", "BLOCK_RECORD", "_Oblique"), ("343", "BLOCK_RECORD", "_Dot"), ("344", "BLOCK_RECORD", "_Oblique")]
    {
        assert!(record_of(kind, name).contains(&("5", value(code))), "group {code} is the handle of {name}");
    }
    for (variable, code, held) in [("$DIMSCALE", "40", "50.0"), ("$DIMTXT", "40", "3.5"), ("$DIMTAD", "70", "1"), ("$DIMBLK", "1", "_Oblique")] {
        let at = groups.iter().position(|group| *group == ("9", variable)).unwrap_or_else(|| panic!("no {variable}"));
        assert_eq!(groups[at + 1], (code, held), "{variable}");
    }
}

/// A comment on the drawing changes nothing of its file: the bytes it came in are saved, also where
/// the drawing does not hold all of them, and also when it was opened on the KDM state the host stored
/// (that open kept no bytes, so the comment waited for a save that was refused).
#[test]
fn a_comment_leaves_the_file_as_it_came() {
    for file in [FOREIGN.as_bytes(), UNREAD] {
        let snapshot = CadDocument::open("Site.dxf", file).unwrap().snapshot().unwrap();
        let stored = CadDocument::open_with_kdm_state("Site.dxf", file, &snapshot, &[]).unwrap();
        for (how, mut doc) in [("opened", CadDocument::open("Site.dxf", file).unwrap()), ("opened with its state", stored)] {
            doc.execute("comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 1, "y": 1 } }, "body": "Here" })).unwrap();
            assert!(doc.dirty());
            assert_eq!((kinds(&doc, "notKept"), save_refused(&doc)), (vec![], false), "{how}: the editor saves it by itself");
            assert_eq!(doc.save(None).unwrap(), file, "{how}");
            assert_eq!(doc.save(Some("Site.dxf")).unwrap(), file, "{how}");
            doc.mark_saved();
            assert!(!doc.dirty());
            edit(&mut doc);
            assert_eq!(save_refused(&doc), file == UNREAD, "{how}: a changed drawing");
            assert_eq!(doc.save(Some("Site.dxf")).is_err(), file == UNREAD, "{how}: a changed drawing");
        }
    }
}

/// Saving a drawing nobody changed takes nothing from its file either.
#[test]
fn a_save_without_a_change_is_not_refused() {
    let doc = CadDocument::open("Site.dxf", UNREAD).unwrap();
    assert_eq!(doc.save(Some("Site.dxf")).unwrap(), UNREAD);
}

#[test]
fn a_file_the_drawing_does_not_hold_all_of_is_not_saved_over() {
    let mut doc = CadDocument::open("Site.dxf", UNREAD).unwrap();
    assert_eq!(kinds(&doc, "unread"), ["codePage", "flatSpline"], "told as it opens");
    let said = told(&doc);
    assert!(said.len() == 1 && said[0].contains("ANSI_1361") && said[0].contains("spline"), "{said:?}");
    edit(&mut doc);
    let refused = doc.save(Some("Site.dxf")).unwrap_err();
    for word in ["Site.dxf is not saved over", "ANSI_1361", "spline", ".kcad"] {
        assert!(refused.contains(word), "{word}: {refused}");
    }
    // The same file by another spelling: on many disks the save would write over it all the same.
    for name in ["site.DXF", "./Site.dxf", "plans//Site.dxf"] {
        assert!(doc.save(Some(name)).unwrap_err().contains("is not saved over"), "{name}");
    }
    // Under another name, and as a Kition Drawing.
    let copy = doc.save(Some("Site 2.dxf")).unwrap();
    let kcad = doc.save(Some("Site.kcad")).unwrap();
    for (name, bytes) in [("Site 2.dxf", copy), ("Site.kcad", kcad)] {
        let mut again = CadDocument::open(name, &bytes).unwrap();
        assert_eq!((again.inspect().unwrap()["entities"].clone(), told(&again)), (json!(3), vec![]), "{name}");
        edit(&mut again);
        again.save(Some(name)).unwrap();
    }
}

/// A table larger than a drawing here holds: a save over the file would shorten it.
#[test]
fn a_file_whose_table_is_not_read_whole_is_not_saved_over() {
    let cells: String = (0..10_001).map(|row| format!("171\n1\n1\nRoom {row}\n")).collect();
    let file = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nACAD_TABLE\n5\nA1\n8\n0\n100\nAcDbTable\n10\n0.0\n20\n0.0\n91\n10001\n92\n1\n{cells}0\nENDSEC\n0\nEOF\n"
    );
    let mut doc = CadDocument::open("Site.dxf", file.as_bytes()).unwrap();
    assert_eq!(kinds(&doc, "unread"), ["tableCells"]);
    edit(&mut doc);
    let refused = doc.save(Some("Site.dxf")).unwrap_err();
    assert!(refused.contains("is not saved over") && refused.contains("10001 rows by 1 columns"), "{refused}");
    assert!(doc.save(Some("Site 2.dxf")).is_ok(), "under another name");
}

/// A drawing opens on the KDM state the host kept beside its file, too: the file is the same one.
#[test]
fn a_stored_kdm_state_does_not_hide_what_the_file_has() {
    let mut doc = CadDocument::open("Site.dxf", UNREAD).unwrap();
    let snapshot = doc.snapshot().unwrap();
    let mut again = CadDocument::open_with_kdm_state("Site.dxf", UNREAD, &snapshot, &[]).unwrap();
    assert_eq!(kinds(&again, "unread"), ["codePage", "flatSpline"]);
    edit(&mut again);
    assert!(again.save(Some("Site.dxf")).unwrap_err().contains("is not saved over"));
    let mut doc = CadDocument::open("Site.dxf", FOREIGN.as_bytes()).unwrap();
    let snapshot = doc.snapshot().unwrap();
    let again = CadDocument::open_with_kdm_state("Site.dxf", FOREIGN.as_bytes(), &snapshot, &[]).unwrap();
    assert_eq!(told(&again).len(), 1);
}

/// Nothing is told of a file the kit wrote, nor of the drawings it comes with.
#[test]
fn a_drawing_of_ours_has_nothing_to_tell() {
    for name in ["examples/apartment.dxf", "web/public/sample/Sample.dxf", "conformance/basic.dxf"] {
        let bytes = std::fs::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(name)).unwrap();
        let mut doc = CadDocument::open(name, &bytes).unwrap();
        edit(&mut doc);
        let state: Value = doc.inspect().unwrap();
        assert_eq!((told(&doc), state.get("unread"), state.get("notKept")), (vec![], None, None), "{name}");
        doc.save(Some(name)).unwrap();
    }
}
