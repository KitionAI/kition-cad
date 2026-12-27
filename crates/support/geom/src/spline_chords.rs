//! Where a spline is cut into the chords it is shown, measured, trimmed and written with.
//!
//! Even steps of the parameter follow a curve whose knots are even. What a curve has between two
//! knots that are near each other (a corner, a bump) falls between two of the steps and is lost, and
//! the extents of the curve with it. So a step is cut further where the curve may be farther from its
//! chord than the tolerance. How far it may be follows from the control points alone: a stretch of
//! `h` with a second derivative of `m` at most is within `h * h * m / 8` of its chord, and any
//! stretch is as near to it as the farthest of the control points it is made of. Two knots nearly in one
//! place of the parameter may have a whole bump between them: only what the curve moves by there, the
//! distance between its control points, says that nothing is to be seen.

use crate::{Line, Spline, Vec2};

/// The most chords a curve has more than its even steps and its knots. What needs more than that is
/// shown as near as so many come, the farthest off cut the most.
const MORE: f64 = 8000.0;

/// The curve between two knots that differ: one polynomial, or the quotient of two.
struct Piece {
    from: f64,
    to: f64,
    /// The number of the knot at `from`. The control points of the piece are those from
    /// `knot - degree` to `knot`.
    knot: usize,
    /// The most its first derivative can be: from one point to another it goes no farther than this
    /// times the parameter between them.
    speed: f64,
    /// The most its second derivative can be.
    bend: f64,
    /// Whether the curve may turn a corner at `from`: as many knots there as its degree.
    corner: bool,
}

/// A stretch of the parameter and how many chords it asks for, 1 or less where one will do.
struct Stretch {
    from: f64,
    to: f64,
    need: f64,
}

impl Stretch {
    fn cut(&self, chords: usize, out: &mut Vec<f64>) {
        out.extend((0..chords).map(|i| self.from + (self.to - self.from) * i as f64 / chords as f64));
    }
}

/// How many chords keep a stretch of `h` within `tol` of a curve that bends by `bend` at most.
fn chords(h: f64, bend: f64, tol: f64) -> f64 {
    let need = h * (bend / (8.0 * tol)).sqrt();
    if need.is_finite() { need } else { 0.0 }
}

impl Spline {
    /// The curve as chords that are within `tol` of it. That holds for a valid curve of finite numbers
    /// and weights above 0, up to 8000 chords more than its even steps and its knots.
    pub fn tessellate(&self, tol: f64) -> Vec<Vec2> {
        if !self.is_valid() {
            return self.control.clone();
        }
        let at = self.curve();
        self.params(tol).into_iter().map(at).collect()
    }

    /// The curve as `n` segments of the same length in its parameter, from its start to its end.
    pub fn sampled(&self, n: usize) -> Vec<Vec2> {
        let at = self.curve();
        self.even(n).into_iter().map(at).collect()
    }

    /// The curve as `n` chords at most, more of them where it bends more: for one that may take no
    /// more than that. Every knot is the end of a chord, unless there are more knots than chords.
    pub fn shared_out(&self, n: usize) -> Vec<Vec2> {
        let at = self.curve();
        let pieces = self.pieces();
        let stretches: Vec<Stretch> = pieces.iter().map(|p| Stretch { from: p.from, to: p.to, need: chords(p.to - p.from, p.bend, 1.0) }).collect();
        let asked: f64 = stretches.iter().map(|s| s.need).sum();
        let (Some(last), Some(more)) = (stretches.last(), n.checked_sub(stretches.len())) else { return self.sampled(n) };
        // Where next to nothing is asked for, the share of it is more than a number holds.
        let share = Some(more as f64 / asked).filter(|share| share.is_finite()).unwrap_or(0.0);
        let mut out = Vec::with_capacity(n + 1);
        let whole = |sum: f64| (sum + 1e-9).floor() as usize;
        let mut sum = 0.0;
        for stretch in &stretches {
            let before = whole(sum);
            sum += stretch.need * share;
            stretch.cut(1 + whole(sum) - before, &mut out);
        }
        out.push(last.to);
        out.into_iter().map(at).collect()
    }

    /// The parameters, from the start of the curve to its end, whose points [`Spline::tessellate`]
    /// answers: the even steps of [`Spline::segments`], and more where those do not do.
    pub fn params(&self, tol: f64) -> Vec<f64> {
        let tol = tol.max(1e-9);
        let even = self.even(self.segments(tol));
        let pieces = self.pieces();
        if pieces.is_empty() {
            return even;
        }
        let (lo, hi) = self.domain();
        // Two points of the curve that are this near, by the parameter and by the way between them, are
        // one: there is nothing between them to see.
        let (near, still) = ((hi - lo) * 1e-12, tol * 1e-3);
        let at = self.curve();
        let mut stretches: Vec<Stretch> = Vec::with_capacity(even.len());
        let mut rest = pieces.as_slice();
        for (a, b) in even.iter().copied().zip(even.iter().copied().skip(1)) {
            while let Some((first, next)) = rest.split_first()
                && !next.is_empty()
                && first.to <= a
            {
                rest = next;
            }
            let met = rest.get(..rest.iter().take_while(|p| p.from < b).count().max(1)).unwrap_or(rest);
            let need = chords(b - a, met.iter().map(|p| p.bend).fold(0.0, f64::max), tol);
            let corner = met.iter().skip(1).any(|p| p.corner);
            if !corner && (need <= 1.0 || self.is_flat(met, Line::new(at(a), at(b)), tol)) {
                stretches.push(Stretch { from: a, to: b, need: 1.0 });
                continue;
            }
            // How far the curve goes at most in each piece, and after its end up to `b`.
            let ways: Vec<f64> = met.iter().map(|p| p.speed * (p.to.min(b) - p.from.max(a))).collect();
            let mut after = vec![0.0];
            for way in ways.iter().skip(1).rev() {
                after.push(after.last().copied().unwrap_or(0.0) + way);
            }
            let mut from = a;
            let mut gone = 0.0;
            for ((i, piece), (way, after)) in met.iter().enumerate().zip(ways.iter().zip(after.iter().rev())) {
                gone += way;
                let one = |between: f64, way: f64| between <= near && way <= still;
                let last = i + 1 == met.len() || one(b - piece.to, *after) && !one(piece.to - from, gone);
                let to = if last { b } else { piece.to };
                if last || !one(to - from, gone) {
                    stretches.push(Stretch { from, to, need: chords(to - from, piece.bend, tol) });
                    (from, gone) = (to, 0.0);
                }
                if last {
                    break;
                }
            }
        }
        let asked: f64 = stretches.iter().map(|s| s.need).filter(|need| *need > 1.0).sum();
        let share = if asked > MORE { MORE / asked } else { 1.0 };
        let mut out = Vec::with_capacity(stretches.len() + 1);
        for stretch in &stretches {
            stretch.cut((stretch.need * share).ceil().max(1.0) as usize, &mut out);
        }
        out.extend(even.last());
        out
    }

