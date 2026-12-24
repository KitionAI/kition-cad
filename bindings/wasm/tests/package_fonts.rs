//! Regression (`regressions/issue-package-fonts`): the page draws the characters the drafting font
//! lacks with the kit's own fonts, files of its package it reads once a drawing's text needs them
//! (Kition platform E9c). Chinese, Japanese, Korean and Russian drew as boxes there. A test binary
//! of its own, in one test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_fonts::{package, shape_stroke};
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

const INTER: &str = "Inter-Variable.ttf";
const DROID: &str = "DroidSansFallbackFull.ttf";
const NANUM: &str = "NanumGothic-Regular.ttf";
/// "Ground floor plan", in Chinese.
const CHINESE: &str = "\u{4e00}\u{5c42}\u{5e73}\u{9762}\u{56fe}";
/// "Drawing", in Korean and in Russian.
const KOREAN: &str = "\u{b3c4}\u{ba74}";
const RUSSIAN: &str = "\u{427}\u{435}\u{440}\u{442}\u{451}\u{436}";

fn read(file: &str) -> Vec<u8> {
    let fonts = std::env::var_os("KITION_FONTS_DIR")
        .map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-fonts"), std::path::PathBuf::from);
    let paths = ["inter", "droid-sans-fallback", "nanum-gothic"].map(|folder| fonts.join("fonts").join(folder).join(file));
    paths.iter().find_map(|path| std::fs::read(path).ok()).unwrap_or_else(|| panic!("{file} (needs the kition-fonts checkout)"))
}

fn give(file: &str) {
    assert_eq!(CadDocument::add_package_font(file, read(file)), 1, "{file}");
}

fn run(doc: &mut CadDocument, command: &str, params: Value) {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
}

/// A drawing with `lines` of text, as a file.
fn file(lines: &[&str]) -> Vec<u8> {
    let mut doc = CadDocument::create("Plan.dxf", 1600, 1000).unwrap();
    for (at, line) in lines.iter().enumerate() {
        run(&mut doc, "text.add", json!({ "at": [10, 40 * at + 20], "height": 20, "text": line }));
    }
    doc.save(None).unwrap()
}

fn open(bytes: &[u8]) -> CadDocument {
    CadDocument::open("Plan.dxf", bytes).unwrap()
}

fn drawn(doc: &CadDocument) -> Vec<u8> {
    let (width, height) = (doc.width(), doc.height());
    doc.render_area(0, 0, width as i32, height as i32, 800, 600).unwrap()
}

/// How many of the characters of `text` draw as the missing-glyph box, and how many from a font.
fn shapes(text: &str) -> (usize, usize) {
    let shaped = shape_stroke(text, 1.0, 1.0, 0.0);
    (shaped.strokes.iter().filter(|stroke| stroke.len() == 5 && stroke.first() == stroke.last()).count(), shaped.glyphs.len())
}

#[test]
fn a_drawing_asks_for_the_fonts_its_text_needs() {
    let nothing: [&str; 0] = [];
    let (latin, all) = (file(&["Plan 1:50"]), file(&["Plan 1:50", CHINESE, KOREAN, RUSSIAN]));

    // What an engine with every font from the start draws.
    package::as_in_a_page();
    [INTER, DROID, NANUM].into_iter().for_each(give);
    let every_font = drawn(&open(&all));
    assert_eq!(shapes(&format!("AB {CHINESE}{KOREAN}{RUSSIAN}")), (0, CHINESE.chars().count() + KOREAN.chars().count() + RUSSIAN.chars().count()));

    // A drawing the drafting font draws alone needs none.
    package::as_in_a_page();
    let doc = open(&latin);
    assert_eq!(doc.package_fonts(), nothing);
    let _ = drawn(&doc);
    assert_eq!(doc.package_fonts(), nothing);

    // A drawing asks for those of its words before it is drawn; until one came they are boxes. It is
    // laid out again then, whichever file comes first, and stays as it was opened.
    let doc = open(&all);
    assert_eq!(doc.package_fonts(), [INTER, DROID, NANUM]);
    assert_eq!(shapes(CHINESE), (CHINESE.chars().count(), 0));
    let revision = doc.revision();
    let boxes = drawn(&doc);
    assert!(boxes != every_font);
    [NANUM, INTER].into_iter().for_each(give);
    assert_eq!(doc.package_fonts(), [DROID]);
    let some = drawn(&doc);
    assert!(some != boxes && some != every_font);
    give(DROID);
    assert_eq!(doc.package_fonts(), nothing);
    assert!(drawn(&doc) == every_font);
    assert_eq!((doc.revision(), doc.dirty()), (revision, false));

    // Text a command writes: what the page draws of it next asks for its font.
    package::as_in_a_page();
    let mut doc = open(&latin);
    assert_eq!(doc.package_fonts(), nothing);
    run(&mut doc, "text.add", json!({ "at": [10, 80], "height": 20, "text": CHINESE }));
    let _ = drawn(&doc);
    assert_eq!(doc.package_fonts(), [DROID]);

    // A file that could not be read is not asked for again, and the drawing says nothing of it.
    assert_eq!(CadDocument::add_package_font(DROID, Vec::new()), 0);
    let _ = drawn(&doc);
    assert_eq!(doc.package_fonts(), nothing);
    assert_eq!(shapes(CHINESE), (CHINESE.chars().count(), 0));
}
