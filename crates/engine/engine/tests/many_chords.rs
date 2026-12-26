//! Two curves of many thousand turns each: a snap, a trim and a measurement look at the pieces near
//! each other, not at every pair of them, which took minutes and held the editor still.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use kition_cad_engine::Session;
use kition_cad_engine::doc::{EntityKind, Space};
use kition_cad_engine::snap::{self, mode};
use kition_cad_geom::Vec2;
use serde_json::{Value, json};

const TURNS: usize = 40_000;
/// Far more than what is near takes, and far less than every pair (over six billion of them).
const PATIENCE: Duration = Duration::from_secs(30);

/// Up and down between `y` and `y + 1`, beginning at `y + first`.
fn wave(y: f64, first: usize) -> Vec<Value> {
    (0..TURNS).map(|i| json!([i, y + ((i + first) % 2) as f64])).collect()
}

fn id(answer: &Value) -> String {
    answer["id"].as_str().or_else(|| answer["ids"][0].as_str()).unwrap_or_else(|| panic!("no id in {answer}")).to_owned()
}

fn spline(s: &mut Session, y: f64, first: usize) -> String {
    id(&s.execute("spline.add", &json!({ "fit": wave(y, first), "knots": "uniform" })).unwrap())
}

fn quick<T>(what: &str, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let answer = run();
    assert!(start.elapsed() < PATIENCE, "{what} took {:?}", start.elapsed());
    answer
}

#[test]
fn a_snap_finds_the_crossing_nearest_the_cursor() {
    let mut s = Session::new();
    spline(&mut s, 0.0, 0);
    spline(&mut s, 0.0, 1);
    // They cross halfway between every two turns, all of them within the aperture.
    let hit = quick("the snap", || {
        snap::osnap(s.doc().unwrap(), &Space::Model, Vec2::new(20_000.4, 0.7), 100_000.0, mode::INT, None, false).expect("a crossing")
    });
    assert_eq!(hit.mode, mode::INT);
    assert!(hit.point.dist(Vec2::new(20_000.5, 0.5)) < 0.05, "{:?}", hit.point);
}

#[test]
fn a_polyline_is_trimmed_at_the_crossings_beside_the_pick() {
    let mut s = Session::new();
    let edge = spline(&mut s, 0.0, 0);
    let cut = id(&s.execute("polyline.add", &json!({ "points": wave(0.0, 1) })).unwrap());
    quick("the trim", || s.execute("object.trim", &json!({ "id": cut, "pick": [20_001, 0], "edges": [edge] })).unwrap());
    let mut ends: Vec<(Vec2, Vec2)> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| if let EntityKind::LwPolyline(p) = &e.kind { Some((p.vertices.first()?.p, p.vertices.last()?.p)) } else { None })
        .collect();
    ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let [(_, before), (after, _)] = ends.as_slice() else { panic!("two parts: {ends:?}") };
    assert!(before.dist(Vec2::new(20_000.5, 0.5)) < 0.05 && after.dist(Vec2::new(20_001.5, 0.5)) < 0.05, "{ends:?}");
}

#[test]
fn a_measurement_answers_or_says_there_is_too_much() {
    let mut s = Session::new();
    let low = spline(&mut s, 0.0, 0);
    let crossing = spline(&mut s, 0.0, 1);
    let high = spline(&mut s, 5.0, 1);
    // A top of the lower one is under each bottom of the higher one, the first of them a little closer.
    let answer = quick("the distance", || s.execute("object.measure", &json!({ "distance": [low, high] })).unwrap());
    let distance = answer["distance"].as_f64().unwrap();
    assert!((3.0..=4.05).contains(&distance), "{distance}");
    let refused = quick("the crossings", || s.execute("object.measure", &json!({ "intersections": [low, crossing] })).unwrap_err().to_string());
    assert!(refused.contains("more than 10000 points"), "{refused}");
}
