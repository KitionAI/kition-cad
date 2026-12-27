//! Regression (`regressions/issue-host-fonts`): a drawing is set in the fonts installed where the
//! host runs. The kit names the families of its text styles, also where a style names the font's
//! file, takes the files the host lends (engine contract E9b), and says which it has not got. A test
//! binary of its own, in one test: lent fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_fonts::{TextFont, package};
use kition_cad_kit::CadDocument;
use kition_fontbook::testing::{TestFont, collection};
use kition_kit::KitDocument;
use kition_kit::fonts::{FontFamilyEntry, FontFile, FontUse};
use serde_json::{Value, json};

/// "Title", and the Chinese name of the font KaiTi.
const TITLE: &str = "\u{6807}\u{9898}";
const KAITI: &str = "\u{6977}\u{4f53}";

fn run(doc: &mut CadDocument, command: &str, params: Value) {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
}

fn drawn(doc: &CadDocument) -> Vec<u8> {
    doc.render_area(0, 0, doc.width() as i32, doc.height() as i32, 800, 600).unwrap()
}

/// The fonts the check says a drawing's text has not got.
fn substituted(doc: &CadDocument) -> usize {
    doc.check().iter().filter(|found| found.code == "cad.font-substituted").count()
}

#[test]
fn a_drawing_is_set_in_the_fonts_the_host_lends() {
    package::fonts_from_package();
    let mut doc = CadDocument::create("Lent.dxf", 1600, 1000).unwrap();
    assert!(doc.font_families().is_empty(), "the drafting font is the kit's own");
    for (at, (style, font)) in [("Titles", "simkai.ttf"), ("Notes", "Test Sans Bold"), ("Codes", "txt.shx")].into_iter().enumerate() {
        run(&mut doc, "textStyle.open", json!({ "name": style, "fontFamily": font, "current": true }));
        run(&mut doc, "text.add", json!({ "at": [10, 40 * at + 20], "height": 20, "text": format!("AB{TITLE}") }));
    }
    run(&mut doc, "multilineText.add", json!({ "at": [10, 200], "height": 20, "width": 400, "text": r"{\fTest Mono|b0|i1|c0|p0;AB}" }));
    let doc = CadDocument::open("Lent.dxf", &doc.save(None).unwrap()).unwrap();
    let asked = doc.font_families();
    let names = |family: &str, weight, italic| asked.contains(&FontUse { font_family: family.into(), weight: Some(weight), italic: Some(italic) });
    assert!(names("KaiTi", 400, false), "a style's font file is its family's: {asked:?}");
    assert!(names("Test Sans", 700, false) && names("Test Mono", 400, true), "{asked:?}");
    assert!(!asked.iter().any(|font| font.font_family.contains("txt")), "a stroke font is no family: {asked:?}");
    assert_eq!(substituted(&doc), 3, "until they are lent");
    let mut other = CadDocument::create("Other.dxf", 1600, 1000).unwrap();
    run(&mut other, "text.add", json!({ "at": [10, 20], "height": 20, "text": format!("AB{TITLE}") }));
    let (before, others) = (drawn(&doc), drawn(&other));

    // One face of a collection, found by its Chinese name; a bold one.
    let kaiti = collection(&[TestFont::new("Test Hei"), TestFont::new("KaiTi").named(KAITI).chars("AB\u{6807}\u{9898}")]);
    let sans = TestFont::new("Test Sans").style("Bold", 700, false).chars("AB").build();
    let lend = || vec![FontFile { bytes: kaiti.clone(), indices: vec![1] }, FontFile { bytes: sans.clone(), indices: vec![] }];
    CadDocument::set_font_families(&[FontFamilyEntry { font_family: "KaiTi".into(), local_names: vec![KAITI.into()] }]);
    assert_eq!(CadDocument::add_fonts(lend()), 2);
    assert_eq!(CadDocument::add_fonts(lend()), 0, "lent again");
    for font in ["simkai.ttf", KAITI, "KAITI", r"C:\Windows\Fonts\SIMKAI.TTF", "Test Sans Bold"] {
        assert!(TextFont::resolve(font).is_outline(), "{font}");
    }
    assert!(!TextFont::resolve("Test Hei").is_outline(), "the face not lent");
    assert!(drawn(&doc) != before, "the open drawing is set in them");
    assert_eq!(substituted(&doc), 1, "the stroke font file, which is not read");
    assert!(drawn(&other) == others, "a font lent for one drawing draws nothing in another");
}
