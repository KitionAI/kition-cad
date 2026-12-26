//! A hatch bounded by an elliptical arc runs along it the way its edge says (group 73): the angles of
//! a clockwise edge count clockwise, as those of a circular one do. It was read as a
//! counterclockwise one between the same numbers: the other side of the ellipse.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::EntityKind;
use kition_cad_geom::Vec2;

/// The boundary of the hatch whose loop holds `edges`, `count` of them.
fn boundary(count: usize, edges: &str) -> Vec<Vec2> {
    let file = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nHATCH\n5\nA1\n100\nAcDbEntity\n8\n0\n100\nAcDbHatch\n10\n0.0\n20\n0.0\n30\n0.0\n210\n0.0\n220\n0.0\n230\n1.0\n2\nSOLID\n70\n1\n71\n0\n91\n1\n92\n1\n93\n{count}\n{edges}97\n0\n75\n0\n76\n1\n98\n0\n0\nENDSEC\n0\nEOF\n"
    );
    let drawing = kition_cad_io::read(file.as_bytes(), "plan.dxf").unwrap();
    let hatch = drawing.model.iter().find_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some(h) } else { None }).expect("the hatch");
    let [boundary] = hatch.loops.as_slice() else { panic!("one boundary: {:?}", hatch.loops) };
    boundary.vertices.iter().map(|v| v.p).collect()
}

/// An ellipse edge about the origin, 10 to each side and 5 up and down.
fn ellipse(start: f64, end: f64, ccw: u8) -> String {
    format!("72\n3\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n40\n0.5\n50\n{start}\n51\n{end}\n73\n{ccw}\n")
}

fn at(points: &[Vec2], x: f64, y: f64) -> Option<usize> {
    points.iter().position(|p| p.dist(Vec2::new(x, y)) < 0.2)
}

/// The upper half, drawn from the left end to the right one, over a box down to y = -20.
#[test]
fn a_clockwise_edge_runs_over_the_top() {
    let sides = "72\n1\n10\n10.0\n20\n0.0\n11\n10.0\n21\n-20.0\n72\n1\n10\n10.0\n20\n-20.0\n11\n-10.0\n21\n-20.0\n72\n1\n10\n-10.0\n20\n-20.0\n11\n-10.0\n21\n0.0\n";
    let points = boundary(4, &format!("{}{sides}", ellipse(180.0, 360.0, 0)));
    assert!(points.iter().all(|p| p.y >= -1e-9 || p.y == -20.0), "nothing of the lower half: {points:?}");
    let (left, top, right, corner) = (at(&points, -10.0, 0.0), at(&points, 0.0, 5.0), at(&points, 10.0, 0.0), at(&points, 10.0, -20.0));
    assert!(left == Some(0) && left < top && top < right && right < corner, "in this order: {left:?} {top:?} {right:?} {corner:?}");
}

#[test]
fn a_counterclockwise_edge_and_a_whole_ellipse_stay() {
    let points = boundary(1, &ellipse(180.0, 360.0, 1));
    assert!(points.iter().all(|p| p.y <= 1e-9) && at(&points, 0.0, -5.0).is_some(), "the lower half: {points:?}");
    for ccw in [0, 1] {
        let points = boundary(1, &ellipse(0.0, 360.0, ccw));
        for (x, y) in [(10.0, 0.0), (0.0, 5.0), (-10.0, 0.0), (0.0, -5.0)] {
            assert!(points.iter().any(|p| p.dist(Vec2::new(x, y)) < 0.5), "{ccw}: all the way round: {points:?}");
        }
    }
}
