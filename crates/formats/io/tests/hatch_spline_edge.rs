//! A hatch bounded by a spline keeps that edge: its degree (94), its knots and weights by their
//! counts (95, 73) and its control points by theirs (96), then its fit data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::EntityKind;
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
    let d = kition_cad_io::read(bytes, "plan.dxf").unwrap();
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
