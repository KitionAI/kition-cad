//! A DXF older than R2000 names the arrow blocks of its dimension styles (groups 5, 6 and 7); later
//! ones give their handles. The style holds the names, dimensions show the arrows, and a save has
//! them. Until then the names were passed over: every arrow was the closed filled one, and the save
//! left the names out with nothing said.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::DimStyle;
use kition_cad_io::FileRead;

/// A drawing of `release` with the block MARK and the dimension style Site, whose record has
/// `settings`.
fn file(release: &str, settings: &str) -> FileRead {
    let text = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{release}\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nDIMSTYLE\n70\n1\n0\nDIMSTYLE\n2\nSite\n70\n0\n{settings}0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nMARK\n70\n0\n10\n0.0\n20\n0.0\n30\n0.0\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n-1.0\n21\n0.5\n0\nENDBLK\n8\n0\n0\nENDSEC\n0\nEOF\n"
    );
    kition_cad_io::read_file(text.as_bytes(), "Site.dxf").unwrap()
}

fn arrows(style: &DimStyle) -> [&str; 3] {
    [&style.arrow_block, &style.arrow_block1, &style.arrow_block2]
}

/// What the file has and a save goes without.
fn left_out(read: &FileRead) -> Vec<&str> {
    read.not_kept.iter().map(|loss| loss.name.as_str()).collect()
}

#[test]
fn an_old_files_arrow_blocks_are_read_by_name_and_saved() {
    /// What it is, the settings, the arrow blocks the style has then, and what the save leaves out.
    type Case = (&'static str, &'static str, [&'static str; 3], &'static [&'static str]);
    let cases: [Case; 7] = [
        ("one block for both ends", "105\n27\n5\nMARK\n6\n\n7\n\n173\n0\n", ["MARK", "", ""], &[]),
        ("an arrow of the format", "5\n_Oblique\n", ["_Oblique", "", ""], &[]),
        ("one for each end", "105\n27\n5\n\n6\nMARK\n7\nDOT\n173\n1\n", ["", "MARK", "DOT"], &[]),
        ("an end without a name is the closed filled arrow", "105\n27\n5\nMARK\n6\nDOT\n7\n\n173\n1\n", ["MARK", "DOT", "_ClosedFilled"], &[]),
        ("a handle under the group of the name", "5\n27\n", ["", "", ""], &[]),
        ("names not in use", "105\n27\n5\n\n6\nMARK\n7\nDOT\n173\n0\n", ["", "", ""], &["DIMBLK1, DIMBLK2"]),
        ("a block the file does not have", "105\n27\n5\nGONE\n", ["GONE", "", ""], &["DIMBLK"]),
    ];
    for (what, settings, held, lost) in cases {
        let read = file("AC1009", settings);
        let style = read.drawing.dim_styles.iter().find(|s| s.name == "Site").unwrap();
        assert_eq!(arrows(style), held, "{what}");
        assert_eq!(left_out(&read), lost, "{what}");
        // A name that is not told is in the saved file: the blocks of the arrows, by their handles.
        let saved = kition_cad_io::read_file(&kition_cad_io::write(&read.drawing, "Site.dxf").unwrap(), "Site.dxf").unwrap();
        let style = saved.drawing.dim_styles.iter().find(|s| s.name == "Site").unwrap();
        let expected = held.map(|name| match name {
            "DOT" => "_Dot",
            "GONE" => "",
            name => name,
        });
        assert_eq!(arrows(style), expected, "{what}: after the save");
        assert_eq!(left_out(&saved), Vec::<&str>::new(), "{what}: after the save");
    }
}

/// Files since R2000 have no such names: what is in these groups is another program's own.
#[test]
fn a_later_file_is_read_by_handles_alone() {
    let read = file("AC1015", "105\n27\n5\nMARK\n6\nMARK\n7\nMARK\n173\n1\n");
    assert_eq!(arrows(read.drawing.dim_styles.iter().find(|s| s.name == "Site").unwrap()), ["", "", ""]);
}
