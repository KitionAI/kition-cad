//! A DXF older than R2007 holds its text in the code page its `$DWGCODEPAGE` names. The text is
//! read in it, is the same after a save, and a file whose code page is not known says so.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::{Common, Drawing, EntityKind, Line, MText, Space};
use kition_cad_geom::Vec3;

/// "First floor plan", "dimension" and "wall" in Chinese, as text and as the bytes of code page 936.
const PLAN: (&str, &[u8]) = ("\u{4e00}\u{5c42}\u{5e73}\u{9762}\u{56fe}", b"\xd2\xbb\xb2\xe3\xc6\xbd\xc3\xe6\xcd\xbc");
const WALL: (&str, &[u8]) = ("\u{5899}\u{4f53}", b"\xc7\xbd\xcc\xe5");

/// A drawing of `release` that names the code page `page`, with one text on one layer.
fn file(release: &str, page: &str, layer: &[u8], text: &[u8]) -> Vec<u8> {
    let page = if page.is_empty() { String::new() } else { format!("9\n$DWGCODEPAGE\n3\n{page}\n") };
    let head =
        format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{release}\n{page}0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\n");
    let mut out = head.into_bytes();
    out.extend(layer);
    out.extend(b"\n70\n0\n62\n7\n6\nContinuous\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\nA1\n8\n");
    out.extend(layer);
    out.extend(b"\n10\n0.0\n20\n0.0\n30\n0.0\n40\n2.5\n1\n");
    out.extend(text);
    out.extend(b"\n0\nENDSEC\n0\nEOF\n");
    out
}

fn text_of(d: &Drawing) -> (String, String) {
    let found = d.model.iter().find_map(|e| if let EntityKind::Text(t) = &e.kind { Some((t.value.clone(), e.common.layer.clone())) } else { None });
    found.expect("the text")
}

#[test]
fn a_gbk_drawing_edited_and_saved_keeps_its_text() {
    // The width of a door, "%%c" and a character written as its escape, between code page bytes.
    let mut bytes = PLAN.1.to_vec();
    bytes.extend(b" \\U+91CF\\U+00B2 ");
    bytes.extend(WALL.1);
    let read = kition_cad_io::read_file(&file("AC1018", "ANSI_936", WALL.1, &bytes), "plan.dxf").unwrap();
    assert_eq!(read.unread, vec![], "all of the file is in the drawing");
    let mut d = read.drawing;
    let expected = (format!("{} \u{91cf}\u{b2} {}", PLAN.0, WALL.0), WALL.0.to_owned());
    assert_eq!(text_of(&d), expected);
    assert!(d.layer(WALL.0).is_some(), "the layer by its name");
    d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::new(0.0, 0.0, 0.0), b: Vec3::new(10.0, 0.0, 0.0) })).unwrap();
    let saved = kition_cad_io::write(&d, "plan.dxf").unwrap();
    let again = kition_cad_io::read_file(&saved, "plan.dxf").unwrap();
    assert_eq!(text_of(&again.drawing), expected, "the same text after the save");
    assert_eq!((again.unread, again.not_kept), (vec![], vec![]), "a file of ours holds all of its drawing");
    // An R2000 file of ours is ASCII with escapes, which are the text's own characters.
    let plain = String::from_utf8(saved).unwrap();
    assert!(plain.contains("\\U+4E00\\U+5C42\\U+5E73\\U+9762\\U+56FE \\U+91CF\\U+00B2 \\U+5899\\U+4F53"));
}

#[test]
fn each_code_page_reads_its_own_text() {
    for (page, bytes, text) in [
        ("ANSI_950", b"\xa5\xad\xad\xb1".as_slice(), "\u{5e73}\u{9762}"),
        ("ANSI_932", b"\x95\xbd\x96\xca".as_slice(), "\u{5e73}\u{9762}"),
        ("ANSI_949", b"\xc6\xf2\xb8\xe9".as_slice(), "\u{d3c9}\u{ba74}"),
        ("ansi_1251", b"\xcf\xeb\xe0\xed".as_slice(), "\u{41f}\u{43b}\u{430}\u{43d}"),
        ("ANSI_1252", b"Fl\xe4che".as_slice(), "Fl\u{e4}che"),
        ("ANSI_1253", b"\xd3\xf7\xdd\xe4\xe9\xef".as_slice(), "\u{3a3}\u{3c7}\u{3ad}\u{3b4}\u{3b9}\u{3bf}"),
    ] {
        let read = kition_cad_io::read_file(&file("AC1015", page, b"0", bytes), "plan.dxf").unwrap();
        assert_eq!((text_of(&read.drawing).0.as_str(), read.unread), (text, vec![]), "{page}");
    }
}

