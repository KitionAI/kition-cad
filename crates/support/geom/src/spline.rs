use serde::{Deserialize, Serialize};

use crate::spline_fit::FitOptions;
use crate::{Bounds2, Vec2};

/// A (possibly rational) B-spline curve, DXF SPLINE style.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub control: Vec<Vec2>,
    /// Empty = non-rational (all weights 1).
    #[serde(default)]
    pub weights: Vec<f64>,
    #[serde(default)]
    pub fit: Vec<Vec2>,
    #[serde(default)]
    pub closed: bool,
    /// How the curve was built from `fit` (knot parametrisation, end tangents, fit tolerance), so
    /// edits to the fit points rebuild it the same way.
    #[serde(default)]
    pub fit_opts: FitOptions,
}

impl Spline {
    /// A clamped uniform spline over control points.
    pub fn from_control(control: Vec<Vec2>, degree: usize) -> Spline {
        let n = control.len();
        let degree = degree.clamp(1, n.saturating_sub(1).max(1));
        let knots = clamped_uniform_knots(n, degree);
        Spline { degree, knots, control, weights: Vec::new(), fit: Vec::new(), closed: false, fit_opts: FitOptions::default() }
    }

    /// Cubic interpolation through fit points (chord-length parametrisation, natural-ish ends
    /// via a clamped knot vector: solve the banded system for control points).
    pub fn from_fit_points(fit: &[Vec2]) -> Spline {
        Spline::fit_with(fit, false, FitOptions::default())
    }

    /// Smooth closed (periodic) cubic interpolation through fit points. Chord-length parameters
    /// include the closing chord; the knot vector is the periodic (unclamped) extension and the
    /// first `degree` control points repeat at the end, so the curve has continuous tangent and
    /// curvature at the seam. A repeated closing fit point is dropped.
    pub fn from_fit_points_closed(fit: &[Vec2]) -> Spline {
        Spline::fit_with(fit, true, FitOptions::default())
    }

    /// Interpolation through fit points, open or closed (see `from_fit_points_closed`).
    pub fn from_fit(fit: &[Vec2], closed: bool) -> Spline {
        Spline::fit_with(fit, closed, FitOptions::default())
    }

    /// Closed with an unclamped (periodic) knot vector, as DXF flags it (group 70 bit 2).
    pub fn is_periodic(&self) -> bool {
        self.closed && self.knots.first() != self.knots.get(self.degree)
    }

    pub fn is_valid(&self) -> bool {
        let n = self.control.len();
        n > self.degree && self.degree >= 1 && self.knots.len() == n + self.degree + 1 && self.knots.windows(2).all(|w| w.first() <= w.get(1))
    }

    pub fn domain(&self) -> (f64, f64) {
        let lo = self.knots.get(self.degree).copied().unwrap_or(0.0);
        let hi = self.knots.get(self.control.len()).copied().unwrap_or(1.0);
        (lo, hi)
    }

    /// Evaluate at parameter `t`. This looks at all of the knots: for many points of a curve take
    /// [`Spline::curve`].
    pub fn eval(&self, t: f64) -> Vec2 {
        self.curve()(t)
    }

    /// The curve as a function of its parameter, checked once and not at every point. One that is not
    /// valid is its first control point everywhere.
    pub fn curve(&self) -> impl Fn(f64) -> Vec2 + '_ {
        let valid = self.is_valid();
        move |t| if valid { self.at(t) } else { self.control.first().copied().unwrap_or_default() }
    }

    /// The point at parameter `t` of a valid curve (de Boor via basis functions).
    fn at(&self, t: f64) -> Vec2 {
        let n = self.control.len() - 1;
        let (lo, hi) = self.domain();
        let t = t.clamp(lo, hi);
        let span = find_span(n, self.degree, t, &self.knots);
        let b = basis(span, t, self.degree, &self.knots);
        let mut p = Vec2::ZERO;
        let mut wsum = 0.0;
        for (k, nb) in b.iter().enumerate() {
            let idx = span + k - self.degree;
            let w = if self.weights.is_empty() { 1.0 } else { self.weights.get(idx).copied().unwrap_or(1.0) };
            if let Some(c) = self.control.get(idx) {
                p += *c * (nb * w);
                wsum += nb * w;
            }
        }
        if wsum.abs() > 1e-300 { p / wsum } else { p }
    }

    pub fn tessellate(&self, tol: f64) -> Vec<Vec2> {
        if !self.is_valid() {
            return self.control.clone();
        }
        self.sampled(self.segments(tol))
    }

    /// How many segments show the curve to about `tol`: by the length of its control polygon, at
    /// most 4000, and for a curve that turns more often than that shows, four in every span of its
    /// knots, as far as each is longer than a few `tol` (a shorter one shows nothing more).
    pub fn segments(&self, tol: f64) -> usize {
        let tol = tol.max(1e-9);
        let poly: f64 = self.control.windows(2).map(|w| w.first().zip(w.get(1)).map(|(a, b)| a.dist(*b)).unwrap_or(0.0)).sum();
        let n = ((poly / tol).sqrt() * 2.0).clamp(8.0, 2000.0) as usize * self.degree.max(1);
        n.min(4000).max((4 * self.spans()).min((poly / (4.0 * tol)) as usize))
    }

    /// How many polynomial pieces the curve is of: the spans of its knots that are not empty.
    pub fn spans(&self) -> usize {
        self.knots.windows(2).filter(|pair| pair.first() < pair.get(1)).count().max(1)
    }

    /// The curve as `n` segments of the same length in its parameter, from its start to its end.
    pub fn sampled(&self, n: usize) -> Vec<Vec2> {
        let (lo, hi) = self.domain();
        let n = n.max(1);
        let at = self.curve();
        (0..=n).map(|i| at(lo + (hi - lo) * i as f64 / n as f64)).collect()
    }

    pub fn bounds(&self) -> Bounds2 {
        Bounds2::from_points(self.tessellate(1e-3))
    }
}

