use crate::{Bounds2, Segment, Vec2};

/// How many boxes one box of the level above is around.
const RUN: usize = 8;

/// Segments with the boxes around runs of them, to find the few near a place without looking at each:
/// the chords of a curve follow each other, so a run of them takes little room. Two curves of many
/// thousand chords each cross in far fewer places than they have pairs of chords.
pub struct SegmentBoxes<'a> {
    segments: &'a [Segment],
    /// The box of every segment, then the box around every [`RUN`] of those before, up to one.
    levels: Vec<Vec<Bounds2>>,
}

impl<'a> SegmentBoxes<'a> {
    pub fn new(segments: &'a [Segment]) -> Self {
        let mut levels = vec![segments.iter().map(Self::around).collect::<Vec<_>>()];
        while let Some(last) = levels.last().filter(|last| last.len() > 1) {
            let above = last.chunks(RUN).map(|run| run.iter().fold(Bounds2::EMPTY, |all, one| all.union(one))).collect();
            levels.push(above);
        }
        SegmentBoxes { segments, levels }
    }

    /// The box the intersections of a segment are in, with room for their tolerance.
    pub fn around(segment: &Segment) -> Bounds2 {
        let bounds = segment.bounds();
        let size = match segment {
            Segment::Line(_) => bounds.width() + bounds.height(),
            Segment::Arc { arc, .. } => arc.radius,
        };
        bounds.expand(1e-8 * size)
    }

    fn bounds(&self, level: usize, i: usize) -> Option<&Bounds2> {
        self.levels.get(level)?.get(i)
    }

    fn top(&self) -> usize {
        self.levels.len().saturating_sub(1)
    }

    /// The segments from number `from` on whose box meets `area`, with their numbers, in their order.
    pub fn meeting(&self, area: Bounds2, from: usize) -> impl Iterator<Item = (usize, &'a Segment)> + '_ {
        let mut waiting: Vec<(usize, usize)> = vec![(self.top(), 0)];
        std::iter::from_fn(move || {
            while let Some((level, i)) = waiting.pop() {
                let end = (i + 1).saturating_mul(RUN.saturating_pow(u32::try_from(level).unwrap_or(u32::MAX)));
                if end <= from || !self.bounds(level, i).is_some_and(|b| b.intersects(&area)) {
                    continue;
                }
                if level == 0 {
                    return self.segments.get(i).map(|segment| (i, segment));
                }
                waiting.extend((i * RUN..(i + 1) * RUN).rev().map(|below| (level - 1, below)));
            }
            None
        })
    }

    /// The segments that `segment` may cross: those whose box meets its own.
    pub fn crossing(&self, segment: &Segment) -> impl Iterator<Item = &'a Segment> + '_ {
        self.meeting(Self::around(segment), 0).map(|(_, other)| other)
    }

    /// The point of the segments nearest `p`, the first of several as near, and its distance.
    pub fn nearest(&self, p: Vec2) -> Option<(Vec2, f64)> {
        let mut best: Option<(f64, usize, Vec2)> = None;
        let mut waiting: Vec<(f64, usize, usize)> = vec![(0.0, self.top(), 0)];
        while let Some((away, level, i)) = waiting.pop() {
            if best.is_some_and(|(d, ..)| away > d) {
                continue;
            }
            if level > 0 {
                let mut below: Vec<(f64, usize, usize)> =
                    (i * RUN..(i + 1) * RUN).filter_map(|k| Some((self.bounds(level - 1, k)?.distance(p), level - 1, k))).collect();
                // The nearest is looked at first, and leaves out the most of the others.
                below.sort_by(|a, b| b.0.total_cmp(&a.0));
                waiting.extend(below);
            } else if let Some(segment) = self.segments.get(i) {
                let q = segment.closest(p);
                let d = q.dist(p);
                if best.is_none_or(|(b, k, _)| d < b || (d == b && i < k)) {
                    best = Some((d, i, q));
                }
            }
        }
        best.map(|(d, _, q)| (q, d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Arc, Line, intersect_segments};

    /// `n` chords of a wave along `y`.
    fn wave(n: usize, y: f64, phase: f64) -> Vec<Segment> {
        let at = |i: usize| Vec2::new(i as f64 * 0.1, y + (i as f64 * 0.7 + phase).sin());
        (0..n).map(|i| Segment::Line(Line::new(at(i), at(i + 1)))).collect()
    }

    fn mixed() -> Vec<Segment> {
        let mut all = wave(300, 0.0, 0.3);
        all.push(Segment::Arc { arc: Arc::new(Vec2::new(10.0, 0.0), 3.0, 0.2, 5.0), ccw: true });
        all.push(Segment::Line(Line::new(Vec2::new(-1e8, 0.25), Vec2::new(1e8, 0.25))));
        all
    }

    #[test]
    fn the_crossings_are_those_of_every_pair() {
        let (a, b) = (wave(400, 0.2, 0.0), mixed());
        let boxes = SegmentBoxes::new(&b);
        let mut found = 0;
        for s in &a {
            let every: Vec<Vec2> = b.iter().flat_map(|o| intersect_segments(s, o)).collect();
            let near: Vec<Vec2> = boxes.crossing(s).flat_map(|o| intersect_segments(s, o)).collect();
            assert_eq!(near, every);
            found += every.len();
        }
        assert!(found > 100, "{found} crossings");
    }

    #[test]
    fn the_nearest_point_is_that_of_every_segment() {
        let b = mixed();
        let boxes = SegmentBoxes::new(&b);
        for i in 0..200 {
            let p = Vec2::new(f64::from(i) * 0.2 - 5.0, f64::from(i % 17) - 8.0);
            let every = b.iter().map(|s| s.closest(p)).map(|q| (q, q.dist(p))).min_by(|a, b| a.1.total_cmp(&b.1));
            assert_eq!(boxes.nearest(p), every, "{p:?}");
        }
        assert_eq!(SegmentBoxes::new(&[]).nearest(Vec2::ZERO), None);
    }

    /// The numbers go on from the one asked for, and a place with nothing near it looks at few boxes.
    #[test]
    fn meeting_starts_where_it_is_told() {
        let b = wave(1000, 0.0, 0.0);
        let boxes = SegmentBoxes::new(&b);
        let all = Bounds2::new(Vec2::new(-1.0, -2.0), Vec2::new(200.0, 2.0));
        assert_eq!(boxes.meeting(all, 0).map(|(i, _)| i).collect::<Vec<_>>(), (0..1000).collect::<Vec<_>>());
        assert_eq!(boxes.meeting(all, 77).map(|(i, _)| i).collect::<Vec<_>>(), (77..1000).collect::<Vec<_>>());
        assert_eq!(boxes.meeting(Bounds2::new(Vec2::new(0.0, 50.0), Vec2::new(100.0, 51.0)), 0).count(), 0);
    }
}
