//! Utilities: CAL (expression calculator), FIND and REPLACE (text in the current space), MASSPROP,
//! MEASUREGEOM.

use std::borrow::Cow;
use std::ops::Range;

use kition_cad_doc::{EntityKind, Handle, entity_bounds};
use kition_cad_geom::{Bounds2, Polyline, Vec2};
use serde_json::{Value, json};

use super::*;
use crate::{EngineError, Result, Session, View};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("calculator.open", "QuickCalc", run_cal)
            .menu(&["Tools", "Inquiry", "Quick"])
            .alias(&["quickcalc", "qc"])
            .params("{expr: \"(3+4)*2^2\", vars?: {x: 1}}")
            .enabled(always)
            .noundo()
            .transparent(),
        CommandSpec::new("edit.find", "Find...", run_find)
            .menu(&["Edit", "Find..."])
            .key("Cmd+F")
            .params("{text: string, matchCase?: bool, wholeWord?: bool, backward?: bool} → {count, current, total, matches}")
            .noundo(),
        CommandSpec::new("edit.replace", "Replace...", run_replace)
            .menu(&["Edit", "Replace..."])
            .key("Cmd+Alt+F")
            .params("{text: string, replacement: string, matchCase?: bool, wholeWord?: bool, all?: bool} → {count, current, replaced}"),
        CommandSpec::new("measure.massProperties", "Region/Mass Properties", run_massprop)
            .menu(&["Tools", "Inquiry", "Region/Mass Properties"])
            .params("{ids?}")
            .noundo(),
        CommandSpec::new("measure.geometry", "Measure Geometry", run_measuregeom).params("{mode: distance|radius|angle|area, p1?: [x,y], p2?: [x,y] (distance, angle), vertex?: [x,y] (angle), id?, ids? (radius, area), points?: [[x,y],...] (area)}").noundo(),
        CommandSpec::new("measure.radius", "Radius", run_radius).menu(&["Tools", "Inquiry", "Radius"]).params("{id}").noundo(),
        CommandSpec::new("measure.angle", "Angle", run_angle).menu(&["Tools", "Inquiry", "Angle"]).params("{vertex, p1, p2} | {id1, id2}").noundo(),
    ]
}

