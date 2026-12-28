//! Kition CAD text layout.
//!
//! Turns TEXT and MTEXT into stroke polylines with the built-in single-stroke font
//! ("Kition CAD Stroke") or glyph outlines of TrueType fonts ([`ttf`]): the kit's own and those of
//! the computer ([`package`]), with a per-character fallback for characters the chosen font lacks.
//! Handles the
//! `%%` control codes, alignment modes, width factor, obliquing, MTEXT inline formatting
//! (paragraphs, stacking, height changes), word wrap and attachment points.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod mtext;
pub mod names;
pub mod package;
mod stroke;
pub mod ttf;

use kition_cad_geom::{Bounds2, Vec2};

pub use mtext::{
    MTextColor, MTextLayout, MTextParams, MTextPiece, layout_mtext, layout_mtext_with, mtext_fonts, mtext_from_plain, mtext_lines, plain_mtext,
    replace_mtext, replace_text, set_mtext,
};

/// Name of the built-in font.
pub const BUILTIN_FONT: &str = "Kition CAD Stroke";

/// One laid-out run of text: strokes in local coordinates (baseline at y = 0, x from 0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub strokes: Vec<Vec<Vec2>>,
    pub width: f64,
}

/// Replace `%%` control codes: `%%d` degree, `%%p` plus/minus, `%%c` diameter, `%%%` percent,
/// `%%nnn` character code. Underline/overline toggles (`%%u`, `%%o`) are returned as flags
/// per character.
pub fn decode_controls(s: &str) -> Vec<(char, bool, bool)> {
    let mut out = Vec::with_capacity(s.len());
    let (mut under, mut over) = (false, false);
    let mut skip = 0;
    for (at, c) in s.char_indices() {
        if at < skip {
            continue;
        }
        if c == '%'
            && let Some((len, symbol)) = s.get(at..).and_then(percent_code)
        {
            skip = at + len;
            match symbol {
                Some(ch) => out.push((ch, under, over)),
                None if s.as_bytes().get(at + 2).is_some_and(|c| c.eq_ignore_ascii_case(&b'u')) => under = !under,
                None => over = !over,
            }
        } else {
            out.push((c, under, over));
        }
    }
    out
}

/// A control code's length in ASCII characters and the character it shows, if any.
fn percent_code(s: &str) -> Option<(usize, Option<char>)> {
    let code = s.strip_prefix("%%")?.as_bytes();
    let symbol = match code.first()?.to_ascii_lowercase() {
        b'd' => Some('°'),
        b'p' => Some('±'),
        b'c' => Some('⌀'),
        b'%' => Some('%'),
        b'u' | b'o' => None,
        b'0'..=b'9' => {
            let digits = code.iter().take(3).take_while(|b| b.is_ascii_digit());
            let mut len = 2;
            let mut value = 0;
            for digit in digits {
                value = value * 10 + u32::from(*digit - b'0');
                len += 1;
            }
            return Some((len, char::from_u32(value)));
        }
        _ => return None,
    };
    Some((3, symbol))
}

/// A single line as drawn, without the decoration switches.
pub fn plain_text(text: &str) -> String {
    if !text.contains("%%") {
        return text.to_owned();
    }
    decode_controls(text).into_iter().map(|(c, _, _)| c).collect()
}

/// Two literal percent signs as two escapes. An isolated percent sign needs no escape.
pub fn text_from_plain(text: &str) -> String {
    text.replace("%%", "%%%%%%")
}

/// Advance width of one character at height 1 and width factor 1.
pub fn char_advance(c: char) -> f64 {
    match stroke::glyph(c) {
        Some((w, _)) => (w + stroke::GAP) / stroke::CAP,
        None if c.is_whitespace() => (2.4 + stroke::GAP) / stroke::CAP,
        None => (4.0 + stroke::GAP) / stroke::CAP,
    }
}

