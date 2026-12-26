//! A drawing holds a table of so many rows, columns and cells, and nothing is made of a size that the
//! file has no cells for. A table that is not read whole says so, with the size the file gives.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::EntityKind;
use kition_cad_io::FileRead;

/// A drawing with one table of this size, whose record has `cells` cells.
fn read(rows: i64, columns: i64, cells: usize) -> FileRead {
    let list: String = (0..cells).map(|i| format!("171\n1\n1\nc{i}\n")).collect();
    let file = format!(
        "0\nSECTION\n2\nENTITIES\n0\nACAD_TABLE\n5\nA1\n8\n0\n100\nAcDbTable\n10\n0.0\n20\n0.0\n91\n{rows}\n92\n{columns}\n{list}0\nENDSEC\n0\nEOF\n"
    );
    kition_cad_io::read_file(file.as_bytes(), "plan.dxf").unwrap()
}

fn size(read: &FileRead) -> (usize, usize) {
    let found = read
        .drawing
        .model
        .iter()
        .find_map(|e| if let EntityKind::Table(t) = &e.kind { Some((t.row_heights.len(), t.column_widths.len())) } else { None });
    found.expect("the table")
}

#[test]
fn a_table_that_is_not_read_whole_is_told() {
    for (what, rows, columns, cells, held) in [
        ("more rows than a table has here", 10_001, 1, 10_001, (10_000, 1)),
        ("more columns", 1, 10_001, 10_001, (1, 10_000)),
        ("a size without its cells", 200, 100, 19_999, (0, 0)),
        ("more cells than its size", 1, 2, 3, (1, 2)),
    ] {
        let read = read(rows, columns, cells);
        assert_eq!(size(&read), held, "{what}");
        let told: Vec<(&str, usize)> = read.unread.iter().map(|loss| (loss.kind, loss.count)).collect();
        assert_eq!(told, vec![("tableCells", 1)], "{what}");
        assert_eq!(read.unread[0].name, format!("{rows} rows by {columns} columns"), "{what}");
        assert!(read.unread[0].text.starts_with("cells of a table ("), "{what}: {}", read.unread[0].text);
    }
}

#[test]
fn a_table_that_is_read_whole_is_not() {
    // One small enough may leave cells out, which are empty.
    for (rows, columns, cells) in [(200, 100, 20_000), (3, 2, 6), (3, 2, 5), (0, 0, 0)] {
        let read = read(rows, columns, cells);
        assert_eq!(size(&read), (usize::try_from(rows).unwrap(), usize::try_from(columns).unwrap()));
        assert_eq!(read.unread, vec![], "{rows} by {columns} with {cells} cells");
    }
}
