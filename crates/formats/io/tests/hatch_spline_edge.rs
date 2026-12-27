//! A hatch bounded by a spline keeps that edge: its degree (94), its knots and weights by their
//! counts (95, 73) and its control points by theirs (96), then its fit data. All curved edges of a
//! hatch share one number of vertices, which a save and the next opening keep.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::{Drawing, EntityKind};
use kition_cad_geom::Vec2;

/// A drawing with one hatch whose boundary path holds `edges`, `count` of them.
fn hatch(count: usize, edges: &str) -> Vec<u8> {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nHATCH\n5\nA1\n100\nAcDbEntity\n8\n0\n100\nAcDbHatch\n10\n0.0\n20\n0.0\n30\n0.0\n210\n0.0\n220\n0.0\n230\n1.0\n2\nSOLID\n70\n1\n71\n0\n91\n1\n92\n1\n93\n{count}\n{edges}97\n0\n75\n0\n76\n1\n98\n1\n10\n5.0\n20\n1.0\n0\nENDSEC\n0\nEOF\n"
    )
    .into_bytes()
}

fn line(a: (f64, f64), b: (f64, f64)) -> String {
    format!("72\n1\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n", a.0, a.1, b.0, b.1)
}

fn points(code: i32, list: &[(f64, f64)]) -> String {
    list.iter().map(|(x, y)| format!("{code}\n{x}\n{}\n{y}\n", code + 10)).collect()
}

fn knots(list: &[f64]) -> String {
    list.iter().map(|k| format!("40\n{k}\n")).collect()
}

/// The one boundary of the drawing's hatch.
fn boundary(bytes: &[u8]) -> Vec<Vec2> {
    boundary_of(&kition_cad_io::read(bytes, "plan.dxf").unwrap())
}

fn boundary_of(d: &Drawing) -> Vec<Vec2> {
    let hatch = d.model.iter().find_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some(h) } else { None }).expect("the hatch");
    let [boundary] = hatch.loops.as_slice() else { panic!("one boundary: {:?}", hatch.loops) };
    boundary.vertices.iter().map(|v| v.p).collect()
}

fn has(points: &[Vec2], x: f64, y: f64) -> bool {
    points.iter().any(|p| p.dist(Vec2::new(x, y)) < 0.05)
}

/// Three straight sides and an arched one: the curve of degree 3 from (10, 0) over (5, 7.5), the
/// middle of its four control points' curve, back to (0, 0).
#[test]
fn a_loop_of_lines_and_a_spline_keeps_the_curve() {
    let edges = format!(
        "{}{}{}72\n4\n94\n3\n73\n0\n74\n0\n95\n8\n96\n4\n{}{}",
        line((0.0, 0.0), (0.0, -10.0)),
        line((0.0, -10.0), (10.0, -10.0)),
        line((10.0, -10.0), (10.0, 0.0)),
        knots(&[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]),
        points(10, &[(10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)]),
    );
    let boundary = boundary(&hatch(4, &edges));
    assert!(has(&boundary, 5.0, 7.5), "the top of the arch: {boundary:?}");
    assert!(has(&boundary, 0.0, -10.0) && has(&boundary, 10.0, -10.0) && has(&boundary, 10.0, 0.0), "the corners: {boundary:?}");
}

/// One closed curve as the whole loop, rational (a weight for each control point) and with fit
/// points after it, which are no more of its boundary.
#[test]
fn a_loop_of_one_closed_spline_keeps_the_curve() {
    // Two half circles of degree 2 joined: the unit weights at the quarter points are cos 45.
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let control = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0)];
    let weights = [1.0, w, 1.0, w, 1.0, w, 1.0, w, 1.0];
    let weighted: String = control.iter().zip(weights).map(|((x, y), w)| format!("10\n{}\n20\n{}\n42\n{w}\n", x * 10.0, y * 10.0)).collect();
    let edge = format!(
        "72\n4\n94\n2\n73\n1\n74\n1\n95\n12\n96\n9\n{}{weighted}97\n2\n{}12\n1.0\n22\n0.0\n13\n1.0\n23\n0.0\n",
        knots(&[0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0]),
        points(11, &[(500.0, 500.0), (600.0, 600.0)]),
    );
    let boundary = boundary(&hatch(1, &edge));
    assert!(boundary.len() > 8, "a curve, not its control points: {boundary:?}");
    for p in &boundary {
        assert!((p.len() - 10.0).abs() < 0.05, "a circle of radius 10 about the origin: {p:?}");
    }
    assert!(has(&boundary, 0.0, 10.0) && has(&boundary, -10.0, 0.0) && has(&boundary, 0.0, -10.0), "all the way round: {boundary:?}");
}

