//! A curve through many fit points is built in memory that grows with their count, not with its
//! square: a drawing says how many there are, and opening it must not run out of memory for it. It
//! is shown with a segment for every turn.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_geom::{FitOptions, KnotParam, Spline, Vec2};

/// Their count squared is 320 GB of f64, more than any machine that runs this has.
const MANY: usize = 200_000;

fn spiral(n: usize) -> Vec<Vec2> {
    (0..n).map(|i| Vec2::polar(Vec2::ZERO, 10.0 + i as f64 * 0.01, i as f64 * 0.05)).collect()
}

fn ring(n: usize) -> Vec<Vec2> {
    (0..n).map(|i| Vec2::polar(Vec2::ZERO, 100.0 + (i as f64 * 0.37).sin(), i as f64 / n as f64 * std::f64::consts::TAU)).collect()
}

/// The parameters of a uniform fit are even steps: fit point `i` of `steps` is at `i / steps`.
fn passes_through(s: &Spline, fit: &[Vec2], steps: usize) {
    for (i, q) in fit.iter().enumerate().step_by(9_973) {
        let p = s.eval(i as f64 / steps as f64);
        assert!(p.dist(*q) < 1e-6, "fit point {i} is {q:?}, the curve is at {p:?}");
    }
}

#[test]
fn an_open_curve_passes_through_many_fit_points() {
    let fit = spiral(MANY);
    let uniform = FitOptions { knots: KnotParam::Uniform, ..FitOptions::default() };
    let s = Spline::fit_with(&fit, false, uniform);
    assert_eq!(s.control.len(), MANY);
    passes_through(&s, &fit, MANY - 1);
    let tangents = FitOptions { start_tangent: Some(Vec2::new(0.0, 1.0)), end_tangent: Some(Vec2::new(1.0, 0.0)), ..uniform };
    let s = Spline::fit_with(&fit, false, tangents);
    assert_eq!(s.control.len(), MANY + 2);
    passes_through(&s, &fit, MANY - 1);
}

#[test]
fn a_closed_curve_passes_through_many_fit_points() {
    let fit = ring(MANY);
    let s = Spline::fit_with(&fit, true, FitOptions { knots: KnotParam::Uniform, ..FitOptions::default() });
    assert!(s.closed);
    assert_eq!(s.control.len(), MANY + 3);
    passes_through(&s, &fit, MANY);
}

/// The curve was shown with 4000 segments at most, fewer than the points it goes through: whole waves
/// were cut off.
#[test]
fn a_curve_with_many_turns_is_shown_with_all_of_them() {
    // 12,000 points up and down between y = 0 and y = 1: a chord over a wave is far from both.
    let wave: Vec<Vec2> = (0..12_000).map(|i| Vec2::new(i as f64, (i % 2) as f64)).collect();
    let s = Spline::fit_with(&wave, false, FitOptions { knots: KnotParam::Uniform, ..FitOptions::default() });
    let shown = s.tessellate(1e-3);
    for (i, q) in wave.iter().enumerate() {
        // Fit points and pieces are both at even steps of the curve's parameter.
        let at = i * (shown.len() - 1) / (wave.len() - 1);
        let nearest = shown[at.saturating_sub(2)..(at + 3).min(shown.len())].iter().map(|p| p.dist(*q)).fold(f64::INFINITY, f64::min);
        assert!(nearest < 0.35, "the curve is shown {nearest} from {q:?}");
    }
    // Far away, where the whole curve is a few pixels, it takes no more than a short one.
    assert!(s.tessellate(100.0).len() < 1000);
    let short = Spline::from_fit_points(&wave[..5]);
    assert!(short.tessellate(1e-3).len() <= 4001);
}

/// Its knots were looked at from the first to the last for each point shown: 160 billion of them here.
#[test]
fn a_curve_of_many_pieces_is_shown_at_once() {
    let s = Spline::fit_with(&spiral(MANY), false, FitOptions { knots: KnotParam::Uniform, ..FitOptions::default() });
    let start = std::time::Instant::now();
    let shown = s.tessellate(1e-3);
    assert!(start.elapsed() < std::time::Duration::from_secs(30), "{:?}", start.elapsed());
    assert!(shown.len() > 4 * (MANY - 4), "{} points", shown.len());
    assert!(shown.first().is_some_and(|p| p.dist(s.eval(0.0)) < 1e-9) && shown.last().is_some_and(|p| p.dist(s.eval(1.0)) < 1e-9));
    // One that is not valid is where it was before: its control points.
    let broken = Spline { knots: Vec::new(), ..s };
    assert_eq!(broken.eval(0.5), broken.control[0]);
}