/// Advance of `c` in the stroke font at height `h` and width factor `wf`; characters the
/// stroke font lacks take a fallback font's advance when one has them.
fn stroke_advance(c: char, h: f64, wf: f64) -> f64 {
    if stroke::glyph(c).is_some() || c.is_whitespace() {
        return char_advance(c) * h * wf;
    }
    ttf::fallback_glyph(c).map_or_else(|| box_advance(c) * h * wf, |g| g.advance * h / g.cap * wf)
}

/// Advance, in text heights, of a character drawn as the missing-glyph box: what its font will give
/// it, when that is one of the kit's whose file is on its way.
fn box_advance(c: char) -> f64 {
    package::room_to_come(c).unwrap_or_else(|| char_advance(c))
}

/// Shape a single line in the stroke font at `height`, with `width_factor` and `oblique`
/// (radians). Characters the stroke font lacks are drawn from a fallback font that has them
/// (glyph outlines, sized like TrueType text), else as a missing-glyph box.
pub fn shape_stroke(s: &str, height: f64, width_factor: f64, oblique: f64) -> Shaped {
    let h = if height.is_finite() && height > 0.0 { height } else { 1.0 };
    let wf = if width_factor.is_finite() && width_factor.abs() > 1e-6 { width_factor } else { 1.0 };
    let sc = h / stroke::CAP;
    let shear = oblique.tan().clamp(-10.0, 10.0);
    let mut out = Shaped::default();
    let mut x = 0.0;
    let mut under_start: Option<f64> = None;
    let mut over_start: Option<f64> = None;
    for (c, under, over) in decode_controls(s) {
        let mut adv = char_advance(c) * h * wf;
        match stroke::glyph(c) {
            Some((_, spec)) => {
                for st in stroke::strokes(spec) {
                    let pts: Vec<Vec2> = st.iter().map(|(gx, gy)| Vec2::new(x + (gx * sc * wf) + gy * sc * shear, gy * sc)).collect();
                    if pts.len() == 1 {
                        if let Some(p) = pts.first() {
                            out.strokes.push(vec![*p, *p + Vec2::new(sc * 0.2, 0.0)]);
                        }
                    } else {
                        out.strokes.push(pts);
                    }
                }
            }
            None if !c.is_whitespace() => match ttf::fallback_glyph(c) {
                Some(g) => {
                    let contours = ttf::place_glyph(&g, x, h, wf, shear);
                    if !contours.is_empty() {
                        out.glyphs.push(contours);
                    }
                    adv = g.advance * h / g.cap * wf;
                }
                None => {
                    adv = box_advance(c) * h * wf;
                    // Unknown glyph: a small box, like a missing-glyph rectangle.
                    let w = 4.0 * sc * wf;
                    out.strokes.push(vec![Vec2::new(x, 0.0), Vec2::new(x + w, 0.0), Vec2::new(x + w, h), Vec2::new(x, h), Vec2::new(x, 0.0)]);
                }
            },
            None => {}
        }
        // Decorations.
        match (under, under_start) {
            (true, None) => under_start = Some(x),
            (false, Some(sx)) => {
                out.strokes.push(vec![Vec2::new(sx, -h * 0.2), Vec2::new(x, -h * 0.2)]);
                under_start = None;
            }
            _ => {}
        }
        match (over, over_start) {
            (true, None) => over_start = Some(x),
            (false, Some(sx)) => {
                out.strokes.push(vec![Vec2::new(sx, h * 1.2), Vec2::new(x, h * 1.2)]);
                over_start = None;
            }
            _ => {}
        }
        x += adv;
    }
    let end = (x - stroke::GAP * sc * wf).max(0.0);
    if let Some(sx) = under_start {
        out.strokes.push(vec![Vec2::new(sx, -h * 0.2), Vec2::new(end, -h * 0.2)]);
    }
    if let Some(sx) = over_start {
        out.strokes.push(vec![Vec2::new(sx, h * 1.2), Vec2::new(end, h * 1.2)]);
    }
    out.width = end;
    out
}