    /// The length of the lines from each control point to the next: the curve is no longer.
    pub fn polygon_len(&self) -> f64 {
        self.control.iter().zip(self.control.iter().skip(1)).map(|(a, b)| a.dist(*b)).sum()
    }

    /// `n` steps of the same length from the start of the parameter to its end.
    fn even(&self, n: usize) -> Vec<f64> {
        let (lo, hi) = self.domain();
        let n = n.max(1);
        (0..=n).map(|i| lo + (hi - lo) * i as f64 / n as f64).collect()
    }

    /// The pieces of the curve from its start to its end. None of one that is not valid, and none
    /// where its numbers do not say how far it goes and bends: a weight that is not above 0 (it may run
    /// off to infinity) or a value past what a number holds.
    fn pieces(&self) -> Vec<Piece> {
        if !self.is_valid() || self.weights.iter().any(|w| !(w.is_finite() && *w > 0.0)) {
            return Vec::new();
        }
        let p = self.degree;
        let knot = |i: usize| self.knots.get(i).copied().unwrap_or_default();
        let pieces: Vec<Piece> = (p..self.control.len())
            .filter(|i| knot(*i) < knot(i + 1))
            .map(|i| {
                let (speed, bend) = self.speed_and_bend(i);
                Piece { from: knot(i), to: knot(i + 1), knot: i, speed, bend, corner: knot(i + 1 - p) == knot(i) }
            })
            .collect();
        if pieces.iter().all(|p| p.speed.is_finite() && p.bend.is_finite()) { pieces } else { Vec::new() }
    }

    /// The most the first and the second derivative of the curve can be from knot `i` to the next. The
    /// derivatives of a B-spline are B-splines, no larger than the largest of their control points. A rational
    /// curve `a / w` is counted from its first control point there: with `|a / w|` below `reach`, its
    /// derivative is below `(|a'| + |w'| reach) / w`, and the second one follows in the same way.
    fn speed_and_bend(&self, i: usize) -> (f64, f64) {
        let first = i.saturating_sub(self.degree);
        let control = self.control.get(first..=i).unwrap_or_default();
        let origin = control.first().copied().unwrap_or_default();
        let weight = |j: usize| self.weights.get(j).copied().unwrap_or(1.0);
        let points: Vec<(Vec2, f64)> = control.iter().enumerate().map(|(k, c)| ((*c - origin) * weight(first + k), weight(first + k))).collect();
        let once = self.slopes(&points, first, 1);
        let twice = self.slopes(&once, first, 2);
        let far = |of: &[(Vec2, f64)]| of.iter().map(|(v, _)| v.len()).fold(0.0, f64::max);
        if self.weights.is_empty() {
            return (far(&once), far(&twice));
        }
        let turn = |of: &[(Vec2, f64)]| of.iter().map(|(_, w)| w.abs()).fold(0.0, f64::max);
        let reach = control.iter().map(|c| c.dist(origin)).fold(0.0, f64::max);
        let least = points.iter().map(|(_, w)| *w).fold(f64::INFINITY, f64::min);
        let speed = (far(&once) + turn(&once) * reach) / least;
        (speed, (far(&twice) + 2.0 * turn(&once) * speed + turn(&twice) * reach) / least)
    }

    /// The control points of the derivative of the B-spline of `values`, which is the derivative of
    /// `order - 1` already. `first` is the number of the first of them.
    fn slopes(&self, values: &[(Vec2, f64)], first: usize, order: usize) -> Vec<(Vec2, f64)> {
        let p = self.degree;
        let knot = |i: usize| self.knots.get(i).copied().unwrap_or_default();
        let pairs = values.iter().zip(values.iter().skip(1)).enumerate();
        pairs
            .map(|(k, ((a, v), (b, w)))| {
                let by = (p + 1 - order) as f64 / (knot(first + k + p + 1) - knot(first + k + order));
                ((*b - *a) * by, (w - v) * by)
            })
            .collect()
    }

    /// Whether all the control points of `pieces` are within `tol` of `chord`, and so the curve is.
    fn is_flat(&self, pieces: &[Piece], chord: Line, tol: f64) -> bool {
        let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else { return false };
        let of = self.control.get(first.knot.saturating_sub(self.degree)..=last.knot).unwrap_or_default();
        !of.is_empty() && of.iter().all(|c| chord.dist(*c) <= tol)
    }
}
