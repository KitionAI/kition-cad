//! What a spline has in a small part of its parameter range is shown and counts in its extents: a
//! curve is cut into chords where it bends, to within a tolerance, and not at even steps alone. No
//! curve takes more chords than its even steps, its knots and a set number.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_geom::{Line, Spline, Vec2};

/// The most chords a curve is cut into past its even steps and its knots.
const MORE: usize = 8000;

fn spline(degree: usize, knots: &[f64], control: &[(f64, f64)], weights: &[f64]) -> Spline {
    let control = control.iter().map(|(x, y)| Vec2::new(*x, *y)).collect();
    let s = Spline { degree, knots: knots.to_vec(), control, weights: weights.to_vec(), ..Spline::default() };
    assert!(s.is_valid());
    s
}

/// A straight way from (0, 0) to (50, 0) with a bump 45 high from x = 20 to x = 30, which takes a
/// `width` of a parameter range of 1.
fn bump(width: f64) -> Spline {
    let (a, b) = (0.3, 0.3 + width);
    let control = [(0.0, 0.0), (7.0, 0.0), (14.0, 0.0), (20.0, 0.0), (20.0, 60.0), (30.0, 60.0), (30.0, 0.0), (36.0, 0.0), (43.0, 0.0), (50.0, 0.0)];
    spline(3, &[0.0, 0.0, 0.0, 0.0, a, a, a, b, b, b, 1.0, 1.0, 1.0, 1.0], &control, &[])
}

/// The same with seven knots a `width` apart and no corner.
fn smooth_bump(width: f64, weights: &[f64]) -> Spline {
    let inner = (0..7).map(|i| 0.3 + width * f64::from(i));
    let knots: Vec<f64> = [0.0; 4].into_iter().chain(inner).chain([1.0; 4]).collect();
    let control = [
        (0.0, 0.0),
        (10.0, 0.0),
        (20.0, 0.0),
        (22.0, 0.0),
        (22.0, 45.0),
        (25.0, 45.0),
        (28.0, 45.0),
        (28.0, 0.0),
        (30.0, 0.0),
        (40.0, 0.0),
        (50.0, 0.0),
    ];
    spline(3, &knots, &control, weights)
}

/// The farthest any point of the curve is from the lines between `shown`: it is looked at in 61
/// places between every two knots.
fn farthest(s: &Spline, shown: &[Vec2]) -> f64 {
    let mut knots = s.knots.clone();
    knots.dedup();
    let places = knots.windows(2).flat_map(|k| (0..=61).map(|i| k[0] + (k[1] - k[0]) * f64::from(i) / 61.0));
    let off = |p: Vec2| shown.windows(2).map(|w| Line::new(w[0], w[1]).dist(p)).fold(f64::INFINITY, f64::min);
    places.map(|t| off(s.eval(t))).fold(0.0, f64::max)
}

#[test]
fn a_bump_between_two_near_knots_is_shown_and_counts_in_the_extents() {
    let weights = [1.0, 1.0, 2.0, 1.0, 3.0, 0.5, 3.0, 1.0, 1.0, 2.0, 1.0];
    for width in [1e-2, 1e-6, 1e-9] {
        for (what, s) in [("cornered", bump(width)), ("smooth", smooth_bump(width / 6.0, &[])), ("weighted", smooth_bump(width / 6.0, &weights))] {
            assert!((s.bounds().max.y - 45.0).abs() < 1e-3, "{what}, {width} wide: its extents are {:?}", s.bounds());
            for tol in [1e-3, 0.05] {
                let far = farthest(&s, &s.tessellate(tol));
                assert!(far <= tol * 1.0001, "{what}, {width} wide: {far} from the lines shown for {tol}");
            }
        }
    }
}

/// Two knots may be nearer than any two steps worth taking and have a bump between them: what the curve
/// moves by there says so, not the parameter. Knots that near with nothing between them are one place.
#[test]
fn two_knots_nearly_in_one_place_are_told_apart_by_what_is_between_them() {
    // The last ends next to an even step.
    for (at, width) in [(0.3, 1e-13), (0.30001, 5e-13), (0.7, 1e-13), (0.5 - 1.5e-13, 1e-13)] {
        for degree in [1, 3] {
            let (b, high) = (at + width, 45.0);
            let s = match degree {
                1 => {
                    let control = [(0.0, 0.0), (20.0, 0.0), (25.0, high), (30.0, 0.0), (50.0, 0.0)];
                    spline(1, &[0.0, 0.0, at, at + width / 2.0, b, 1.0, 1.0], &control, &[])
                }
                _ => {
                    let control = bump(1e-2).control.iter().map(|c| (c.x, c.y)).collect::<Vec<_>>();
                    spline(3, &[0.0, 0.0, 0.0, 0.0, at, at, at, b, b, b, 1.0, 1.0, 1.0, 1.0], &control, &[])
                }
            };
            let what = format!("degree {degree}, {width} wide at {at}");
            assert!((s.bounds().max.y - high).abs() < 1e-3, "{what}: its extents are {:?}", s.bounds());
            assert!(farthest(&s, &s.tessellate(1e-3)) <= 2e-3, "{what}: {}", farthest(&s, &s.tessellate(1e-3)));
        }
    }
    let wave: Vec<(f64, f64)> = (0..7).map(|i| (f64::from(i) * 10.0, f64::from(i % 2) * 40.0)).collect();
    let near: Vec<f64> = [0.0; 4].into_iter().chain((0..3).map(|i| 0.30001 + 1e-15 * f64::from(i))).chain([1.0; 4]).collect();
    let shown = spline(3, &near, &wave, &[]).tessellate(1e-3);
    assert!(shown.windows(2).all(|w| w[0].dist(w[1]) > 1e-9), "a point shown twice");
}

