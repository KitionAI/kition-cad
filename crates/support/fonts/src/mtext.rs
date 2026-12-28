//! MTEXT: inline-format parsing, word wrap and attachment.

use std::ops::Range;

use kition_cad_geom::{Bounds2, Vec2};

use crate::{Shaped, TextFont, shape_line, text_advance, text_width};

/// Strip MTEXT formatting codes to plain text with `\n` paragraph breaks (`\P`, `\N`, and the `\X`
/// that breaks a dimension's text at its line). Stacked fractions `\S1/2;` become `1/2`; `\~` is a
/// space; braces are dropped.
pub fn plain_mtext(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    each_shown(s, true, |c, _, _| out.push(c));
    out
}

/// Calls `f` for every character MTEXT `contents` show: the character, the bytes of `contents` that
/// write it, and the bytes of the stack (`\S…;`) it is in. Formatting codes, their arguments and
/// braces show nothing.
fn each_shown(contents: &str, multiline: bool, mut f: impl FnMut(char, Range<usize>, Option<&Range<usize>>)) {
    let chars: Vec<(usize, char)> = contents.char_indices().collect();
    let char_at = |i: usize| chars.get(i).map(|c| c.1);
    let byte = |i: usize| chars.get(i).map_or(contents.len(), |c| c.0);
    let mut after_digit = false;
    let control = |i| crate::percent_code(contents.get(byte(i)..)?);
    let mut i = 0;
    while let Some(c) = char_at(i) {
        let start = i;
        let shown = match (c, char_at(i + 1).unwrap_or(' ')) {
            ('%', '%') => {
                let (len, symbol) = control(i).unwrap_or((1, Some('%')));
                i += len;
                symbol
            }
            _ if !multiline => {
                i += 1;
                Some(c)
            }
            ('\\', code) => {
                i += 2;
                match code {
                    'P' | 'N' | 'X' => Some('\n'),
                    '~' => Some(' '),
                    '\\' | '{' | '}' => Some(code),
                    'S' => {
                        // \Snum^den; \Snum/den; \Snum#den; a backslash makes the next character part of the text.
                        let mut stack: Vec<(char, Range<usize>)> = Vec::new();
                        while let Some(ch) = char_at(i).filter(|ch| *ch != ';') {
                            let from = i;
                            i += 1;
                            let read = match ch {
                                '%' => {
                                    let (len, symbol) = control(from).unwrap_or((1, Some('%')));
                                    i = from + len;
                                    symbol
                                }
                                '\\' => {
                                    i += 1;
                                    char_at(from + 1)
                                }
                                '^' | '#' => Some('/'),
                                ch => Some(ch),
                            };
                            stack.extend(read.map(|ch| (ch, byte(from)..byte(i))));
                        }
                        i += 1;
                        // "6\S1/2;" reads as "6 1/2".
                        if after_digit && stack.first().is_some_and(|(ch, _)| ch.is_ascii_digit()) {
                            f(' ', byte(start)..byte(start), None);
                        }
                        while stack.last().is_some_and(|(ch, _)| *ch == '/') {
                            stack.pop();
                        }
                        let whole = byte(start)..byte(i);
                        for (ch, at) in stack {
                            after_digit = ch.is_ascii_digit();
                            f(ch, at, Some(&whole));
                        }
                        None
                    }
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => None,
                    // Codes with an argument terminated by ';' (\f, \F, \H, \W, \Q, \T, \A, \C, \c, \p).
                    _ => {
                        while char_at(i).is_some_and(|ch| ch != ';') {
                            i += 1;
                        }
                        i += 1;
                        None
                    }
                }
            }
            ('{' | '}' | '\r', _) => {
                i += 1;
                None
            }
            (c, _) => {
                i += 1;
                Some(c)
            }
        };
        if let Some(c) = shown {
            after_digit = c.is_ascii_digit();
            f(c, byte(start)..byte(i), None);
        }
    }
}

/// Plain text as MTEXT contents: a backslash and a brace are escaped, so that neither is read as
/// a formatting code, and a line end (`\n`, `\r\n` or `\r`) is `\P`.
pub fn mtext_from_plain(text: &str) -> String {
    line_ends(text).replace('%', "%%%").replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}").replace('\n', "\\P")
}

