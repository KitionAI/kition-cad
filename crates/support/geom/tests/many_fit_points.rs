//! A curve through many fit points is built in memory that grows with their count, not with its
//! square: a drawing says how many there are, and opening it must not run out of memory for it.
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