/// As many knots in one place as the degree let the curve turn there: the corner is a point shown,
/// wherever it is between the even steps.
#[test]
fn a_corner_is_shown_where_it_is() {
    let control = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (25.0, 40.0), (30.0, 0.0), (40.0, 0.0), (50.0, 0.0)];
    let s = spline(3, &[0.0, 0.0, 0.0, 0.0, 0.3, 0.3, 0.3, 1.0, 1.0, 1.0, 1.0], &control, &[]);
    assert!(s.tessellate(1e-3).iter().any(|p| p.near(Vec2::new(25.0, 40.0), 1e-9)));
    assert!((s.bounds().max.y - 40.0).abs() < 1e-9);
    // Of degree 1 it is the lines between its control points.
    let lines = spline(1, &[0.0, 0.0, 0.3, 0.7, 1.0, 1.0], &[(0.0, 0.0), (10.0, 40.0), (20.0, 0.0), (30.0, 10.0)], &[]);
    let shown = lines.tessellate(1e-3);
    assert!(lines.control.iter().all(|c| shown.iter().any(|p| p.near(*c, 1e-12))), "{shown:?}");
}

/// A curve that the even steps show already is cut at them and nowhere else.
#[test]
fn a_curve_that_bends_evenly_is_cut_at_even_steps() {
    let arch = Spline::from_control(vec![Vec2::ZERO, Vec2::new(0.0, 10.0), Vec2::new(10.0, 10.0), Vec2::new(10.0, 0.0)], 3);
    for tol in [1e-4, 1e-3, 0.1] {
        assert_eq!(arch.tessellate(tol), arch.sampled(arch.segments(tol)));
    }
}

/// A file says where the control points are: far apart or many, the chords are no more than a curve
/// may have.
#[test]
fn no_curve_takes_more_chords_than_it_may() {
    let far = |i: u32| (f64::from(i % 7) * 1e12, f64::from(i % 5) * -1e13);
    for count in [4, 60, 20_000] {
        let control: Vec<Vec2> = (0..count).map(far).map(|(x, y)| Vec2::new(x, y)).collect();
        let weights: Vec<f64> = (0..count).map(|i| [1e-6, 1.0, 1e6][i as usize % 3]).collect();
        let even = Spline::from_control(control, 3);
        for s in [Spline { weights, ..even.clone() }, even] {
            for tol in [0.0, 1e-3, 1e9] {
                let shown = s.tessellate(tol).len();
                assert!(shown <= s.segments(tol) + s.spans() + MORE + 1, "{count} points at {tol}: {shown} shown");
            }
        }
    }
    // Where it cannot be said how far the curve bends, it is cut at the even steps.
    let run_off =
        Spline { weights: vec![1.0, -1.0, 1.0, 1.0], ..Spline::from_control([0, 1, 2, 3].map(far).map(|(x, y)| Vec2::new(x, y)).to_vec(), 3) };
    let past = Spline::from_control(vec![Vec2::ZERO, Vec2::new(1e308, -1e308), Vec2::new(-1e308, 1e308), Vec2::X], 3);
    for s in [run_off, past] {
        assert_eq!(s.params(1e-3).len(), s.segments(1e-3) + 1);
    }
}

/// With a number of chords to keep to, the curve has more of them where it bends more.
#[test]
fn chords_are_shared_out_by_how_the_curve_bends() {
    for s in [bump(1e-6), smooth_bump(1e-6, &[])] {
        let shown = s.shared_out(320);
        assert_eq!(shown.len(), 321);
        assert!(farthest(&s, &shown) < 2e-3, "{}", farthest(&s, &shown));
    }
    // An arch has them at even steps, and with no room for its knots a curve has as many as there is.
    let arch = Spline::from_control(vec![Vec2::ZERO, Vec2::new(500.0, 1000.0), Vec2::new(1000.0, 0.0)], 2);
    assert_eq!(arch.shared_out(96), arch.sampled(96));
    assert_eq!(smooth_bump(1e-6, &[]).shared_out(5).len(), 6);
    // One that hardly bends at all, in hardly any of its range, is a curve still.
    let tiny = spline(2, &[-1.0, -1.0, 0.0, 1e-300, 1.0, 1.0], &[(0.0, 0.0), (5e-324, 0.0), (0.0, 0.0)], &[]);
    assert!(tiny.shared_out(96).iter().chain(&tiny.tessellate(1e-3)).all(|p| p.is_finite()));
    assert_eq!(tiny.shared_out(96).len(), 2);
}

/// A point of a curve costs the square of its degree. What no command and no exchange file gives is not
/// looked at point by point: the curve shows as the lines between its control points.
#[test]
fn a_degree_past_the_highest_is_no_curve() {
    let control: Vec<Vec2> = (0..10_001).map(|i| Vec2::new(f64::from(i), f64::from(i % 2))).collect();
    let knots = [0.0, 1.0].into_iter().flat_map(|end| std::iter::repeat_n(end, 10_001)).collect();
    let started = std::time::Instant::now();
    let s = Spline { degree: 10_000, knots, control: control.clone(), ..Spline::default() };
    assert!(!s.is_valid());
    assert_eq!(s.tessellate(1e-3), control);
    assert_eq!(s.params(1e-3).len(), s.segments(1e-3) + 1);
    assert!(s.sampled(500).iter().all(|p| *p == control[0]));
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    assert_eq!(Spline::from_control(control, 10_000).degree, Spline::MAX_DEGREE);
}