/// `text` with every line end (`\r\n` or `\r`) as `\n`.
fn line_ends(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// MTEXT `contents` with plain text `with` in place of each of `found`, byte ranges of their
/// [`plain_mtext`] in order. The formatting codes stay, also those inside a range; a stack all of
/// which is replaced stays one only for a text with a `/`.
pub fn replace_mtext(contents: &str, found: &[Range<usize>], with: &str) -> String {
    replace_shown(contents, found, with, true)
}

/// Replace ranges of a single line's visible text, keeping its decoration switches.
pub fn replace_text(contents: &str, found: &[Range<usize>], with: &str) -> String {
    replace_shown(contents, found, with, false)
}

fn replace_shown(contents: &str, found: &[Range<usize>], with: &str, multiline: bool) -> String {
    if found.is_empty() {
        return contents.to_owned();
    }
    // An edit can bring two literal percent signs together or add a digit to a short code.
    // Give those characters their full escapes before joining the pieces.
    let mut fixed = String::new();
    let mut copied = 0;
    if contents.contains('%') {
        each_shown(contents, multiline, |c, source, _| {
            let raw = contents.get(source.clone()).unwrap_or_default();
            if raw == "%" || (raw.starts_with("%%") && raw.len() < 5 && raw.as_bytes().get(2).is_some_and(u8::is_ascii_digit)) {
                fixed.push_str(contents.get(copied..source.start).unwrap_or_default());
                if raw == "%" {
                    fixed.push_str("%%%");
                } else {
                    fixed.push_str(&format!("%%{:03}", u32::from(c)));
                }
                copied = source.end;
            }
        });
    }
    let contents = if copied == 0 {
        contents
    } else {
        fixed.push_str(contents.get(copied..).unwrap_or_default());
        &fixed
    };
    let mut shown: Vec<(usize, Range<usize>, Option<Range<usize>>)> = Vec::new();
    let mut at = 0;
    each_shown(contents, multiline, |c, source, stack| {
        shown.push((at, source, stack.cloned()));
        at += c.len_utf8();
    });
    let mut out = String::with_capacity(contents.len());
    let mut kept = 0;
    for range in found {
        let first = shown.partition_point(|(at, ..)| *at < range.start);
        let end = shown.partition_point(|(at, ..)| *at < range.end);
        let stack_at = |i: Option<usize>| i.and_then(|i| shown.get(i)).and_then(|(_, _, stack)| stack.as_ref());
        let (before, after) = (stack_at(first.checked_sub(1)), stack_at(Some(end)));
        let parted = |stack: &Range<usize>| Some(stack) == before || Some(stack) == after;
        // The stack the text is written into.
        let mut into = None;
        let mut written = false;
        for (_, source, stack) in shown.get(first..end).unwrap_or_default() {
            let stack = stack.as_ref();
            if !written {
                into = stack.filter(|stack| parted(stack) || with.contains('/'));
            }
            // Any other stack that is replaced whole goes with its code.
            let cut = stack.filter(|stack| !parted(stack) && Some(*stack) != into).unwrap_or(source);
            if cut.start < kept {
                continue;
            }
            out.push_str(contents.get(kept..cut.start).unwrap_or_default());
            if !written {
                let new = if !multiline {
                    with.replace('%', "%%%")
                } else if into.is_some() {
                    in_stack(with)
                } else {
                    mtext_from_plain(with)
                };
                out.push_str(&new);
                written = true;
            }
            kept = cut.end;
        }
    }
    out.push_str(contents.get(kept..).unwrap_or_default());
    out
}

/// MTEXT `contents` that show the plain `text`: the part that differs from what they show is
/// replaced ([`replace_mtext`]), so the text that stays keeps its formatting codes.
pub fn set_mtext(contents: &str, text: &str) -> String {
    let text = line_ends(text);
    let old = plain_mtext(contents);
    if old == text {
        return contents.to_string();
    }
    let same = |a: (char, char)| a.0 == a.1;
    let start: usize = old.chars().zip(text.chars()).take_while(|c| same(*c)).map(|(c, _)| c.len_utf8()).sum();
    let (old_rest, new_rest) = (old.get(start..).unwrap_or_default(), text.get(start..).unwrap_or_default());
    let tail: usize = old_rest.chars().rev().zip(new_rest.chars().rev()).take_while(|c| same(*c)).map(|(c, _)| c.len_utf8()).sum();
    let mut range = start..old.len() - tail;
    if range.is_empty() {
        // Text put in goes with the character before it, else with the one after it.
        match old.get(..start).unwrap_or_default().chars().next_back() {
            Some(c) => range.start -= c.len_utf8(),
            None => range.end += old.chars().next().map_or(0, char::len_utf8),
        }
    }
    let with = text.get(range.start..text.len() - (old.len() - range.end)).unwrap_or_default();
    let new = replace_mtext(contents, &[range], with);
    if plain_mtext(&new) == text { new } else { mtext_from_plain(&text) }
}

/// Plain text inside a stack, where `/` parts top and bottom and `;` ends it.
fn in_stack(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.replace('%', "%%%").chars().filter(|c| *c != '\r') {
        if matches!(c, '\\' | ';' | '^' | '#') {
            out.push('\\');
        }
        out.push(if c == '\n' { ' ' } else { c });
    }
    out
}

/// MTEXT contents with each paragraph break `\P` as a new line, the other codes and escapes as
/// they are: in `\\P` the backslash is escaped and `P` is a letter.
pub fn mtext_lines(contents: &str) -> String {
    contents.split("\\\\").map(|part| part.replace("\\P", "\n")).collect::<Vec<_>>().join("\\\\")
}

/// A colour set inline with `\C` (ACI) or `\c` (24-bit RGB as 0xRRGGBB).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MTextColor {
    Aci(u16),
    Rgb(u32),
}

/// MTEXT layout parameters.
#[derive(Clone, Debug)]
pub struct MTextParams {
    pub insert: Vec2,
    pub height: f64,
    /// Column (reference rectangle) width; 0 = no wrapping.
    pub width: f64,
    /// 1..=9: TL TC TR ML MC MR BL BC BR.
    pub attach: u8,
    pub rotation: f64,
    pub line_spacing: f64,
    /// Base font (the text style's), switched inline by `\f` / `\F`.
    pub font: TextFont,
    pub width_factor: f64,
    pub oblique: f64,
}