pub(crate) fn clamped_uniform_knots(n: usize, degree: usize) -> Vec<f64> {
    let mut k = vec![0.0; degree + 1];
    let inner = n.saturating_sub(degree + 1);
    for i in 1..=inner {
        k.push(i as f64 / (inner + 1) as f64);
    }
    k.extend(std::iter::repeat_n(1.0, degree + 1));
    k
}

pub(crate) fn find_span(n: usize, p: usize, u: f64, knots: &[f64]) -> usize {
    let kn = knots.get(n + 1).copied().unwrap_or(1.0);
    if u >= kn {
        return n;
    }
    let mut low = p;
    let mut high = n + 1;
    let mut mid = (low + high) / 2;
    let mut guard = 0;
    while guard < 200 {
        guard += 1;
        let km = knots.get(mid).copied().unwrap_or(0.0);
        let km1 = knots.get(mid + 1).copied().unwrap_or(1.0);
        if u < km {
            high = mid;
        } else if u >= km1 {
            low = mid;
        } else {
            break;
        }
        mid = (low + high) / 2;
    }
    mid
}

pub(crate) fn basis(span: usize, u: f64, p: usize, knots: &[f64]) -> Vec<f64> {
    let mut n = vec![0.0; p + 1];
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    if let Some(x) = n.get_mut(0) {
        *x = 1.0;
    }
    for j in 1..=p {
        let k = |i: isize| knots.get(i.max(0) as usize).copied().unwrap_or(0.0);
        left[j] = u - k(span as isize + 1 - j as isize);
        right[j] = k(span as isize + j as isize) - u;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let tmp = if den.abs() > 1e-300 { n[r] / den } else { 0.0 };
            n[r] = saved + right[r + 1] * tmp;
            saved = left[j - r] * tmp;
        }
        n[j] = saved;
    }
    n
}

/// Gaussian elimination with partial pivoting.
#[allow(clippy::needless_range_loop)]
pub(crate) fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let piv = (c..n).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[piv][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            if f != 0.0 {
                for k in c..n {
                    a[r][k] -= f * a[c][k];
                }
                b[r] -= f * b[c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - s) / a[r][r];
    }
    Some(x)
}

/// One equation: its columns with their factors, in ascending order of column, and its right side.
pub(crate) type SparseRow = (Vec<(usize, f64)>, Vec2);

/// Solves as many equations as unknowns where each names only a few of them, near each other or at
/// the two ends (the points of a curve, open or closed). Gaussian elimination with partial pivoting
/// over the stored factors alone, so memory and time grow with the number of rows, not its square.
pub(crate) fn solve_sparse(rows: Vec<SparseRow>) -> Option<Vec<Vec2>> {
    let n = rows.len();
    // The rows still to reduce, under their first column.
    let mut waiting: Vec<Vec<SparseRow>> = vec![Vec::new(); n];
    for row in rows {
        waiting.get_mut(row.0.first()?.0)?.push(row);
    }
    let mut reduced: Vec<SparseRow> = Vec::with_capacity(n);
    for column in 0..n {
        let mut here = std::mem::take(waiting.get_mut(column)?);
        // More rows than the columns they name depend on each other: there is no one solution.
        let mut named: Vec<usize> = here.iter().flat_map(|row| row.0.iter().map(|cell| cell.0)).collect();
        named.sort_unstable();
        named.dedup();
        if here.len() > named.len() {
            return None;
        }
        let first = |row: &SparseRow| row.0.first().map_or(0.0, |cell| cell.1.abs());
        let (at, _) = here.iter().enumerate().max_by(|a, b| first(a.1).total_cmp(&first(b.1)))?;
        let pivot = here.swap_remove(at);
        let (&(_, factor), tail) = pivot.0.split_first()?;
        if factor.abs() < 1e-14 {
            return None;
        }
        for (cells, right) in here {
            let (&(_, value), rest) = cells.split_first()?;
            let f = value / factor;
            let left = if f == 0.0 { rest.to_vec() } else { minus(rest, tail, f) };
            waiting.get_mut(left.first()?.0)?.push((left, right - pivot.1 * f));
        }
        reduced.push(pivot);
    }
    let mut x = vec![Vec2::ZERO; n];
    for (column, (cells, right)) in reduced.iter().enumerate().rev() {
        let ((_, factor), tail) = cells.split_first()?;
        let known = tail.iter().fold(Vec2::ZERO, |sum, (k, v)| sum + x.get(*k).copied().unwrap_or_default() * *v);
        *x.get_mut(column)? = (*right - known) / *factor;
    }
    Some(x)
}

/// `a - b * f` over their columns.
fn minus(a: &[(usize, f64)], b: &[(usize, f64)], f: f64) -> Vec<(usize, f64)> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(&(i, v)), Some(&(j, w))) if i == j => {
                out.push((i, v - f * w));
                a.next();
                b.next();
            }
            (Some(&(i, v)), next) if next.is_none_or(|(j, _)| i < *j) => {
                out.push((i, v));
                a.next();
            }
            (_, Some(&(j, w))) => {
                out.push((j, -f * w));
                b.next();
            }
            _ => return out,
        }
    }
}