// ---------------- CAL ----------------

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    vars: &'a serde_json::Map<String, Value>,
    depth: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn expr(&mut self) -> std::result::Result<f64, String> {
        self.depth += 1;
        if self.depth > 200 {
            return Err("expression too deeply nested".into());
        }
        let mut v = self.term()?;
        while let Some(c) = self.peek() {
            match c {
                b'+' => {
                    self.i += 1;
                    v += self.term()?;
                }
                b'-' => {
                    self.i += 1;
                    v -= self.term()?;
                }
                _ => break,
            }
        }
        self.depth -= 1;
        Ok(v)
    }
    fn term(&mut self) -> std::result::Result<f64, String> {
        let mut v = self.unary()?;
        while let Some(c) = self.peek() {
            match c {
                b'*' => {
                    self.i += 1;
                    v *= self.unary()?;
                }
                b'/' => {
                    self.i += 1;
                    let d = self.unary()?;
                    if d == 0.0 {
                        return Err("division by zero".into());
                    }
                    v /= d;
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn power(&mut self) -> std::result::Result<f64, String> {
        let b = self.atom()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            let e = self.unary()?;
            return Ok(b.powf(e));
        }
        Ok(b)
    }
    fn unary(&mut self) -> std::result::Result<f64, String> {
        match self.peek() {
            Some(b'-') => {
                self.i += 1;
                Ok(-self.unary()?)
            }
            Some(b'+') => {
                self.i += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }
    fn atom(&mut self) -> std::result::Result<f64, String> {
        match self.peek() {
            Some(b'(') => {
                self.i += 1;
                let v = self.expr()?;
                if self.peek() != Some(b')') {
                    return Err("missing )".into());
                }
                self.i += 1;
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let st = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b'e' || *c == b'E') {
                    self.i += 1;
                }
                let t = std::str::from_utf8(self.s.get(st..self.i).unwrap_or(&[])).unwrap_or("");
                t.parse::<f64>().map_err(|_| format!("bad number `{t}`"))
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let st = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                    self.i += 1;
                }
                let name = std::str::from_utf8(self.s.get(st..self.i).unwrap_or(&[])).unwrap_or("").to_ascii_lowercase();
                if self.peek() == Some(b'(') {
                    self.i += 1;
                    let a = self.expr()?;
                    let b = if self.peek() == Some(b',') {
                        self.i += 1;
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    if self.peek() != Some(b')') {
                        return Err("missing )".into());
                    }
                    self.i += 1;
                    return Ok(match (name.as_str(), b) {
                        ("sin", _) => a.to_radians().sin(),
                        ("cos", _) => a.to_radians().cos(),
                        ("tan", _) => a.to_radians().tan(),
                        ("asin", _) => a.asin().to_degrees(),
                        ("acos", _) => a.acos().to_degrees(),
                        ("atan", None) => a.atan().to_degrees(),
                        ("atan", Some(x)) => a.atan2(x).to_degrees(),
                        ("sqrt", _) => a.sqrt(),
                        ("sqr", _) => a * a,
                        ("abs", _) => a.abs(),
                        ("ln", _) => a.ln(),
                        ("log", _) => a.log10(),
                        ("exp", _) => a.exp(),
                        ("round", _) => a.round(),
                        ("trunc", _) => a.trunc(),
                        ("r2d", _) => a.to_degrees(),
                        ("d2r", _) => a.to_radians(),
                        ("min", Some(x)) => a.min(x),
                        ("max", Some(x)) => a.max(x),
                        ("pow", Some(x)) => a.powf(x),
                        _ => return Err(format!("unknown function `{name}`")),
                    });
                }
                match name.as_str() {
                    "pi" => Ok(std::f64::consts::PI),
                    "e" => Ok(std::f64::consts::E),
                    _ => self.vars.get(&name).and_then(Value::as_f64).ok_or_else(|| format!("unknown name `{name}`")),
                }
            }
            _ => Err("expected a number".into()),
        }
    }
}

/// Evaluate an arithmetic expression (degrees for trig, `^` power, functions, pi).
pub fn eval(expr: &str, vars: &serde_json::Map<String, Value>) -> std::result::Result<f64, String> {
    if expr.len() > 10_000 {
        return Err("expression too long".into());
    }
    let mut p = Parser { s: expr.as_bytes(), i: 0, vars, depth: 0 };
    let v = p.expr()?;
    if p.peek().is_some() {
        return Err(format!("unexpected `{}`", expr.get(p.i..).unwrap_or("")));
    }
    if !v.is_finite() {
        return Err("result is not a finite number".into());
    }
    Ok(v)
}

fn run_cal(_s: &mut Session, p: &Value) -> Result<Value> {
    let e = str_param(p, "expr").ok_or_else(|| bad("calculator.open", "`expr` is required"))?;
    let vars = p.get("vars").and_then(Value::as_object).cloned().unwrap_or_default();
    let v = eval(e, &vars).map_err(|m| bad("calculator.open", m))?;
    Ok(json!({ "value": v, "message": format!("{v}") }))
}

// ---------------- FIND ----------------

/// Where `text` holds `find`, as byte ranges in order.
fn found_in(text: &str, find: &str, case: bool, whole: bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if find.is_empty() {
        return found;
    }
    let hay = if case { text.to_string() } else { text.to_lowercase() };
    let needle = if case { find.to_string() } else { find.to_lowercase() };
    // Walk the original letters once, in match order. A match must cover whole letters
    // even when one letter becomes two in lower case.
    let direct = case || text.is_ascii();
    let mut letters = text.char_indices();
    let mut lower = 0;
    let mut original = |offset| {
        if direct {
            return Some(offset);
        }
        while lower < offset {
            let (_, c) = letters.next()?;
            lower += c.to_lowercase().map(char::len_utf8).sum::<usize>();
        }
        (lower == offset).then(|| letters.offset())
    };
    for (pos, matched) in hay.match_indices(&needle) {
        let (Some(start), Some(end)) = (original(pos), original(pos + matched.len())) else { continue };
        let before = text.get(..start).and_then(|s| s.chars().next_back());
        let after = text.get(end..).and_then(|s| s.chars().next());
        if !whole || (!before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)) {
            found.push(start..end);
        }
    }
    found
}

fn replace_in(text: &str, find: &str, rep: &str, case: bool, whole: bool) -> (String, usize) {
    if text.contains('%') || rep.contains('%') {
        let found = found_in(&kition_cad_fonts::plain_text(text), find, case, whole);
        return (kition_cad_fonts::replace_text(text, &found, rep), found.len());
    }
    let found = found_in(text, find, case, whole);
    let mut out = String::new();
    let mut last = 0;
    for at in &found {
        out.push_str(text.get(last..at.start).unwrap_or(""));
        out.push_str(rep);
        last = at.end;
    }
    out.push_str(text.get(last..).unwrap_or(""));
    (out, found.len())
}

/// Whether `text` holds the search of `edit.find` or `edit.replace`'s parameters (`text`,
/// `matchCase`, `wholeWord`). `mtext` contents are searched as they show, without their codes.
pub fn find_matches(text: &str, mtext: bool, p: &Value) -> bool {
    let Some(find) = str_param(p, "text") else { return false };
    let plain = if mtext {
        Cow::Owned(kition_cad_fonts::plain_mtext(text))
    } else if text.contains("%%") {
        Cow::Owned(kition_cad_fonts::plain_text(text))
    } else {
        Cow::Borrowed(text)
    };
    !found_in(&plain, find, bool_or(p, "matchCase", false), bool_or(p, "wholeWord", false)).is_empty()
}

/// Whether the text of `kind` is MTEXT contents, with formatting codes, and not plain.
pub fn holds_mtext(kind: &EntityKind) -> bool {
    matches!(kind, EntityKind::MText(_) | EntityKind::MLeader(_) | EntityKind::Dimension(_) | EntityKind::Table(_))
}

/// A search of FIND and REPLACE: the text and how it matches.
struct Search {
    text: String,
    case: bool,
    whole: bool,
}

impl Search {
    fn of(cmd: &str, p: &Value) -> Result<Search> {
        let text = str_param(p, "text").filter(|t| !t.is_empty()).ok_or_else(|| bad(cmd, "`text` (the text to find) is required"))?.to_string();
        Ok(Search { text, case: bool_or(p, "matchCase", false), whole: bool_or(p, "wholeWord", false) })
    }

    /// What [`Session::find_shown`] keeps of this search in `space`.
    fn key(&self, space: &kition_cad_doc::Space) -> String {
        format!("{space:?}|{}|{}|{}", self.case, self.whole, self.text)
    }

    /// The matches in `kind`'s text with `with` written in their place, and how many there were.
    /// MTEXT contents are searched as they show, and `with` is plain text in them.
    fn apply(&self, kind: &mut EntityKind, with: &str) -> usize {
        let mut hits = 0;
        let mtext = holds_mtext(kind);
        let mut apply = |t: &mut String| {
            let (nt, n) = if mtext {
                let found = found_in(&kition_cad_fonts::plain_mtext(t), &self.text, self.case, self.whole);
                (kition_cad_fonts::replace_mtext(t, &found, with), found.len())
            } else {
                replace_in(t, &self.text, with, self.case, self.whole)
            };
            if n > 0 {
                hits += n;
                *t = nt;
            }
        };
        match kind {
            EntityKind::Text(t) => apply(&mut t.value),
            EntityKind::MText(t) => apply(&mut t.contents),
            EntityKind::Insert(i) => i.attribs.iter_mut().for_each(|a| apply(&mut a.text.value)),
            EntityKind::Dimension(dm) => apply(&mut dm.text),
            EntityKind::MLeader(m) => {
                if let Some(t) = &mut m.text {
                    apply(&mut t.contents)
                }
            }
            EntityKind::Table(t) => t.cells.iter_mut().flatten().for_each(|c| apply(&mut c.text)),
            _ => {}
        }
        hits
    }

    /// The objects of the current space whose text matches, in drawing order, with their hits.
    fn matches(&self, s: &Session) -> Result<Vec<(Handle, &'static str, usize)>> {
        let d = s.doc()?;
        let hs: Vec<Handle> = d.space(&s.space()).map(|st| st.handles()).unwrap_or_default();
        Ok(hs
            .into_iter()
            .filter_map(|h| {
                let e = d.entity(h)?;
                let hits = self.apply(&mut e.kind.clone(), &self.text);
                (hits > 0).then(|| (h, e.kind.kind_name(), hits))
            })
            .collect())
    }
}

/// Shows `h`: the view moves its centre onto the object, and zooms out when the object is larger
/// than the view; the zoom stays otherwise.
fn show(s: &mut Session, h: Handle) -> Result<()> {
    let b = {
        let d = s.doc()?;
        d.entity(h).map(|e| entity_bounds(d, e, 0)).unwrap_or(Bounds2::EMPTY)
    };
    if b.is_empty() {
        return Ok(());
    }
    let (w, px_h) = s.viewport_px;
    let st = s.state_mut()?;
    let view = st.view();
    let aspect = (w / px_h.max(1.0)).max(1e-6);
    let height = view.height.max(b.height() * 1.2).max(b.width() * 1.2 / aspect);
    st.set_view_quiet(View { center: b.center(), height });
    Ok(())
}

/// FIND (`edit.find`): the objects of the current space whose text holds `text` become the
/// selection, in drawing order, and the view shows one of them. The same search again shows the
/// next (`backward`: the previous), from the last round to the first. Answers `{count, current}`:
/// how many objects match and which is shown (from 1; 0 when none), with every match's handle, type
/// and number of hits, and `total`, the hits in all.
fn run_find(s: &mut Session, p: &Value) -> Result<Value> {
    let search = Search::of("edit.find", p)?;
    let found = search.matches(s)?;
    let key = search.key(&s.space());
    let count = found.len();
    let total: usize = found.iter().map(|(_, _, hits)| hits).sum();
    let at = match s.find_shown.as_ref().filter(|(shown, _)| *shown == key).and_then(|(_, h)| found.iter().position(|(m, _, _)| m == h)) {
        _ if count == 0 => None,
        Some(i) if bool_or(p, "backward", false) => Some((i + count - 1) % count),
        Some(i) => Some((i + 1) % count),
        None if bool_or(p, "backward", false) => Some(count - 1),
        None => Some(0),
    };
    s.set_selection(found.iter().map(|(h, _, _)| *h).collect());
    s.find_shown = at.map(|i| (key, found[i].0));
    if let Some(i) = at {
        show(s, found[i].0)?;
    }
    let message = format!("{total} match(es) in {count} object(s)");
    s.echo(message.clone());
    Ok(json!({
        "count": count,
        "current": at.map_or(0, |i| i + 1),
        "total": total,
        "matches": found.iter().map(|(h, ty, hits)| json!({ "id": h.hex(), "kind": ty, "count": hits })).collect::<Vec<_>>(),
        "message": message,
    }))
}

/// REPLACE (`edit.replace`): writes `replacement` in place of `text` in the current space's text:
/// with `all`, in every object that holds it; else in the object FIND showed last (or the first
/// match), and the view goes on to the next. Answers `{count, current}` for the matches that are
/// left, as FIND does, and `replaced`, the hits written.
fn run_replace(s: &mut Session, p: &Value) -> Result<Value> {
    let search = Search::of("edit.replace", p)?;
    let with = str_param(p, "replacement").ok_or_else(|| bad("edit.replace", "`replacement` (the text written instead) is required"))?.to_string();
    let found = search.matches(s)?;
    let key = search.key(&s.space());
    let shown = s.find_shown.as_ref().filter(|(shown, _)| *shown == key).and_then(|(_, h)| found.iter().position(|(m, _, _)| m == h));
    let targets: Vec<Handle> = if bool_or(p, "all", false) {
        found.iter().map(|(h, _, _)| *h).collect()
    } else {
        found.get(shown.unwrap_or(0)).map(|(h, _, _)| vec![*h]).unwrap_or_default()
    };
    let mut replaced = 0;
    for h in &targets {
        let Some(mut kind) = s.doc()?.entity(*h).map(|e| e.kind.clone()) else { continue };
        replaced += search.apply(&mut kind, &with);
        s.doc_mut()?.modify_entity(*h, |e| {
            e.kind = kind;
            if let EntityKind::Dimension(dm) = &mut e.kind {
                dm.block = None;
            }
        })?;
    }
    // The matches left; the next one after the replaced object is shown.
    let left = search.matches(s)?;
    let count = left.len();
    let after = targets.last().and_then(|done| found.iter().position(|(h, _, _)| h == done)).map_or(0, |i| i + 1);
    let next =
        (count > 0).then(|| found.iter().skip(after).chain(found.iter()).find_map(|(h, _, _)| left.iter().position(|(m, _, _)| m == h)).unwrap_or(0));
    s.find_shown = next.map(|i| (key, left[i].0));
    if let Some(i) = next {
        show(s, left[i].0)?;
    }
    let message = format!("{replaced} replacement(s) in {} object(s)", targets.len());
    s.echo(message.clone());
    Ok(json!({ "count": count, "current": next.map_or(0, |i| i + 1), "replaced": replaced, "message": message }))
}

// ---------------- MASSPROP / MEASUREGEOM ----------------

/// Area, perimeter, centroid and second moments of a closed boundary.
fn region_props(pts: &[Vec2]) -> Option<(f64, f64, Vec2, f64, f64)> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let (mut a, mut cx, mut cy, mut ixx, mut iyy, mut per) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (*pts.get(i)?, *pts.get((i + 1) % n)?);
        let c = p.cross(q);
        a += c;
        cx += (p.x + q.x) * c;
        cy += (p.y + q.y) * c;
        ixx += (p.y * p.y + p.y * q.y + q.y * q.y) * c;
        iyy += (p.x * p.x + p.x * q.x + q.x * q.x) * c;
        per += p.dist(q);
    }
    a /= 2.0;
    if a.abs() < 1e-15 {
        return None;
    }
    let c = Vec2::new(cx / (6.0 * a), cy / (6.0 * a));
    Some((a.abs(), per, c, (ixx / 12.0).abs(), (iyy / 12.0).abs()))
}