impl MTextParams {
    pub fn new(insert: Vec2, height: f64) -> Self {
        MTextParams {
            insert,
            height,
            width: 0.0,
            attach: 1,
            rotation: 0.0,
            line_spacing: 1.0,
            font: TextFont::Stroke,
            width_factor: 1.0,
            oblique: 0.0,
        }
    }
}

/// Geometry of one colour run (`color` = None: the entity's colour).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MTextPiece {
    pub color: Option<MTextColor>,
    pub shaped: Shaped,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MTextLayout {
    /// Every stroke and glyph outline as polylines, in world coordinates.
    pub strokes: Vec<Vec<Vec2>>,
    /// Geometry by colour run (strokes plus fillable glyph outlines).
    pub pieces: Vec<MTextPiece>,
    pub bounds: Bounds2,
    /// Plain text of each laid-out line.
    pub lines: Vec<String>,
}

/// Inline character format.
#[derive(Clone, Debug)]
struct Fmt {
    font: TextFont,
    height: f64,
    color: Option<MTextColor>,
    under: bool,
    over: bool,
    wf: f64,
    oblique: f64,
}

/// One shaped unit of a word.
#[derive(Clone, Debug)]
enum Seg {
    Text(String),
    /// Stacked text: top, bottom, separator (`/` bar, `#` diagonal, `^` tolerance).
    Stack(String, String, char),
}

#[derive(Clone, Debug)]
enum Atom {
    Word(Vec<(Seg, usize)>),
    Space(usize),
    Para(usize),
}

/// Upper bound on parsed atoms (hostile contents).
const MAX_ATOMS: usize = 200_000;
/// Scale of stacked text relative to the surrounding text.
const STACK_SCALE: f64 = 0.7;

fn arg(chars: &[char], from: usize) -> (String, usize) {
    let mut j = from;
    let mut a = String::new();
    while let Some(&ch) = chars.get(j) {
        if ch == ';' {
            return (a, j + 1);
        }
        a.push(ch);
        j += 1;
    }
    (a, j)
}