/// Lay out a single line at `height`, with `width_factor` and `oblique` (radians), in the
/// stroke font (fallback glyphs become closed outlines).
pub fn layout_line(s: &str, height: f64, width_factor: f64, oblique: f64) -> Run {
    let sh = shape_stroke(s, height, width_factor, oblique);
    let mut strokes = sh.strokes;
    strokes.extend(sh.glyphs.into_iter().flatten());
    Run { strokes, width: sh.width }
}

/// Width of a line without building strokes.
pub fn line_width(s: &str, height: f64, width_factor: f64) -> f64 {
    let n: f64 = decode_controls(s).iter().map(|(c, _, _)| stroke_advance(*c, height, width_factor)).sum();
    (n - stroke::GAP / stroke::CAP * height * width_factor).max(0.0)
}

/// The font a piece of text is set in: the built-in stroke font or a TrueType / OpenType face
/// (outlines). Either way, characters the font lacks come from a fallback font.
#[derive(Clone, Debug, Default)]
pub enum TextFont {
    #[default]
    Stroke,
    Outline(ttf::Face),
}

impl TextFont {
    /// Resolve a text style font name: a TTF/OTF/TTC when found ([`ttf::find`]); else, for a font we
    /// can't find (an SHX file, a missing TTF), the FONTALT font ([`ttf::font_alt`]) when set;
    /// else the stroke font.
    pub fn resolve(name: &str) -> TextFont {
        if let Some(f) = ttf::find(name) {
            return TextFont::Outline(f);
        }
        let n = name.trim();
        if n.is_empty() || n.eq_ignore_ascii_case(BUILTIN_FONT) {
            return TextFont::Stroke;
        }
        ttf::find(&ttf::font_alt()).map(TextFont::Outline).unwrap_or(TextFont::Stroke)
    }
    pub fn is_outline(&self) -> bool {
        matches!(self, TextFont::Outline(_))
    }
    /// Whether the font draws `c` itself; what it does not have a fallback font draws.
    pub fn has(&self, c: char) -> bool {
        c.is_whitespace()
            || match self {
                TextFont::Stroke => stroke::glyph(c).is_some(),
                TextFont::Outline(face) => face.has_glyph(c),
            }
    }
}

/// Shaped text in local or world coordinates: open strokes (stroke-font glyphs, underlines,
/// fraction bars) and closed glyph outlines grouped per glyph (fill each group even-odd).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shaped {
    pub strokes: Vec<Vec<Vec2>>,
    pub glyphs: Vec<Vec<Vec<Vec2>>>,
    pub width: f64,
}

impl Shaped {
    /// Apply a point transform to every vertex.
    pub fn map(&mut self, f: impl Fn(Vec2) -> Vec2) {
        for s in &mut self.strokes {
            for p in s.iter_mut() {
                *p = f(*p);
            }
        }
        for g in &mut self.glyphs {
            for c in g.iter_mut() {
                for p in c.iter_mut() {
                    *p = f(*p);
                }
            }
        }
    }
    /// Append another shaped piece (already in the same coordinates).
    pub fn extend(&mut self, other: Shaped) {
        self.strokes.extend(other.strokes);
        self.glyphs.extend(other.glyphs);
    }
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.glyphs.is_empty()
    }
    /// All geometry as polylines (outlines become closed polylines).
    pub fn outlines(&self) -> Vec<Vec<Vec2>> {
        let mut v = self.strokes.clone();
        v.extend(self.glyphs.iter().flatten().cloned());
        v
    }
}

/// Underline / overline strokes from per-character spans `(x0, x1, underline, overline)`.
pub(crate) fn decorations(spans: &[(f64, f64, bool, bool)], h: f64) -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    for (which, y) in [(0usize, -h * 0.2), (1usize, h * 1.2)] {
        let mut start: Option<f64> = None;
        let mut end = 0.0;
        for (x0, x1, u, o) in spans {
            let on = if which == 0 { *u } else { *o };
            match (on, start) {
                (true, None) => {
                    start = Some(*x0);
                    end = *x1;
                }
                (true, Some(_)) => end = *x1,
                (false, Some(sx)) => {
                    out.push(vec![Vec2::new(sx, y), Vec2::new(end, y)]);
                    start = None;
                }
                (false, None) => {}
            }
        }
        if let Some(sx) = start {
            out.push(vec![Vec2::new(sx, y), Vec2::new(end, y)]);
        }
    }
    out
}