fn closed_points(k: &EntityKind) -> Option<Vec<Vec2>> {
    match k {
        EntityKind::Circle(c) => {
            let mut v = Vec::new();
            kition_cad_geom::Circle::new(c.center.xy(), c.radius).tessellate(c.radius * 1e-5, &mut v);
            v.pop();
            Some(v)
        }
        EntityKind::LwPolyline(p) => {
            let mut v = Polyline { vertices: p.vertices.clone(), closed: true }.tessellate(1e-5);
            if v.len() > 1 && v.first().zip(v.last()).is_some_and(|(a, b)| a.near(*b, 1e-12)) {
                v.pop();
            }
            Some(v)
        }
        EntityKind::Hatch(h) => h.loops.first().map(|l| Polyline { vertices: l.vertices.clone(), closed: true }.tessellate(1e-5)),
        _ => None,
    }
}

fn run_massprop(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    let d = s.doc()?;
    let mut out = Vec::new();
    let mut lines = Vec::new();
    for h in hs {
        let Some(e) = d.entity(h) else { continue };
        let Some((a, per, c, ixx, iyy)) = closed_points(&e.kind).and_then(|v| region_props(&v)) else { continue };
        lines.push(format!("----------------   REGIONS   ----------------\nArea:                    {a:.4}\nPerimeter:               {per:.4}\nCentroid:                X: {:.4}  Y: {:.4}\nMoments of inertia:      X: {ixx:.4}  Y: {iyy:.4}", c.x, c.y));
        out.push(json!({ "id": h.hex(), "area": a, "perimeter": per, "centroid": [c.x, c.y], "ixx": ixx, "iyy": iyy }));
    }
    if out.is_empty() {
        return Err(EngineError::Other("Select closed objects (regions, closed polylines, circles).".into()));
    }
    Ok(json!({ "objects": out, "message": lines.join("\n") }))
}