fn num(a: &str) -> Option<f64> {
    a.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `\fArial|b1|i0|c0|p34;` → the name, bold, italic.
fn switched_to(a: &str) -> Option<(&str, bool, bool)> {
    let mut parts = a.split('|');
    let name = parts.next().unwrap_or("").trim();
    if name.is_empty() {
        return None;
    }
    let (mut bold, mut italic) = (false, false);
    for p in parts {
        match p {
            "b1" => bold = true,
            "i1" => italic = true,
            _ => {}
        }
    }
    Some((name, bold, italic))
}

/// The fonts MTEXT `contents` switches to (`\f`), each as [`crate::names::named`] reads a name:
/// `Arial`, `Arial Bold Italic`.
pub fn mtext_fonts(contents: &str) -> Vec<String> {
    let chars: Vec<char> = if contents.contains("\\f") || contents.contains("\\F") { contents.chars().collect() } else { Vec::new() };
    let mut found = Vec::new();
    let mut i = 0;
    while let Some(c) = chars.get(i) {
        match (c, chars.get(i + 1)) {
            ('\\', Some('f' | 'F')) => {
                let (a, next) = arg(&chars, i + 2);
                if let Some((name, bold, italic)) = switched_to(&a) {
                    let style = [bold.then_some(" Bold"), italic.then_some(" Italic")].into_iter().flatten().collect::<String>();
                    found.push(format!("{name}{style}"));
                }
                i = next.max(i + 2);
            }
            // An escaped backslash starts no code.
            ('\\', Some(_)) => i += 2,
            _ => i += 1,
        }
    }
    found
}

/// The font of a switch, trying a bold/italic face first.
fn font_switch(a: &str) -> Option<TextFont> {
    let (name, bold, italic) = switched_to(a)?;
    let style = match (bold, italic) {
        (true, true) => Some("bold italic"),
        (true, false) => Some("bold"),
        (false, true) => Some("italic"),
        _ => None,
    };
    if let Some(st) = style {
        for cand in [format!("{name} {st}"), format!("{name}-{}", st.replace(' ', "")), format!("{name}{}", if bold { "bd" } else { "i" })] {
            if let Some(f) = crate::ttf::find(&cand) {
                return Some(TextFont::Outline(f));
            }
        }
    }
    Some(TextFont::resolve(name))
}

/// Parse MTEXT contents into words, spaces and paragraph breaks with their formats.
fn parse(contents: &str, base: Fmt) -> (Vec<Atom>, Vec<Fmt>) {
    let chars: Vec<char> = contents.chars().collect();
    let mut fmts = vec![base];
    let mut cur = 0usize;
    let mut stack: Vec<usize> = Vec::new();
    let mut atoms: Vec<Atom> = Vec::new();
    let mut word: Vec<(Seg, usize)> = Vec::new();
    let push_char = |word: &mut Vec<(Seg, usize)>, c: char, f: usize| {
        if let Some((Seg::Text(t), wf)) = word.last_mut()
            && *wf == f
        {
            t.push(c);
            return;
        }
        word.push((Seg::Text(c.to_string()), f));
    };
    let end_word = |atoms: &mut Vec<Atom>, word: &mut Vec<(Seg, usize)>| {
        if !word.is_empty() {
            atoms.push(Atom::Word(std::mem::take(word)));
        }
    };
    // Derive a new format from the current one.
    let derive = |fmts: &mut Vec<Fmt>, cur: &mut usize, f: &dyn Fn(&mut Fmt)| {
        let mut n = fmts.get(*cur).cloned().unwrap_or(Fmt {
            font: TextFont::Stroke,
            height: 1.0,
            color: None,
            under: false,
            over: false,
            wf: 1.0,
            oblique: 0.0,
        });
        f(&mut n);
        if fmts.len() < 100_000 {
            fmts.push(n);
            *cur = fmts.len() - 1;
        }
    };
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if atoms.len() > MAX_ATOMS {
            break;
        }
        match c {
            '\\' => {
                let code = chars.get(i + 1).copied().unwrap_or(' ');
                i += 2;
                match code {
                    // `\X` breaks a dimension's text at its line.
                    'P' | 'N' | 'X' => {
                        end_word(&mut atoms, &mut word);
                        atoms.push(Atom::Para(cur));
                    }
                    '~' => push_char(&mut word, '\u{a0}', cur),
                    '\\' | '{' | '}' => push_char(&mut word, code, cur),
                    'L' => derive(&mut fmts, &mut cur, &|f| f.under = true),
                    'l' => derive(&mut fmts, &mut cur, &|f| f.under = false),
                    'O' => derive(&mut fmts, &mut cur, &|f| f.over = true),
                    'o' => derive(&mut fmts, &mut cur, &|f| f.over = false),
                    'K' | 'k' => {}
                    'S' => {
                        let mut j = i;
                        let (mut top, mut bottom, mut sep) = (String::new(), String::new(), None);
                        while let Some(&ch) = chars.get(j) {
                            if ch == ';' {
                                break;
                            }
                            if ch == '\\' {
                                if let Some(&n) = chars.get(j + 1) {
                                    if sep.is_none() { top.push(n) } else { bottom.push(n) }
                                }
                                j += 2;
                                continue;
                            }
                            if sep.is_none() && matches!(ch, '/' | '#' | '^') {
                                sep = Some(ch);
                            } else if sep.is_none() {
                                top.push(ch);
                            } else {
                                bottom.push(ch);
                            }
                            j += 1;
                        }
                        i = j + 1;
                        word.push((Seg::Stack(top, bottom, sep.unwrap_or('/')), cur));
                    }
                    'f' | 'F' => {
                        let (a, n) = arg(&chars, i);
                        i = n;
                        if let Some(font) = font_switch(&a) {
                            derive(&mut fmts, &mut cur, &|f| f.font = font.clone());
                        }
                    }
                    'H' => {
                        let (a, n) = arg(&chars, i);
                        i = n;
                        let (rel, v) = match a.trim().strip_suffix(['x', 'X']) {
                            Some(r) => (true, num(r)),
                            None => (false, num(&a)),
                        };
                        if let Some(v) = v.filter(|v| *v > 0.0 && *v < 1e6) {
                            derive(&mut fmts, &mut cur, &|f| f.height = if rel { f.height * v } else { v });
                        }
                    }
                    'W' => {
                        let (a, n) = arg(&chars, i);
                        i = n;
                        if let Some(v) = num(a.trim_end_matches(['x', 'X'])).filter(|v| *v > 0.01 && *v < 100.0) {
                            derive(&mut fmts, &mut cur, &|f| f.wf = v);
                        }
                    }
                    'Q' => {
                        let (a, n) = arg(&chars, i);
                        i = n;
                        if let Some(v) = num(&a).filter(|v| v.abs() < 85.0) {
                            derive(&mut fmts, &mut cur, &|f| f.oblique = v.to_radians());
                        }
                    }
                    'C' => {
                        let (a, n) = arg(&chars, i);
                        i = n;
                        if let Ok(v) = a.trim().parse::<u16>() {
                            let col = if v == 0 || v >= 256 { None } else { Some(MTextColor::Aci(v)) };
                            derive(&mut fmts, &mut cur, &|f| f.color = col);
                        }
                    }
                    'c' => {
                        let (a, n) = arg(&chars, i);
                        i = n;
                        if let Ok(v) = a.trim().parse::<u32>() {
                            derive(&mut fmts, &mut cur, &|f| f.color = Some(MTextColor::Rgb(v & 0xFF_FFFF)));
                        }
                    }
                    _ => {
                        // \A, \T, \p and unknown codes: argument up to ';'.
                        let (_, n) = arg(&chars, i);
                        i = n;
                    }
                }
            }
            '{' => {
                if stack.len() < 256 {
                    stack.push(cur);
                }
                i += 1;
            }
            '}' => {
                if let Some(f) = stack.pop() {
                    cur = f;
                }
                i += 1;
            }
            '\r' => i += 1,
            '\n' => {
                end_word(&mut atoms, &mut word);
                atoms.push(Atom::Para(cur));
                i += 1;
            }
            ' ' => {
                end_word(&mut atoms, &mut word);
                atoms.push(Atom::Space(cur));
                i += 1;
            }
            _ => {
                push_char(&mut word, c, cur);
                i += 1;
            }
        }
    }
    end_word(&mut atoms, &mut word);
    (atoms, fmts)
}

fn seg_width(seg: &Seg, f: &Fmt) -> f64 {
    match seg {
        Seg::Text(t) => text_width(&f.font, t, f.height, f.wf),
        Seg::Stack(top, bottom, sep) => {
            let hs = f.height * STACK_SCALE;
            let wt = text_width(&f.font, top, hs, f.wf);
            let wb = text_width(&f.font, bottom, hs, f.wf);
            match sep {
                '#' => wt + wb + f.height * 0.5,
                '^' => wt.max(wb),
                _ => wt.max(wb) + f.height * 0.2,
            }
        }
    }
}