/// Shape one line in `font` (baseline at y = 0, x from 0). TrueType fonts that fail to parse
/// fall back to the stroke font.
pub fn shape_line(font: &TextFont, s: &str, height: f64, width_factor: f64, oblique: f64) -> Shaped {
    if let TextFont::Outline(face) = font
        && let Some(sh) = ttf::shape(face, s, height, width_factor, oblique)
    {
        return sh;
    }
    shape_stroke(s, height, width_factor, oblique)
}

/// How far the pen moves after setting `s` in `font`: the width plus the stroke font's letter
/// gap after the last character, where the next piece of the same line starts.
pub fn text_advance(font: &TextFont, s: &str, height: f64, width_factor: f64) -> f64 {
    if let TextFont::Outline(face) = font
        && let Some(w) = ttf::width(face, s, height, width_factor)
    {
        return w;
    }
    decode_controls(s).iter().map(|(c, _, _)| stroke_advance(*c, height, width_factor)).sum()
}

/// Width of one line in `font`.
pub fn text_width(font: &TextFont, s: &str, height: f64, width_factor: f64) -> f64 {
    if let TextFont::Outline(face) = font
        && let Some(w) = ttf::width(face, s, height, width_factor)
    {
        return w;
    }
    line_width(s, height, width_factor)
}

/// Horizontal / vertical alignment for single-line text (matches DXF 72/73 semantics).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    /// Fit between two points, scaling height.
    Aligned,
    /// Centred horizontally and vertically.
    Middle,
    /// Fit between two points, scaling width.
    Fit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Baseline,
    Bottom,
    Middle,
    Top,
}

/// Single-line text placement: insertion, alignment, rotation and the text style's
/// generation flags. Shared by the stroke and TrueType fonts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextParams {
    pub insert: Vec2,
    pub align_pt: Option<Vec2>,
    pub height: f64,
    pub rotation: f64,
    pub width_factor: f64,
    pub oblique: f64,
    pub h: Align,
    pub v: VAlign,
    /// Mirrored in X (text style "Backwards").
    pub backwards: bool,
    /// Mirrored in Y (text style "Upside down").
    pub upside_down: bool,
}

impl TextParams {
    pub fn new(insert: Vec2, height: f64) -> Self {
        TextParams {
            insert,
            align_pt: None,
            height,
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            h: Align::Left,
            v: VAlign::Baseline,
            backwards: false,
            upside_down: false,
        }
    }
    /// Centred on `p` both ways (dimension and table text).
    pub fn centered(p: Vec2, height: f64, rotation: f64) -> Self {
        TextParams { align_pt: Some(p), rotation, h: Align::Middle, v: VAlign::Middle, ..TextParams::new(p, height) }
    }
}

