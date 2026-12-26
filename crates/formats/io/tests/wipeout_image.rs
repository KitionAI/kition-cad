//! A WIPEOUT is an image whose clip boundary is in its pixels (DXF Reference): however many pixels
//! that image has and however the boundary is given, the wipeout hides the same area. The drawing has
//! it flat, so its height is told as what a save goes without.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::EntityKind;
use kition_cad_geom::Vec2;
use kition_cad_io::FileRead;

/// A wipeout from (5, 5) to (15, 9), an image of `width` by `height` pixels, with these groups for its
/// clip boundary.
fn read(width: f64, height: f64, z: f64, clip: &str) -> FileRead {
    read_clipped(1, width, height, z, clip)
}

/// [`read`], with its boundary on (1) or off (0).
fn read_clipped(on: i64, width: f64, height: f64, z: f64, clip: &str) -> FileRead {
    let (u, v) = (10.0 / width, 4.0 / height);
    let file = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nWIPEOUT\n5\nA1\n100\nAcDbEntity\n8\n0\n100\nAcDbWipeout\n90\n0\n10\n5.0\n20\n5.0\n30\n{z}\n11\n{u}\n21\n0.0\n31\n0.0\n12\n0.0\n22\n{v}\n32\n0.0\n13\n{width}\n23\n{height}\n70\n7\n280\n{on}\n281\n50\n282\n50\n283\n0\n{clip}0\nENDSEC\n0\nEOF\n"
    );
    kition_cad_io::read_file(file.as_bytes(), "plan.dxf").unwrap()
}

fn boundary(read: &FileRead) -> Vec<Vec2> {
    let found = read.drawing.model.iter().find_map(|e| if let EntityKind::Wipeout(w) = &e.kind { Some(w.boundary.clone()) } else { None });
    found.expect("the wipeout")
}

fn clip(kind: i64, points: &[(f64, f64)]) -> String {
    let list: String = points.iter().map(|(x, y)| format!("14\n{x}\n24\n{y}\n")).collect();
    format!("71\n{kind}\n91\n{}\n{list}", points.len())
}

fn same(found: &[Vec2], expected: &[(f64, f64)]) -> bool {
    found.len() == expected.len() && found.iter().zip(expected).all(|(p, (x, y))| p.dist(Vec2::new(*x, *y)) < 1e-9)
}

#[test]
fn a_polygon_is_where_the_images_pixels_put_it() {
    // Down the left side from the top, and to the lower right corner.
    let triangle = [(5.0, 9.0), (5.0, 5.0), (15.0, 5.0)];
    for (width, height) in [(1.0, 1.0), (200.0, 100.0)] {
        let polygon = clip(2, &[(-0.5, -0.5), (-0.5, height - 0.5), (width - 0.5, height - 0.5)]);
        let found = boundary(&read(width, height, 0.0, &polygon));
        assert!(same(&found, &triangle), "{width} by {height} pixels: {found:?}");
    }
}

#[test]
fn two_corners_or_none_are_a_rectangle() {
    let whole = [(5.0, 9.0), (15.0, 9.0), (15.0, 5.0), (5.0, 5.0)];
    for (width, height) in [(1.0, 1.0), (200.0, 100.0)] {
        for (what, groups) in [("two corners", clip(1, &[(-0.5, -0.5), (width - 0.5, height - 0.5)])), ("no boundary", String::new())] {
            let found = boundary(&read(width, height, 0.0, &groups));
            assert!(same(&found, &whole), "{what}, {width} by {height} pixels: {found:?}");
        }
    }
}

#[test]
fn a_raised_wipeout_is_told() {
    let told = |z: f64| -> Vec<(&'static str, usize)> { read(1.0, 1.0, z, "").not_kept.iter().map(|loss| (loss.kind, loss.count)).collect() };
    assert_eq!(told(0.0), vec![]);
    assert_eq!(told(12.5), vec![("flatWipeout", 1)]);
    let raised = read(1.0, 1.0, 12.5, "");
    assert_eq!(raised.unread, vec![], "it hides the same in plan: the file may be saved over");
    let again = kition_cad_io::read_file(&kition_cad_io::write(&raised.drawing, "plan.dxf").unwrap(), "plan.dxf").unwrap();
    let closed = [(5.0, 9.0), (15.0, 9.0), (15.0, 5.0), (5.0, 5.0), (5.0, 9.0)];
    assert!(same(&boundary(&again), &closed), "the same rectangle, closed: {:?}", boundary(&again));
    assert_eq!(again.not_kept, vec![], "at height 0");
}

/// All of the image hides while its boundary is off, and the save has that outline: the boundary the
/// file kept is told.
#[test]
fn a_boundary_that_is_switched_off_clips_nothing() {
    let whole = [(5.0, 9.0), (15.0, 9.0), (15.0, 5.0), (5.0, 5.0)];
    let told = |read: &FileRead| -> Vec<(&'static str, usize)> { read.not_kept.iter().map(|loss| (loss.kind, loss.count)).collect() };
    for (width, height) in [(1.0, 1.0), (200.0, 100.0)] {
        let (right, bottom) = (width - 0.5, height - 0.5);
        let triangle = clip(2, &[(-0.5, -0.5), (-0.5, bottom), (right, bottom)]);
        let image = clip(2, &[(-0.5, -0.5), (right, -0.5), (right, bottom), (-0.5, bottom), (-0.5, -0.5)]);
        for (what, groups, lost) in
            [("a triangle", triangle, vec![("wipeoutBoundary", 1)]), ("the image's own outline", image, vec![]), ("none", String::new(), vec![])]
        {
            let off = read_clipped(0, width, height, 0.0, &groups);
            assert!(same(&boundary(&off), &whole), "{what}, {width} by {height} pixels: {:?}", boundary(&off));
            assert_eq!((told(&off), off.unread.len()), (lost, 0), "{what}");
            let again = kition_cad_io::read_file(&kition_cad_io::write(&off.drawing, "plan.dxf").unwrap(), "plan.dxf").unwrap();
            assert!(same(&boundary(&again)[..4], &whole), "{what}, after a save: {:?}", boundary(&again));
            assert_eq!(told(&again), vec![], "{what}, after a save");
        }
    }
}