/// A file that is UTF-8 is read as UTF-8 whatever it says: from R2007 on by its release, and an
/// older one that names a code page and does not keep to it.
#[test]
fn utf8_text_is_read_as_utf8() {
    for (release, page) in [("AC1021", "ANSI_936"), ("AC1032", ""), ("AC1018", "ANSI_1252")] {
        let read = kition_cad_io::read_file(&file(release, page, b"0", PLAN.0.as_bytes()), "plan.dxf").unwrap();
        assert_eq!((text_of(&read.drawing).0.as_str(), read.unread), (PLAN.0, vec![]), "{release} {page}");
    }
}

/// The drawing opens, and says what of the file is not in it for certain.
#[test]
fn text_that_could_not_be_read_is_told() {
    for (page, bytes, kind, name) in [
        ("ANSI_1361", PLAN.1, "codePage", "ANSI_1361"),
        ("", PLAN.1, "noCodePage", ""),
        ("ANSI_936", b"\xd2\xbb\xff\xff".as_slice(), "invalidText", "GBK"),
    ] {
        let read = kition_cad_io::read_file(&file("AC1015", page, b"0", bytes), "plan.dxf").unwrap();
        assert_eq!(read.drawing.model.len(), 1, "{kind}: the drawing opens");
        let told: Vec<(&str, &str)> = read.unread.iter().map(|loss| (loss.kind, loss.name.as_str())).collect();
        assert_eq!(told, vec![(kind, name)]);
        assert!(!read.unread[0].text.is_empty());
    }
}

/// The contents of the first multiline text and the first cell of the first table.
fn long_texts(d: &Drawing) -> (String, String) {
    let mtext = d.model.iter().find_map(|e| if let EntityKind::MText(t) = &e.kind { Some(t.contents.clone()) } else { None });
    let cell = d.model.iter().find_map(|e| if let EntityKind::Table(t) = &e.kind { t.cells.first()?.first().map(|c| c.text.clone()) } else { None });
    (mtext.unwrap(), cell.unwrap())
}

/// A long text comes in groups of 250 characters, whatever they cut.
#[test]
fn an_escape_cut_between_two_groups_is_read_and_saved() {
    let note = "a".repeat(244);
    let file = format!(
        "0\nSECTION\n2\nENTITIES\n0\nMTEXT\n5\nA1\n8\n0\n10\n0.0\n20\n0.0\n40\n2.5\n3\n{note}\\M+5BD\n1\nA8 wall\n0\nACAD_TABLE\n5\nA2\n8\n0\n100\nAcDbTable\n10\n0.0\n20\n0.0\n91\n1\n92\n1\n141\n1.0\n142\n9.0\n171\n1\n2\n{note}\\U+5E\n1\n73 wall\n0\nENDSEC\n0\nEOF\n"
    );
    let read = kition_cad_io::read_file(file.as_bytes(), "plan.dxf").unwrap().drawing;
    let expected = (format!("{note}\u{5efa} wall"), format!("{note}\u{5e73} wall"));
    assert_eq!(long_texts(&read), expected);
    let again = kition_cad_io::read_file(&kition_cad_io::write(&read, "plan.dxf").unwrap(), "plan.dxf").unwrap().drawing;
    assert_eq!(long_texts(&again), expected, "after a save");
}

/// A text that has the characters of an escape, which a file says by writing the backslash as one.
#[test]
fn a_text_that_only_looks_like_an_escape_stays_it() {
    let plain = "\\M+5BDA8 \\U+0041";
    let read = kition_cad_io::read_file(&file("AC1015", "", b"0", b"\\U+005CM+5BDA8 \\U+005CU+0041"), "plan.dxf").unwrap().drawing;
    assert_eq!(text_of(&read).0, plain);
    let mut again = kition_cad_io::read_file(&kition_cad_io::write(&read, "plan.dxf").unwrap(), "plan.dxf").unwrap().drawing;
    assert_eq!(text_of(&again).0, plain, "after a save");
    // Our own cut may go through it too.
    let note = format!("{}{plain}", "a".repeat(245));
    let long = MText {
        insert: Vec3::ZERO,
        height: 2.5,
        width: 0.0,
        attach: 1,
        rotation: 0.0,
        style: "Standard".into(),
        contents: note.clone(),
        line_spacing: 1.0,
        line_spacing_exact: false,
    };
    again.add(&Space::Model, Common::default(), EntityKind::MText(long)).unwrap();
    let last = kition_cad_io::read_file(&kition_cad_io::write(&again, "plan.dxf").unwrap(), "plan.dxf").unwrap().drawing;
    let found = last.model.iter().find_map(|e| if let EntityKind::MText(t) = &e.kind { Some(t.contents.clone()) } else { None });
    assert_eq!(found, Some(note));
}