/// An edge along y = 0 with a bump 45 high from x = 20 to x = 30, in a millionth of the range of its
/// knots: the bump is in the boundary, with no more vertices than an edge may have.
#[test]
fn a_spline_edge_keeps_what_it_has_between_two_near_knots() {
    let (a, b) = (0.3, 0.3 + 1e-6);
    let control = [(0.0, 0.0), (7.0, 0.0), (14.0, 0.0), (20.0, 0.0), (20.0, 60.0), (30.0, 60.0), (30.0, 0.0), (36.0, 0.0), (43.0, 0.0), (50.0, 0.0)];
    let edges = format!(
        "72\n4\n94\n3\n73\n0\n74\n0\n95\n14\n96\n10\n{}{}{}{}",
        knots(&[0.0, 0.0, 0.0, 0.0, a, a, a, b, b, b, 1.0, 1.0, 1.0, 1.0]),
        points(10, &control),
        line((50.0, 0.0), (50.0, -10.0)),
        line((50.0, -10.0), (0.0, 0.0)),
    );
    let boundary = boundary(&hatch(3, &edges));
    let top = boundary.iter().map(|p| p.y).fold(0.0, f64::max);
    assert!((top - 45.0).abs() < 0.01, "the bump is {top} high");
    assert!(has(&boundary, 20.0, 0.0) && has(&boundary, 30.0, 0.0), "the corners at its feet: {boundary:?}");
    assert!(boundary.len() <= 32 * control.len() + 2, "{} vertices", boundary.len());
}

/// Every curved edge was sampled by itself, with up to 4000 points: the save wrote more vertices than
/// the reader takes in one boundary, and the last edges were gone when the file was opened again.
#[test]
fn hundreds_of_spline_edges_are_all_there_after_a_save() {
    // Arches of 1000 by 500 side by side, each a curve of degree 2, and the straight way back.
    let arch = |i: u32| {
        let x = f64::from(i) * 1000.0;
        let control = points(10, &[(x, 0.0), (x + 500.0, 1000.0), (x + 1000.0, 0.0)]);
        format!("72\n4\n94\n2\n73\n0\n74\n0\n95\n6\n96\n3\n{}{control}", knots(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]))
    };
    let edges: String = (0..300).map(arch).chain([line((300_000.0, 0.0), (0.0, 0.0))]).collect();
    let read = kition_cad_io::read_file(&hatch(301, &edges), "plan.dxf").unwrap();
    assert_eq!(read.unread, vec![], "nothing of the hatch is missing");
    let before = boundary_of(&read.drawing);
    let after = boundary(&kition_cad_io::write(&read.drawing, "plan.dxf").unwrap());
    assert_eq!(after.len(), before.len(), "every vertex, after a save");
    for (when, boundary) in [("opened", before), ("saved and opened again", after)] {
        for i in 0..300 {
            let middle = f64::from(i) * 1000.0 + 500.0;
            assert!(has(&boundary, middle, 500.0), "the middle of arch {i}, {when}");
        }
    }
}

/// More curve than one hatch holds: the edges there is room for stay as they are after a save, and
/// the others are told, so that the file is not saved over.
#[test]
fn curved_edges_past_what_a_hatch_holds_are_told() {
    let wave = |i: u32| {
        let control: String = (0..50_000).map(|k| format!("10\n{}\n20\n{}\n", i * 50_000 + k, k % 2)).collect();
        format!("72\n4\n94\n3\n73\n0\n74\n0\n95\n0\n96\n50000\n{control}")
    };
    let edges: String = (0..10).map(wave).collect();
    let read = kition_cad_io::read_file(&hatch(10, &edges), "plan.dxf").unwrap();
    let told: Vec<(&str, usize)> = read.unread.iter().map(|loss| (loss.kind, loss.count)).collect();
    assert_eq!(told, vec![("hatchEdges", 2)]);
    let before = boundary_of(&read.drawing);
    assert!((700_000..1_000_000).contains(&before.len()), "{} vertices", before.len());
    let after = boundary(&kition_cad_io::write(&read.drawing, "plan.dxf").unwrap());
    assert_eq!(after.len(), before.len(), "what the drawing holds is in the file it writes");
}