/// How far the pen moves after a segment: a text run's width plus its trailing letter gap.
fn seg_advance(seg: &Seg, f: &Fmt) -> f64 {
    match seg {
        Seg::Text(t) => crate::text_advance(&f.font, t, f.height, f.wf),
        Seg::Stack(..) => seg_width(seg, f),
    }
}

/// Shape a segment with its left end at `x` on the baseline.
fn seg_shape(seg: &Seg, f: &Fmt, x: f64) -> Shaped {
    let h = f.height;
    let mut out = Shaped::default();
    let put = |s: &str, size: f64, at: Vec2| {
        if s.is_empty() {
            return Shaped::default();
        }
        let mut sh = shape_line(&f.font, s, size, f.wf, f.oblique);
        sh.map(|p| p + at);
        sh
    };
    let w = seg_width(seg, f);
    match seg {
        Seg::Text(t) => out.extend(put(t, h, Vec2::new(x, 0.0))),
        Seg::Stack(top, bottom, sep) => {
            let hs = h * STACK_SCALE;
            let wt = text_width(&f.font, top, hs, f.wf);
            let wb = text_width(&f.font, bottom, hs, f.wf);
            match sep {
                '#' => {
                    out.extend(put(top, hs, Vec2::new(x, h * 0.4)));
                    let sx = x + wt + h * 0.1;
                    out.extend(put(bottom, hs, Vec2::new(sx + h * 0.4, -h * 0.05)));
                    out.strokes.push(vec![Vec2::new(sx, -h * 0.1), Vec2::new(sx + h * 0.3, h * 1.1)]);
                }
                '^' => {
                    out.extend(put(top, hs, Vec2::new(x, h * 0.55)));
                    out.extend(put(bottom, hs, Vec2::new(x, h * 0.45 - hs)));
                }
                _ => {
                    let bar = h * 0.45;
                    out.extend(put(top, hs, Vec2::new(x + (w - wt) / 2.0, bar + h * 0.12)));
                    out.extend(put(bottom, hs, Vec2::new(x + (w - wb) / 2.0, bar - h * 0.12 - hs)));
                    out.strokes.push(vec![Vec2::new(x, bar), Vec2::new(x + w, bar)]);
                }
            }
        }
    }
    if f.under {
        out.strokes.push(vec![Vec2::new(x, -h * 0.2), Vec2::new(x + w, -h * 0.2)]);
    }
    if f.over {
        out.strokes.push(vec![Vec2::new(x, h * 1.2), Vec2::new(x + w, h * 1.2)]);
    }
    out
}

fn seg_plain(seg: &Seg) -> String {
    match seg {
        Seg::Text(t) => crate::plain_text(t).replace('\u{a0}', " "),
        Seg::Stack(a, b, _) => format!("{}/{}", crate::plain_text(a), crate::plain_text(b)),
    }
}

#[derive(Default)]
struct Line {
    items: Vec<(Seg, usize, f64)>,
    /// Where the next piece starts.
    pen: f64,
    /// The inked width: the pen before the last piece plus that piece's width.
    width: f64,
    max_h: f64,
    text: String,
}

/// Lay out MTEXT with the stroke font. `attach` 1..=9 (TL, TC, TR, ML, MC, MR, BL, BC, BR).
pub fn layout_mtext(contents: &str, insert: Vec2, height: f64, width: f64, attach: u8, rotation: f64, line_spacing: f64) -> MTextLayout {
    layout_mtext_with(contents, &MTextParams { insert, height, width, attach, rotation, line_spacing, ..MTextParams::new(insert, height) })
}