/// Place a single-line TEXT in world coordinates with any font. Returns the shaped text and its
/// bounding box.
pub fn place(font: &TextFont, s: &str, p: &TextParams) -> (Shaped, Bounds2) {
    let mut height = if p.height > 0.0 && p.height.is_finite() { p.height } else { 1.0 };
    let mut wf = p.width_factor;
    let mut rot = if p.rotation.is_finite() { p.rotation } else { 0.0 };
    let insert = p.insert;
    if matches!(p.h, Align::Aligned | Align::Fit)
        && let Some(p2) = p.align_pt
    {
        let len = insert.dist(p2);
        rot = insert.angle_to(p2);
        let w = text_width(font, s, height, wf);
        if w > 1e-12 && len > 1e-12 {
            let k = len / w;
            if p.h == Align::Aligned {
                height *= k;
            } else {
                wf *= k;
            }
        }
    }
    let mut sh = shape_line(font, s, height, wf, p.oblique);
    let width = sh.width;
    // Every justification but baseline-left (and aligned/fit, which span both points) is placed by
    // its alignment point (DXF group 11); the insertion point (group 10) is then a computed point.
    let origin = match (p.h, p.v) {
        (Align::Left, VAlign::Baseline) | (Align::Aligned | Align::Fit, _) => insert,
        _ => p.align_pt.unwrap_or(insert),
    };
    let dx = match p.h {
        Align::Left | Align::Aligned | Align::Fit => 0.0,
        Align::Center | Align::Middle => -width / 2.0,
        Align::Right => -width,
    };
    let dy = match (p.h, p.v) {
        (Align::Middle, _) => -height / 2.0,
        (_, VAlign::Baseline) => 0.0,
        (_, VAlign::Bottom) => height / 3.0,
        (_, VAlign::Middle) => -height / 2.0,
        (_, VAlign::Top) => -height,
    };
    let local = Vec2::new(dx, dy);
    let (mx, my) = (if p.backwards { -1.0 } else { 1.0 }, if p.upside_down { -1.0 } else { 1.0 });
    let xf = |q: Vec2| {
        let l = q + local;
        origin + Vec2::new(l.x * mx, l.y * my).rotate(rot)
    };
    sh.map(xf);
    let bb = Bounds2::from_points(
        [Vec2::new(0.0, -height / 3.0), Vec2::new(width, -height / 3.0), Vec2::new(width, height), Vec2::new(0.0, height)].map(xf),
    );
    (sh, bb)
}

