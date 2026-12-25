//! Regression (`regressions/issue-package-fonts`): the page draws the characters the drafting font
//! lacks with the kit's own fonts, files the kit brings, read once a drawing's text needs them
//! (Kition platform E9c). Chinese, Japanese, Korean and Russian drew as boxes there. A test binary
//! of its own, in one test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_fonts::{line_width, package, shape_stroke};
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

const INTER: &str = "inter/Inter-Variable.ttf";
const DROID: &str = "droid-sans-fallback/DroidSansFallbackFull.ttf";
const NANUM: &str = "nanum-gothic/NanumGothic-Regular.ttf";

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for CadDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    CadDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

/// "Ground floor plan", in Chinese.
const CHINESE: &str = "\u{4e00}\u{5c42}\u{5e73}\u{9762}\u{56fe}";
/// "Drawing", in Korean and in Russian.
const KOREAN: &str = "\u{b3c4}\u{ba74}";
const RUSSIAN: &str = "\u{427}\u{435}\u{440}\u{442}\u{451}\u{436}";

fn read(file: &str) -> Vec<u8> {
    let fonts = std::env::var_os("KITION_RESOURCES_DIR")
        .map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-resources"), std::path::PathBuf::from);
    std::fs::read(fonts.join("fonts").join(file)).unwrap_or_else(|_| panic!("{file} (needs the kition-resources checkout)"))
}

fn give(file: &str) {
    assert!(give_font(file, read(file)), "{file}");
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
    package::fonts_from_package();
    [INTER, DROID, NANUM].into_iter().for_each(give);
    let every_font = drawn(&open(&all));
    assert_eq!(shapes(&format!("AB {CHINESE}{KOREAN}{RUSSIAN}")), (0, CHINESE.chars().count() + KOREAN.chars().count() + RUSSIAN.chars().count()));
    let width = || line_width(&format!("AB {CHINESE}{KOREAN}"), 1.0, 1.0);
    let with_the_fonts = width();

    // A drawing the drafting font draws alone needs none.
    package::fonts_from_package();
    let doc = open(&latin);
    assert_eq!(doc.fonts_wanted(), nothing);
    let _ = drawn(&doc);
    assert_eq!(doc.fonts_wanted(), nothing);

    // A drawing asks for those of its words before it is drawn; until one came they are boxes. It is
    // laid out again then, whichever file comes first, and stays as it was opened.
    let doc = open(&all);
    assert_eq!(doc.fonts_wanted(), [INTER, DROID, NANUM]);
    assert_eq!(shapes(CHINESE), (CHINESE.chars().count(), 0));
    assert!((width() - with_the_fonts).abs() < 1e-3, "the boxes are as wide: {} for {with_the_fonts}", width());
    let revision = doc.revision();
    let boxes = drawn(&doc);
    assert!(boxes != every_font);
    [NANUM, INTER].into_iter().for_each(give);
    assert_eq!(doc.fonts_wanted(), [DROID]);
    let some = drawn(&doc);
    assert!(some != boxes && some != every_font);
    give(DROID);
    assert_eq!(doc.fonts_wanted(), nothing);
    assert!(drawn(&doc) == every_font);
    assert_eq!((doc.revision(), doc.dirty()), (revision, false));

    // Text a command writes: what the page draws of it next asks for its font.
    package::fonts_from_package();
    let mut doc = open(&latin);
    assert_eq!(doc.fonts_wanted(), nothing);
    run(&mut doc, "text.add", json!({ "at": [10, 80], "height": 20, "text": CHINESE }));
    let _ = drawn(&doc);
    assert_eq!(doc.fonts_wanted(), [DROID]);

    // A file that could not be read is not asked for again, and the drawing says nothing of it.
    assert!(!give_font(DROID, Vec::new()));
    let _ = drawn(&doc);
    assert_eq!(doc.fonts_wanted(), nothing);
    assert_eq!(shapes(CHINESE), (CHINESE.chars().count(), 0));
}