fn run_radius(s: &mut Session, p: &Value) -> Result<Value> {
    let h = targets(s, p)?.first().copied().ok_or_else(|| bad("measure.radius", "`id` is required"))?;
    let r = match s.doc()?.entity(h).map(|e| e.kind.clone()) {
        Some(EntityKind::Circle(c)) => c.radius,
        Some(EntityKind::Arc(a)) => a.radius,
        _ => return Err(bad("measure.radius", "select an arc or circle")),
    };
    Ok(json!({ "radius": r, "diameter": 2.0 * r, "message": format!("Radius = {r:.4}\nDiameter = {:.4}", 2.0 * r) }))
}

fn run_angle(s: &mut Session, p: &Value) -> Result<Value> {
    let (v, a, b) = if let (Some(v), Some(a), Some(b)) = (point_param(p, "vertex"), point_param(p, "p1"), point_param(p, "p2")) {
        (v, a, b)
    } else {
        let hp = |k: &str| p.get(k).and_then(Value::as_str).and_then(Handle::parse_hex);
        let (Some(h1), Some(h2)) = (hp("id1"), hp("id2")) else { return Err(bad("measure.angle", "give {vertex,p1,p2} or {h1,h2}")) };
        let d = s.doc()?;
        let line = |h: Handle| match d.entity(h).map(|e| e.kind.clone()) {
            Some(EntityKind::Line(l)) => Some((l.a.xy(), l.b.xy())),
            _ => None,
        };
        let ((a1, a2), (b1, b2)) =
            (line(h1).ok_or_else(|| bad("measure.angle", "h1 is not a line"))?, line(h2).ok_or_else(|| bad("measure.angle", "h2 is not a line"))?);
        let (x, _, _) = kition_cad_geom::line_line_infinite(a1, a2, b1, b2).ok_or_else(|| bad("measure.angle", "lines are parallel"))?;
        let far = |p: Vec2, q: Vec2| if p.dist(x) > q.dist(x) { p } else { q };
        (x, far(a1, a2), far(b1, b2))
    };
    let mut ang = (kition_cad_geom::norm_angle(v.angle_to(b) - v.angle_to(a))).to_degrees();
    if ang > 180.0 {
        ang = 360.0 - ang;
    }
    Ok(json!({ "angle": ang, "message": format!("Angle = {ang:.4}°") }))
}

