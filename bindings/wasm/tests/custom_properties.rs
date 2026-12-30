//! regressions/issue-dxf-custom-properties: the drawing properties of a DXF are in the DXF saved from
//! it. A header has the custom ones as pairs of the same two variables, again for each, so the drawing
//! held the last pair alone and the save wrote none; nothing said so.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::json;

const NAME: &str = "$CUSTOMPROPERTYTAG";
const VALUE: &str = "$CUSTOMPROPERTY";

/// The drawing properties of a DXF in the order of its header: each variable and its text.
fn properties(dxf: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8(dxf.to_vec()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let known = ["$TITLE", "$SUBJECT", "$AUTHOR", "$KEYWORDS", "$COMMENTS", NAME, VALUE];
    lines.windows(3).filter(|w| known.contains(&w[0]) && w[1].trim() == "1").map(|w| (w[0].to_owned(), w[2].to_owned())).collect()
}

fn file(properties: &[(String, String)]) -> Vec<u8> {
    let header: String = properties.iter().map(|(name, text)| format!("9\n{name}\n1\n{text}\n")).collect();
    format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n{header}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n").into_bytes()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect()
}

fn edit(doc: &mut CadDocument) {
    doc.execute("line.add", json!({ "points": [[0, 5], [10, 5]] })).unwrap();
}

#[test]
fn the_drawing_properties_of_a_dxf_are_in_the_next_save() {
    let mut all = pairs(&[("$TITLE", "Site plan"), ("$AUTHOR", "Ann"), ("$COMMENTS", "")]);
    // More than nine, so their order is that of numbers; a name twice, and a value left empty.
    for n in 1..=12 {
        all.push((NAME.into(), if n == 7 { "Project".into() } else { format!("Property {n}") }));
        all.push((VALUE.into(), if n == 3 { String::new() } else { (n * 100).to_string() }));
    }
    all.extend(pairs(&[(NAME, "Project"), (VALUE, "North wing")]));
    let source = file(&all);
    assert_eq!(properties(&source), all);

    let mut doc = CadDocument::open("Site.dxf", &source).unwrap();
    assert!(!doc.check().iter().any(|d| d.code == "cad.not-kept"), "nothing of the file is left out");
    edit(&mut doc);
    let saved = doc.save(Some("Site.dxf")).unwrap();
    assert_eq!(properties(&saved), all);

    // Again from the saved file, and through a .kcad.
    let mut again = CadDocument::open("Site.dxf", &saved).unwrap();
    edit(&mut again);
    assert_eq!(properties(&again.save(Some("Site.dxf")).unwrap()), all);
    let kcad = doc.save(Some("Site.kcad")).unwrap();
    let mut native = CadDocument::open("Site.kcad", &kcad).unwrap();
    edit(&mut native);
    assert_eq!(properties(&native.save(Some("Site.dxf")).unwrap()), all);
}

/// Damaged pairs: each half that is there is kept, with an empty one for the half that is not.
#[test]
fn half_a_custom_property_does_not_take_the_next_ones_half() {
    let source = file(&pairs(&[(NAME, "Project"), (NAME, "Client"), (VALUE, "Ann"), (VALUE, "loose")]));
    let mut doc = CadDocument::open("Site.dxf", &source).unwrap();
    edit(&mut doc);
    let expected = pairs(&[(NAME, "Project"), (VALUE, ""), (NAME, "Client"), (VALUE, "Ann"), (NAME, ""), (VALUE, "loose")]);
    assert_eq!(properties(&doc.save(Some("Site.dxf")).unwrap()), expected);
}

/// Who saved the drawing last, its revision, the base of its links and its times stay too, also through
/// a `.kcad`. A time that is not set is not written.
#[test]
fn who_saved_a_dxf_and_when_are_in_the_next_save() {
    let texts = [("$LASTSAVEDBY", "Ben"), ("$REVISIONNUMBER", "7"), ("$HYPERLINKBASE", "https://example.com/")];
    let times = [("$TDCREATE", "2461000.25"), ("$TDUCREATE", "2461000.5"), ("$TDUPDATE", "2461040.75"), ("$TDUUPDATE", "2461041.0")];
    let texts = texts.map(|(name, text)| (name, "1", text));
    let all: Vec<(&str, &str, &str)> = texts.into_iter().chain(times.map(|(name, days)| (name, "40", days))).collect();
    let header: String = all.iter().chain(&[("$TDINDWG", "40", "0.0")]).map(|(name, code, value)| format!("9\n{name}\n{code}\n{value}\n")).collect();
    let source =
        format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n{header}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n").into_bytes();
    let kept = |dxf: &[u8]| {
        let text = String::from_utf8(dxf.to_vec()).unwrap();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        assert!(!lines.contains(&"$TDINDWG"));
        all.iter().all(|(name, code, value)| lines.windows(3).any(|w| w == [*name, *code, *value]))
    };
    let mut doc = CadDocument::open("Site.dxf", &source).unwrap();
    edit(&mut doc);
    assert!(kept(&doc.save(Some("Site.dxf")).unwrap()));
    let kcad = doc.save(Some("Site.kcad")).unwrap();
    let mut native = CadDocument::open("Site.kcad", &kcad).unwrap();
    edit(&mut native);
    assert!(kept(&native.save(Some("Site.dxf")).unwrap()));
}