/// Place a single-line TEXT in world coordinates with the stroke font. Returns strokes and the
/// text's bounding box.
#[allow(clippy::too_many_arguments)]
pub fn place_text(
    s: &str,
    insert: Vec2,
    align_pt: Option<Vec2>,
    height: f64,
    rotation: f64,
    width_factor: f64,
    oblique: f64,
    h: Align,
    v: VAlign,
) -> (Vec<Vec<Vec2>>, Bounds2) {
    let p = TextParams { insert, align_pt, height, rotation, width_factor, oblique, h, v, backwards: false, upside_down: false };
    let (sh, bb) = place(&TextFont::Stroke, s, &p);
    (sh.strokes, bb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ascii_printable_has_a_glyph() {
        for c in ' '..='~' {
            assert!(stroke::glyph(c).is_some(), "missing glyph {c:?}");
        }
    }

    #[test]
    fn areas_volumes_and_sizes_are_drawn_in_the_stroke_font() {
        // Floor plans write "23.3 m²" and "2×4". The font has strokes of its own for each sign, no two
        // the same.
        let mut specs = std::collections::BTreeSet::new();
        for c in ['¹', '²', '³', '×', 'µ', 'μ'] {
            let (w, spec) = stroke::glyph(c).unwrap_or_else(|| panic!("missing glyph {c:?}"));
            let drawn = stroke::strokes(spec);
            assert!(!drawn.is_empty() && drawn.iter().all(|stroke| stroke.len() > 1), "{c:?} draws nothing");
            for (x, y) in drawn.into_iter().flatten() {
                assert!(x >= 0.0 && x <= w && (-2.0..=6.0).contains(&y), "{c:?} ({x}, {y}) is off the grid");
            }
            specs.insert(spec);
        }
        assert_eq!(specs.len(), 5, "the micro sign and the Greek letter are one shape");
        let sh = shape_stroke("23.3 m²", 1.0, 1.0, 0.0);
        assert!(sh.glyphs.is_empty(), "no other font is needed");
        assert!((line_width("23.3 m²", 1.0, 1.0) - sh.width).abs() < 1e-9);
        // The digit is drawn after the m and raised: the box of a missing character starts on the baseline.
        let bare = shape_stroke("23.3 m", 1.0, 1.0, 0.0);
        let digit: Vec<Vec2> = sh.strokes.iter().skip(bare.strokes.len()).flatten().copied().collect();
        assert!(!digit.is_empty() && digit.iter().all(|p| p.x >= bare.width && p.y > 0.4), "{digit:?}");
    }

    #[test]
    fn glyph_points_stay_in_grid() {
        for c in ' '..='~' {
            let (w, spec) = stroke::glyph(c).unwrap();
            for st in stroke::strokes(spec) {
                for (x, y) in st {
                    assert!(x >= 0.0 && x <= w, "{c:?} x={x} w={w}");
                    assert!((-2.0..=6.0).contains(&y), "{c:?} y={y}");
                }
            }
        }
    }

    #[test]
    fn control_codes() {
        let d: String = decode_controls("45%%d %%p0.1 %%c10 100%%%").iter().map(|x| x.0).collect();
        assert_eq!(d, "45° ±0.1 ⌀10 100%");
        let u = decode_controls("%%uab%%uc");
        assert!(u[0].1 && u[1].1 && !u[2].1);
        assert_eq!(decode_controls("%%065")[0].0, 'A');
        assert_eq!(decode_controls("%%").len(), 2);
    }

    #[test]
    fn line_metrics_scale_with_height() {
        let a = layout_line("HELLO", 1.0, 1.0, 0.0);
        let b = layout_line("HELLO", 2.0, 1.0, 0.0);
        assert!((b.width - 2.0 * a.width).abs() < 1e-9);
        assert!((line_width("HELLO", 1.0, 1.0) - a.width).abs() < 1e-9);
    }

    #[test]
    fn center_alignment_centres_on_point() {
        let (_, bb) = place_text("ABC", Vec2::ZERO, Some(Vec2::new(10.0, 0.0)), 1.0, 0.0, 1.0, 0.0, Align::Center, VAlign::Baseline);
        assert!((bb.center().x - 10.0).abs() < 1e-9);
    }

    #[test]
    fn fit_spans_both_points() {
        let (_, bb) = place_text("ABC", Vec2::ZERO, Some(Vec2::new(10.0, 0.0)), 1.0, 0.0, 1.0, 0.0, Align::Fit, VAlign::Baseline);
        assert!((bb.width() - 10.0).abs() < 1e-6);
        assert!((bb.max.y - 1.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod ttf_tests {
    /// A font file the kit brings (`resources.lock.json`).
    fn font_file(name: &str) -> Vec<u8> {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        kition_resources::RepositoryFiles::of(&repo).and_then(|files| files.read(&format!("fonts/{name}"))).unwrap()
    }

    #[test]
    fn outlines_of_a_font_are_as_high_as_the_text() {
        let face = crate::ttf::Face::new(std::sync::Arc::new(font_file("inter/Inter-Variable.ttf")), 0).unwrap();
        let run = crate::ttf::layout_line(&face, "CAD", 1.0, 1.0, 0.0).unwrap();
        assert!(run.strokes.len() >= 3, "glyph contours");
        assert!(run.width > 1.5 && run.width < 4.0, "width {}", run.width);
        let maxy = run.strokes.iter().flatten().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!((maxy - 1.0).abs() < 0.1, "cap height ~ text height, got {maxy}");
    }

    #[test]
    fn stroke_names_are_not_ttf() {
        assert!(crate::ttf::find("txt.shx").is_none());
        assert!(crate::ttf::find("").is_none());
        let junk = crate::ttf::Face { bytes: std::sync::Arc::new(b"not a font".to_vec()), index: 0 };
        assert!(crate::ttf::layout_line(&junk, "x", 1.0, 1.0, 0.0).is_none());
    }

    #[test]
    fn fallback_ranking_prefers_wide_coverage_regular_fonts() {
        let stems: Vec<String> =
            ["zapfino", "dejavusans", "notosanscjk-bold", "notosanscjk-regular", "wqy-zenhei", "notosansarabic-regular", "arial"]
                .map(String::from)
                .to_vec();
        let r = crate::ttf::rank_fallback(&stems);
        assert_eq!(r.first().map(String::as_str), Some("notosanscjk-regular"));
        assert_eq!(r.get(1).map(String::as_str), Some("notosanscjk-bold"));
        assert_eq!(r.get(2).map(String::as_str), Some("wqy-zenhei"));
        assert_eq!(r.last().map(String::as_str), Some("zapfino"));
        assert_eq!(r.len(), stems.len());
    }

    #[test]
    fn missing_glyph_without_fallback_draws_a_box() {
        // Private-use code points never take a fallback font: the stroke font's box, no panic.
        let sh = crate::shape_stroke("A\u{E000}", 1.0, 1.0, 0.0);
        let sh2 = crate::shape_stroke("A\u{E000}B", 1.0, 1.0, 0.0);
        assert!(sh.glyphs.is_empty() && sh2.glyphs.is_empty());
        let boxed = sh.strokes.iter().any(|s| s.len() == 5 && s.first() == s.last() && s.iter().any(|p| (p.y - 1.0).abs() < 1e-9));
        assert!(boxed, "missing-glyph box");
        assert!((crate::line_width("A\u{E000}B", 1.0, 1.0) - sh2.width).abs() < 1e-9);
    }

    #[test]
    fn hostile_collections_never_panic() {
        // A TTC header claiming many faces with bogus or truncated offsets.
        let mut ttc = b"ttcf\x00\x01\x00\x00\x7f\xff\xff\xff".to_vec();
        ttc.extend_from_slice(&[0xff; 16]);
        for bytes in [ttc.clone(), ttc[..10].to_vec(), b"ttcf".to_vec(), Vec::new()] {
            let arc = std::sync::Arc::new(bytes);
            assert!(crate::ttf::faces(&arc).is_empty());
            assert!(crate::ttf::Face::new(arc.clone(), 3).is_none());
            assert!(!crate::ttf::Face { bytes: arc, index: u32::MAX }.has_glyph('a'));
        }
        crate::ttf::register("kition-cad-hostile-test.ttc", ttc);
        assert!(crate::ttf::find("kition-cad-hostile-test.ttc").is_none());
        let _ = crate::ttf::fallback_for('\u{4E2D}');
    }

    #[test]
    fn font_alt_that_is_not_installed_keeps_the_stroke_font() {
        crate::ttf::set_fallback_fonts(" no-such-font-130 ; . ,other-missing ");
        assert_eq!(crate::ttf::fallback_fonts(), "no-such-font-130, other-missing");
        crate::ttf::set_fallback_fonts("");
        crate::ttf::set_font_alt("no-such-font-130");
        assert_eq!(crate::ttf::font_alt(), "no-such-font-130");
        assert!(!crate::TextFont::resolve("romans.shx").is_outline());
        crate::ttf::set_font_alt(".");
        assert_eq!(crate::ttf::font_alt(), "");
    }

    #[test]
    fn cjk_falls_back_to_the_kits_font() {
        crate::package::fonts_from_package();
        assert!(crate::ttf::fallback_for('\u{4E2D}').is_none(), "asked for, not there yet");
        assert_eq!(
            crate::package::add("droid-sans-fallback/DroidSansFallbackFull.ttf", font_file("droid-sans-fallback/DroidSansFallbackFull.ttf")),
            1
        );
        let sh = crate::shape_stroke("AB\u{4E2D}\u{6587}", 1.0, 1.0, 0.0);
        assert_eq!(sh.glyphs.len(), 2, "two fallback glyphs");
        assert!(!sh.strokes.iter().any(|s| s.len() == 5 && s.first() == s.last()), "no missing-glyph boxes");
        let maxy = sh.glyphs.iter().flatten().flatten().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!(maxy > 0.8 && maxy < 1.8, "sized like TrueType text (cap height = text height), got {maxy}");
        assert!((crate::line_width("AB\u{4E2D}\u{6587}", 1.0, 1.0) - sh.width).abs() < 1e-9);
    }
}