/// Lay out MTEXT: inline formatting runs, stacked fractions, paragraphs, word wrap to the
/// column width and the attachment point.
pub fn layout_mtext_with(contents: &str, p: &MTextParams) -> MTextLayout {
    let h = if p.height > 0.0 && p.height.is_finite() { p.height } else { 1.0 };
    let wf = if p.width_factor.is_finite() && p.width_factor > 0.0 { p.width_factor } else { 1.0 };
    let width = if p.width.is_finite() && p.width > 0.0 { p.width } else { 0.0 };
    let rotation = if p.rotation.is_finite() { p.rotation } else { 0.0 };
    let base = Fmt { font: p.font.clone(), height: h, color: None, under: false, over: false, wf, oblique: p.oblique };
    let (atoms, fmts) = parse(contents, base.clone());
    let fmt = |i: usize| fmts.get(i).unwrap_or(&base);
    let mut lines: Vec<Line> = Vec::new();
    let mut line = Line::default();
    // Spaces since the last word, each in its own format; every one keeps its width (a
    // paragraph may start with spaces), but spaces where a line wraps are dropped.
    let mut spaces: Vec<usize> = Vec::new();
    let mut wrapped = false;
    let mut last_fmt = 0usize;
    let finish = |lines: &mut Vec<Line>, line: &mut Line, f: &Fmt| {
        if line.items.is_empty() {
            line.max_h = f.height;
        }
        lines.push(std::mem::take(line));
    };
    for a in &atoms {
        match a {
            Atom::Space(f) => {
                if !(wrapped && line.items.is_empty()) {
                    spaces.push(*f);
                }
                last_fmt = *f;
            }
            Atom::Para(f) => {
                spaces.clear();
                wrapped = false;
                finish(&mut lines, &mut line, fmt(*f));
                last_fmt = *f;
            }
            Atom::Word(segs) => {
                // The word's inked width: every piece's advance but the last one's width.
                let ww: f64 = segs.iter().map(|(sg, f)| seg_advance(sg, fmt(*f))).sum::<f64>()
                    - segs.last().map(|(sg, f)| seg_advance(sg, fmt(*f)) - seg_width(sg, fmt(*f))).unwrap_or(0.0);
                let sw: f64 = spaces.iter().map(|f| text_advance(&fmt(*f).font, " ", fmt(*f).height, fmt(*f).wf)).sum();
                if width > 0.0 && !line.items.is_empty() && line.pen + sw + ww > width + 1e-9 {
                    finish(&mut lines, &mut line, fmt(last_fmt));
                    wrapped = true;
                } else {
                    line.pen += sw;
                    line.text.extend(spaces.iter().map(|_| ' '));
                }
                spaces.clear();
                for (sg, f) in segs {
                    line.max_h = line.max_h.max(fmt(*f).height);
                    line.text.push_str(&seg_plain(sg));
                    line.items.push((sg.clone(), *f, line.pen));
                    line.width = line.pen + seg_width(sg, fmt(*f));
                    line.pen += seg_advance(sg, fmt(*f));
                    last_fmt = *f;
                }
            }
        }
    }
    finish(&mut lines, &mut line, fmt(last_fmt));
    let ls = if p.line_spacing > 0.0 && p.line_spacing.is_finite() { p.line_spacing } else { 1.0 };
    // Baselines below the top of the first line.
    let mut baselines = Vec::with_capacity(lines.len());
    let mut y = 0.0;
    for (i, l) in lines.iter().enumerate() {
        let lh = if l.max_h > 0.0 { l.max_h } else { h };
        y -= if i == 0 { lh } else { lh * 5.0 / 3.0 * ls };
        baselines.push(y);
    }
    let block_h = -y;
    let block_w = if width > 0.0 { width } else { lines.iter().map(|l| l.width).fold(0.0, f64::max) };
    let col = (p.attach.clamp(1, 9) - 1) % 3;
    let row = (p.attach.clamp(1, 9) - 1) / 3;
    let top = match row {
        0 => 0.0,
        1 => block_h / 2.0,
        _ => block_h,
    };
    let insert = p.insert;
    let xf = |q: Vec2| insert + q.rotate(rotation);
    let mut out = MTextLayout { lines: lines.iter().map(|l| l.text.clone()).collect(), ..Default::default() };
    for (l, base_y) in lines.iter().zip(baselines) {
        let x0 = match col {
            0 => 0.0,
            1 => -l.width / 2.0,
            _ => -l.width,
        };
        for (sg, f, x) in &l.items {
            let fm = fmt(*f);
            let mut sh = seg_shape(sg, fm, *x);
            let off = Vec2::new(x0, top + base_y);
            sh.map(|q| xf(q + off));
            match out.pieces.last_mut() {
                Some(pc) if pc.color == fm.color => pc.shaped.extend(sh),
                _ => out.pieces.push(MTextPiece { color: fm.color, shaped: sh }),
            }
        }
    }
    for pc in &out.pieces {
        out.strokes.extend(pc.shaped.outlines());
    }
    let x0 = match col {
        0 => 0.0,
        1 => -block_w / 2.0,
        _ => -block_w,
    };
    out.bounds = Bounds2::from_points(
        [Vec2::new(x0, top), Vec2::new(x0 + block_w, top), Vec2::new(x0 + block_w, top - block_h), Vec2::new(x0, top - block_h)].map(xf),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_formatting() {
        assert_eq!(plain_mtext("{\\fArial|b1;Bold}\\Pline 2"), "Bold\nline 2");
        assert_eq!(plain_mtext("1\\S1/2;\""), "1 1/2\"");
        assert_eq!(plain_mtext("a\\~b\\\\c"), "a b\\c");
        assert_eq!(plain_mtext("\\H2.5x;Big"), "Big");
        assert_eq!(plain_mtext("unterminated \\H2"), "unterminated ");
    }

    #[test]
    fn a_dimensions_line_break_is_a_new_line() {
        assert_eq!(plain_mtext("10\\X[0.39]"), "10\n[0.39]");
        assert_eq!(lay("10\\X[0.39]", 0.0).lines, ["10", "[0.39]"]);
    }

    #[test]
    fn literal_percent_codes() {
        let text = "%%d %%P %%c %%uHi%%U %%o %%065 %%% %%%%";
        let stored = mtext_from_plain(text);
        assert_eq!(crate::decode_controls(&stored).into_iter().map(|(c, _, _)| c).collect::<String>(), text);
        assert_eq!(plain_mtext(&stored), text);
        assert_eq!(lay(&stored, 0.0).lines, [text]);
        assert_eq!(plain_mtext("%%u45%%d%%u %%065"), "45° A");
        assert_eq!(replaced("%%u45%%d%%u", "°", "X"), "%%u45X%%u");
        assert_eq!(plain_mtext(&replaced("A %%c", "A", "%%d")), "%%d ⌀");
        assert_eq!(replaced("{\\C1;%x%d}", "x", ""), "{\\C1;%%%%%%d}");
        assert_eq!(plain_mtext(&replaced("%%65x2", "x", "")), "A2");
        assert_eq!(crate::plain_text(&replace_text("xxd", &[0..1, 1..2], "%")), "%%d");
    }

    #[test]
    fn plain_text_comes_back_from_its_contents() {
        for text in ["C:\\Parts {A}", "\\~", "\\P", "\\\\P\\", "{}", "6\\S1/2;", "a\n\nb", ""] {
            assert_eq!(plain_mtext(&mtext_from_plain(text)), text);
        }
        assert_eq!(mtext_from_plain("A\r\nB\rC\nD"), "A\\PB\\PC\\PD");
    }

    /// Replaces every `find` in what `contents` show.
    fn replaced(contents: &str, find: &str, with: &str) -> String {
        let found: Vec<_> = plain_mtext(contents).match_indices(find).map(|(at, t)| at..at + t.len()).collect();
        replace_mtext(contents, &found, with)
    }

    #[test]
    fn a_replacement_writes_what_shows_and_keeps_the_formatting() {
        assert_eq!(replaced("C:\\\\Parts\\\\A", "\\", "/"), "C:/Parts/A");
        assert_eq!(replaced("a/b", "/", "\\{x}\n"), "a\\\\\\{x\\}\\Pb");
        assert_eq!(replaced("one\\Ptwo", "one\ntwo", "both"), "both");
        // The codes of a run stay, in and around the text replaced, and nothing in them is text.
        assert_eq!(replaced("{\\C1;Ti}tle of \\fTitle|b1;Title", "Title", "Name"), "{\\C1;Name} of \\fTitle|b1;Name");
        assert_eq!(replaced("\\C1;1", "1", "2"), "\\C1;2");
        assert_eq!(replaced("äöü\\~ß", "ü ß", "é"), "äöé");
        assert_eq!(replaced("abc", "x", "y"), "abc");
    }

    #[test]
    fn new_text_keeps_the_formatting_of_what_stays() {
        let formatted = "{\\fArial|b1;Title}\\PC:\\\\Parts";
        assert_eq!(set_mtext(formatted, "Title\nC:\\Parts"), formatted);
        assert_eq!(set_mtext(formatted, "Heading\nC:\\Parts"), "{\\fArial|b1;Heading}\\PC:\\\\Parts");
        assert_eq!(set_mtext(formatted, "Title\r\nC:\\Old\\Parts"), "{\\fArial|b1;Title}\\PC:\\\\Old\\\\Parts");
        assert_eq!(set_mtext("{\\C1;Title}", "C:\\Parts"), "{\\C1;C:\\\\Parts}");
        // Text put in at the start, in the middle and at the end, and all of it taken out.
        assert_eq!(set_mtext("{\\C1;bd}", "abd"), "{\\C1;abd}");
        assert_eq!(set_mtext("{\\C1;bd}", "bcd"), "{\\C1;bcd}");
        assert_eq!(set_mtext("{\\C1;bd}", "bd{e}"), "{\\C1;bd\\{e\\}}");
        assert_eq!(set_mtext("{\\C1;bd}", ""), "{\\C1;}");
        assert_eq!(set_mtext("", "a\\b"), "a\\\\b");
        // Whatever the contents, they show the text given.
        for contents in [formatted, "6\\S1/2;\"", "\\S1/2;\\S3/4;", "\\~", "{\\C1;}", "\\H2", "\\", "é\\~é"] {
            for text in ["", "6", "6 3/4\"", "x\ny", "\\P{}", "1/2 3/4", " ", "é é", "a#b^c;"] {
                assert_eq!(plain_mtext(&set_mtext(contents, text)), text, "{contents:?}");
            }
        }
    }

    #[test]
    fn a_stack_is_replaced_in_part_or_whole() {
        assert_eq!(replaced("6\\S1/2;\"", "1/2", "3/4"), "6\\S3/4;\"");
        assert_eq!(replaced("6\\S1/2;\"", "2", "16"), "6\\S1/16;\"");
        assert_eq!(replaced("\\S1/1;", "1", "a;b"), "\\Sa\\;b/a\\;b;");
        assert_eq!(plain_mtext("\\Sa\\;b/a\\;b;"), "a;b/a;b");
        assert_eq!(replaced("6\\S1/2;\"", "6 1/2", "7"), "7\"");
        assert_eq!(replaced("\\S1/2; in", "1/2", "half"), "half in");
        assert_eq!(replaced("\\S1/2;\\S3/4;", "2 3", "x"), "\\S1/x;\\S/4;");
    }

    #[test]
    fn wraps_to_width() {
        let l = layout_mtext("the quick brown fox jumps over the lazy dog", Vec2::ZERO, 1.0, 8.0, 1, 0.0, 1.0);
        assert!(l.lines.len() > 2);
        assert!(l.bounds.max.y.abs() < 1e-9);
        assert!((l.bounds.width() - 8.0).abs() < 1e-9);
    }

    #[test]
    fn middle_centre_attach() {
        let l = layout_mtext("AB", Vec2::new(5.0, 5.0), 1.0, 0.0, 5, 0.0, 1.0);
        let c = l.bounds.center();
        assert!((c.x - 5.0).abs() < 1e-9 && (c.y - 5.0).abs() < 1e-9);
    }

    fn lay(s: &str, width: f64) -> MTextLayout {
        layout_mtext(s, Vec2::ZERO, 1.0, width, 1, 0.0, 1.0)
    }

    #[test]
    fn paragraphs_make_lines() {
        let l = lay("one\\Ptwo\\P\\Pfour", 0.0);
        assert_eq!(l.lines, vec!["one", "two", "", "four"]);
        // Four lines: cap height plus three pitches of 5/3.
        assert!((l.bounds.height() - (1.0 + 3.0 * 5.0 / 3.0)).abs() < 1e-9);
    }

    #[test]
    fn absolute_and_relative_height() {
        let small = lay("AB", 0.0).bounds.width();
        let abs = lay("\\H2;AB", 0.0);
        assert!((abs.bounds.width() - 2.0 * small).abs() < 1e-6);
        assert!((abs.bounds.height() - 2.0).abs() < 1e-9);
        // The tall run keeps its own letter gap before the next run.
        let rel = lay("{\\H3x;AB}AB", 0.0);
        let gap = crate::text_advance(&TextFont::Stroke, "AB", 1.0, 1.0) - small;
        assert!((rel.bounds.width() - (4.0 * small + 3.0 * gap)).abs() < 1e-6, "{}", rel.bounds.width());
        assert!((rel.bounds.height() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn colour_runs() {
        let l = lay("A{\\C1;B}C", 0.0);
        let cols: Vec<Option<MTextColor>> = l.pieces.iter().map(|p| p.color).collect();
        assert_eq!(cols, vec![None, Some(MTextColor::Aci(1)), None]);
        let l = lay("\\c16711680;R", 0.0);
        assert_eq!(l.pieces.first().map(|p| p.color), Some(Some(MTextColor::Rgb(0xFF0000))));
    }

    #[test]
    fn underline_and_overline() {
        let plain = lay("AB", 0.0).strokes.len();
        let u = lay("\\LAB\\l", 0.0);
        assert_eq!(u.strokes.len(), plain + 1);
        // Top-left attachment: the first baseline is one text height below the insert.
        assert!(u.strokes.iter().any(|s| s.len() == 2 && s.iter().all(|p| (p.y + 1.2).abs() < 1e-9)));
        let o = lay("\\OAB\\o", 0.0);
        assert!(o.strokes.iter().any(|s| s.len() == 2 && s.iter().all(|p| (p.y - 0.2).abs() < 1e-9)));
    }

    #[test]
    fn stacked_fraction_is_small_over_large() {
        let l = lay("\\S1/2;", 0.0);
        assert_eq!(l.lines, vec!["1/2"]);
        // A horizontal bar plus numerator above it and denominator below.
        let bar = l.strokes.iter().find(|s| s.len() == 2 && (s[0].y - s[1].y).abs() < 1e-12 && (s[0].y + 0.55).abs() < 1e-9);
        assert!(bar.is_some());
        let ys: Vec<f64> = l.strokes.iter().flatten().map(|p| p.y).collect();
        let max = ys.iter().cloned().fold(f64::MIN, f64::max);
        let min = ys.iter().cloned().fold(f64::MAX, f64::min);
        assert!(max > 0.0 && min < -1.0, "{min}..{max}");
        // Narrower than the two digits side by side at full size.
        assert!(l.bounds.width() < crate::line_width("12", 1.0, 1.0));
    }

    #[test]
    fn wrap_respects_runs_and_width() {
        let l = lay("alpha {\\H2x;beta} gamma delta", 6.0);
        assert!(l.lines.len() >= 2);
        let w: f64 = crate::line_width("alpha", 1.0, 1.0);
        assert!(w < 6.0);
        assert_eq!(l.lines.first().map(String::as_str), Some("alpha"));
    }

    #[test]
    fn font_switch_falls_back_to_stroke() {
        let l = lay("{\\fNoSuchFontAnywhere|b1;AB}", 0.0);
        assert!(!l.strokes.is_empty());
        assert!(l.pieces.iter().all(|p| p.shaped.glyphs.is_empty()));
    }

    /// MTEXT keeps the spaces of "Two words here". A line without formatting is
    /// set exactly like the same single-line text: same width, same glyph positions.
    #[test]
    fn issue_1_spaces_keep_their_width() {
        for s in ["Two words here", "Existing oak, retain", "2X Ø12 THRU", "a  b"] {
            let l = lay(s, 0.0);
            let line = crate::shape_line(&TextFont::Stroke, s, 1.0, 1.0, 0.0);
            assert!((l.bounds.width() - crate::text_width(&TextFont::Stroke, s, 1.0, 1.0)).abs() < 1e-9, "{s}: width {}", l.bounds.width());
            let xs = |strokes: &[Vec<Vec2>]| -> Vec<f64> { strokes.iter().flatten().map(|p| (p.x * 1e6).round() / 1e6).collect() };
            assert_eq!(xs(&l.strokes), xs(&line.outlines()), "{s}: glyphs moved");
        }
    }

    #[test]
    fn hostile_contents_do_not_panic() {
        for s in ["\\", "\\S", "\\S/;", "{{{{", "}}}}", "\\H;", "\\H-1;x", "\\Hx;", "\\C999;a", "\\f;", "\\W0;a", "\\Q90;a", "\\P\\P\\P"] {
            let _ = lay(s, 1.0);
        }
        let long = "word ".repeat(5000);
        assert!(lay(&long, 10.0).lines.len() > 100);
    }
}