fn run_measuregeom(s: &mut Session, p: &Value) -> Result<Value> {
    match str_param(p, "mode").unwrap_or("distance").to_ascii_lowercase().as_str() {
        "distance" | "d" => s.execute("measure.distance", p),
        "radius" | "r" => run_radius(s, p),
        "angle" | "a" => run_angle(s, p),
        "area" | "ar" => s.execute("measure.area", p),
        _ => Err(bad("measure.geometry", "mode must be distance, radius, angle or area")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator() {
        let v = serde_json::Map::new();
        assert_eq!(eval("(3+4)*2^2", &v), Ok(28.0));
        assert!((eval("sin(30)", &v).unwrap() - 0.5).abs() < 1e-12);
        assert!((eval("2*pi", &v).unwrap() - std::f64::consts::TAU).abs() < 1e-12);
        assert_eq!(eval("-2^2", &v), Ok(-4.0));
        assert!(eval("1/0", &v).is_err());
        assert!(eval("((((1", &v).is_err());
        assert!(eval("foo(1)", &v).is_err());
        assert!(eval(&"(".repeat(5000), &v).is_err());
        let mut vars = serde_json::Map::new();
        vars.insert("x".into(), json!(3));
        assert_eq!(eval("x*x", &vars), Ok(9.0));
    }

    #[test]
    fn replace_uses_the_original_letters() {
        assert_eq!(replace_in("İ门 PIN K Pin墙", "pin", "B", false, false), ("İ门 B K B墙".into(), 2));
        assert_eq!(replace_in("AK K İ!", "k", "bolt", false, true), ("AK bolt İ!".into(), 1));
        assert_eq!(replace_in("İ İ", "i\u{307}", "x", false, false), ("x x".into(), 2));
        assert!(found_in("İ", "i", false, false).is_empty());
        assert_eq!(replace_in("ΟΣ", "ος", "x", false, true), ("x".into(), 1));
    }

    #[test]
    fn find_and_replace_table_words() {
        let mut s = Session::new();
        let cell = "{\\fLabel;Pa}rts\\P10";
        s.execute("table.add", &json!({"at":[0,0], "cells":[[cell, "Spare"]]})).unwrap();
        let find = |s: &mut Session, text: &str| s.execute("edit.find", &json!({"text": text})).unwrap()["total"].clone();
        assert_eq!(find(&mut s, "Label"), 0);
        assert_eq!(find(&mut s, "Parts\n10"), 1);
        let written = s.execute("edit.replace", &json!({"text":"Parts", "replacement":"{A}\\B"})).unwrap();
        assert_eq!(written["replaced"], 1);
        let cells = |s: &Session| match &s.doc().unwrap().model.last().unwrap().kind {
            EntityKind::Table(t) => t.cells[0].iter().map(|c| c.text.clone()).collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        assert_eq!(cells(&s), ["{\\fLabel;\\{A\\}\\\\B}\\P10", "Spare"]);
        assert_eq!(find(&mut s, "{A}\\B"), 1);
        s.undo().unwrap();
        assert_eq!(cells(&s), [cell, "Spare"]);
    }

    #[test]
    fn find_and_replace() {
        assert_eq!(replace_in("Bolt bolt BOLTS", "bolt", "Pin", false, true), ("Pin Pin BOLTS".to_string(), 2));
        assert_eq!(replace_in("aaa", "a", "b", true, false), ("bbb".to_string(), 3));
        assert_eq!(replace_in("x", "", "y", true, false).1, 0);
    }

    /// FIND goes from match to match with `{count, current}`; REPLACE writes the one shown, or all
    /// (KitCommon CM-S7, section 3.1).
    #[test]
    fn find_steps_through_matches_and_replace_writes_them() {
        let mut s = Session::new();
        let text = |s: &mut Session, at: [f64; 2], t: &str| s.execute("text.add", &json!({"at": at, "text": t, "height": 2})).unwrap()["id"].clone();
        let a = text(&mut s, [0.0, 0.0], "Door A");
        let _b = text(&mut s, [50.0, 0.0], "Window");
        let c = text(&mut s, [100.0, 0.0], "door C");
        let find = |s: &mut Session, p: Value| s.execute("edit.find", &p).unwrap();
        let r = find(&mut s, json!({"text": "door"}));
        assert_eq!((r["count"].clone(), r["current"].clone()), (json!(2), json!(1)), "{r}");
        assert_eq!(s.selection().len(), 2, "the matches are the selection");
        assert_eq!(find(&mut s, json!({"text": "door"}))["current"], 2, "the same search shows the next");
        assert_eq!(find(&mut s, json!({"text": "door"}))["current"], 1, "and goes round");
        assert_eq!(find(&mut s, json!({"text": "door", "backward": true}))["current"], 2, "backward shows the previous");
        let r = find(&mut s, json!({"text": "door", "matchCase": true}));
        assert_eq!((r["count"].clone(), r["current"].clone()), (json!(1), json!(1)), "a new search starts at its first match");
        let r = find(&mut s, json!({"text": "Gate"}));
        assert_eq!((r["count"].clone(), r["current"].clone()), (json!(0), json!(0)));
        assert!(s.execute("edit.find", &json!({})).is_err(), "`text` is required");
        let value = |s: &Session, h: &Value| match &s.doc().unwrap().entity(Handle::parse_hex(h.as_str().unwrap()).unwrap()).unwrap().kind {
            EntityKind::Text(t) => t.value.clone(),
            _ => String::new(),
        };
        // REPLACE writes the match FIND showed, and shows the next.
        find(&mut s, json!({"text": "door"}));
        let shown = find(&mut s, json!({"text": "door"}));
        assert_eq!(shown["current"], 2);
        let r = s.execute("edit.replace", &json!({"text": "door", "replacement": "Gate"})).unwrap();
        assert_eq!((r["count"].clone(), r["current"].clone(), r["replaced"].clone()), (json!(1), json!(1), json!(1)), "{r}");
        assert_eq!((value(&s, &a), value(&s, &c)), ("Door A".to_string(), "Gate C".to_string()));
        // With `all`, every match; one undo takes it back.
        s.execute("text.edit", &json!({"id": c, "text": "door C"})).unwrap();
        let r = s.execute("edit.replace", &json!({"text": "door", "replacement": "Gate", "all": true})).unwrap();
        assert_eq!((r["count"].clone(), r["replaced"].clone()), (json!(0), json!(2)), "{r}");
        assert_eq!((value(&s, &a), value(&s, &c)), ("Gate A".to_string(), "Gate C".to_string()));
        s.undo().unwrap();
        assert_eq!((value(&s, &a), value(&s, &c)), ("Door A".to_string(), "door C".to_string()));
        assert!(s.execute("edit.replace", &json!({"text": "door"})).is_err(), "`replacement` is required");
    }

    /// The file's properties are its facts, and a drawing has no metadata to set (CM-S10).
    #[test]
    fn properties_are_facts() {
        let mut s = Session::new();
        s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
        let r = s.execute("file.properties", &json!({})).unwrap();
        let facts = r["facts"].as_array().unwrap();
        let fact = |label: &str| facts.iter().find(|f| f["label"] == label).map(|f| f["value"].clone());
        assert_eq!(fact("Objects"), Some(json!("1")), "{r}");
        assert_eq!(fact("Current layer"), Some(json!("0")));
        assert_eq!(r["metadata"], json!({}));
        assert!(s.execute("file.properties", &json!({"set": {}})).is_ok());
        assert!(s.execute("file.properties", &json!({"set": {"title": "Plan"}})).is_err());
    }

    #[test]
    fn rectangle_mass_properties() {
        let (a, per, c, _, _) = region_props(&[Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(4.0, 2.0), Vec2::new(0.0, 2.0)]).unwrap();
        assert!((a - 8.0).abs() < 1e-12);
        assert!((per - 12.0).abs() < 1e-12);
        assert!(c.near(Vec2::new(2.0, 1.0), 1e-12));
    }
}
