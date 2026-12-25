//! The editor's engine has no installed fonts: it says when a drawing has a character it cannot
//! draw, and draws it once it is given a font that has it (the editor's `lazyFonts`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_kit::{CadDocument, add_font, wants_fonts};
use kition_kit::KitDocument;
use serde_json::json;

/// A character no font has (an unassigned code point), so no installed font stands in for the one
/// given here.
const MISSING: &str = "\u{378}";

/// A TrueType font of one glyph, a square the width of its em, for `c`.
fn square_font(c: char) -> Vec<u8> {
    fn u16s(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }
    fn u32s(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }
    // One contour of four points on the curve, its coordinates as differences.
    let minus = 0u16.wrapping_sub(1000);
    let glyf = u16s(&[1, 0, 0, 1000, 1000, 3, 0, 0x0101, 0x0101, 0, 1000, 0, minus, 0, 0, 1000, 0]);
    let code = u32::from(c);
    let cmap = [u16s(&[0, 1, 3, 10]), u32s(&[12]), u16s(&[12, 0]), u32s(&[28, 0, 1, code, code, 1])].concat();
    let head = [u32s(&[0x0001_0000, 0, 0, 0x5F0F_3CF5]), u16s(&[0, 1000]), u32s(&[0; 4]), u16s(&[0, 0, 1000, 1000, 0, 8, 2, 0, 0])].concat();
    let hhea = [u32s(&[0x0001_0000]), u16s(&[1000, 0, 0, 1000, 0, 0, 1000, 1, 0, 0, 0, 0, 0, 0, 0, 2])].concat();
    let maxp = [u32s(&[0x0001_0000]), u16s(&[2, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0])].concat();
    let tables: [(&[u8; 4], Vec<u8>); 7] = [
        (b"cmap", cmap),
        (b"glyf", glyf.clone()),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", u16s(&[1000, 0, 1000, 0])),
        (b"loca", u16s(&[0, 0, u16::try_from(glyf.len() / 2).unwrap()])),
        (b"maxp", maxp),
    ];
    let mut font = [u32s(&[0x0001_0000]), u16s(&[7, 64, 2, 48])].concat();
    let mut at = font.len() + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, table) in &tables {
        let (offset, length) = (u32::try_from(at).unwrap(), u32::try_from(table.len()).unwrap());
        font.extend_from_slice(*tag);
        font.extend(u32s(&[0, offset, length]));
        body.extend_from_slice(table);
        body.resize(body.len().next_multiple_of(4), 0);
        at = 12 + 16 * tables.len() + body.len();
    }
    font.extend(body);
    font
}

#[test]
fn a_character_the_engine_cannot_draw_is_drawn_once_a_font_has_it() {
    let mut doc = CadDocument::create("Plan.dxf", 0, 0).unwrap();
    doc.execute("text.add", json!({ "at": [100, 100], "height": 100, "text": MISSING })).unwrap();
    let picture = |doc: &CadDocument| doc.render(0.0, 0.0, 0.25, 400, 300).unwrap();
    let boxed = picture(&doc);
    assert!(wants_fonts(), "the box it drew asks for a font");
    assert!(!wants_fonts(), "asked once");

    assert_eq!(add_font(b"not a font"), 0);
    assert_eq!(add_font(&square_font(MISSING.chars().next().unwrap())), 1);
    assert_ne!(picture(&doc), boxed, "the same drawing is drawn again with the font");
    assert!(!wants_fonts());
}
