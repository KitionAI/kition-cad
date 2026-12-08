//! HATCH, GRADIENT, BOUNDARY, REGION: boundaries from pick points or selected closed objects.

use kition_cad_color::Color;
use kition_cad_doc::{Drawing, Entity, EntityKind, Gradient, Handle, Hatch, HatchLoop, Space, entity_bounds};
use kition_cad_geom::{Bounds2, PolyVertex, Polyline, Vec2, point_in_polygon};
use serde_json::{Value, json};

use super::helpers::lwpoly;
use super::*;
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("hatch.add", "Hatch...", run_hatch)
            .menu(&["Draw", "Hatch..."])
            .alias(&["h", "bh", "-hatch"])
            .params(
                "{points?: [[x,y]] (internal points) | ids?: [str] (closed objects), pattern?: \"ANSI31\", scale?, angle? (degrees), associative?}",
            )
            .interactive(|s| Ok(Box::new(HatchM::new(s, false)))),
        CommandSpec::new("hatch.addGradient", "Gradient...", run_gradient)
            .menu(&["Draw", "Gradient..."])
            .alias(&["gd"])
            .params("{points? | ids?, color1?: {index} | {rgb}, color2?: {index} | {rgb}, angle? (degrees)}")
            .interactive(|s| Ok(Box::new(HatchM::new(s, true)))),
        CommandSpec::new("boundary.add", "Boundary...", run_boundary)
            .menu(&["Draw", "Boundary..."])
            .alias(&["bo", "bpoly"])
            .params("{points: [[x,y]]}")
            .interactive(|_| Ok(Box::new(BoundaryM { region: false }))),
        CommandSpec::new("region.add", "Region", run_region).menu(&["Draw", "Region"]).alias(&["reg"]).params("{ids?}"),
        CommandSpec::new("hatch.edit", "Hatch Edit", run_hatchedit)
            .menu(&["Modify", "Object", "Hatch..."])
            .alias(&["he"])
            .params("{ids?, pattern?, scale?, angle?}"),
    ]
}

/// Tessellated outlines of every visible curve in the space (hatch boundary candidates), each
/// with the handle of the object it came from.
fn outlines(d: &Drawing, space: &Space, near: Option<Bounds2>) -> (Vec<Vec<Vec2>>, Vec<Handle>) {
    let Some(store) = d.space(space) else { return (Vec::new(), Vec::new()) };
    let ext = d.extents(space);
    let mut out = Vec::new();
    let mut owners = Vec::new();
    for e in store.iter() {
        if !d.is_visible(e) || matches!(e.kind, EntityKind::Hatch(_) | EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::Dimension(_)) {
            continue;
        }
        if let Some(n) = near
            && !matches!(e.kind, EntityKind::XLine(_) | EntityKind::Ray(_))
            && !entity_bounds(d, e, 0).intersects(&n)
        {
            continue;
        }
        let polys = sample_boundary(d, e, &ext);
        owners.extend(std::iter::repeat_n(e.handle, polys.len()));
        out.extend(polys);
    }
    (out, owners)
}

/// The exact sampled boundary input for one source, including extents-dependent
/// tessellation and infinite-line clipping. Shared by the resolver and premise projection.
pub fn boundary_outline(d: &Drawing, space: &Space, e: &Entity) -> Vec<Vec<Vec2>> {
    sample_boundary(d, e, &d.extents(space))
}

fn sample_boundary(d: &Drawing, e: &Entity, ext: &Bounds2) -> Vec<Vec<Vec2>> {
    if !d.is_visible(e) || matches!(e.kind, EntityKind::Hatch(_) | EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::Dimension(_)) {
        return Vec::new();
    }
    let tol = (ext.width() + ext.height()).max(1e-9) / 20000.0;
    let mut polys = crate::select::hit_polylines(d, e, tol);
    if matches!(e.kind, EntityKind::XLine(_) | EntityKind::Ray(_)) {
        // Clip infinite lines to a generous box around the extents.
        let r = (ext.width() + ext.height()).max(1.0) * 4.0;
        for pl in &mut polys {
            if let [a, b] = pl.as_slice() {
                let m = a.mid(*b);
                let dir = (*b - *a).normalized();
                *pl = vec![m - dir * r, m + dir * r];
            }
        }
    }
    polys
}

/// Closed loops of entities that are closed curves (for islands and "select objects").
fn closed_loop(d: &Drawing, e: &Entity) -> Option<Vec<PolyVertex>> {
    match &e.kind {
        EntityKind::Circle(c) => {
            let ctr = c.center.xy();
            Some(vec![PolyVertex::with_bulge(ctr - Vec2::X * c.radius, 1.0), PolyVertex::with_bulge(ctr + Vec2::X * c.radius, 1.0)])
        }
        EntityKind::LwPolyline(p) if p.closed || p.vertices.first().zip(p.vertices.last()).is_some_and(|(a, b)| a.p.near(b.p, 1e-9)) => {
            Some(p.vertices.clone())
        }
        EntityKind::Ellipse(el) => {
            let ge = kition_cad_geom::Ellipse { center: el.center.xy(), major: el.major.xy(), ratio: el.ratio, start: el.start, end: el.end };
            if !ge.is_full() {
                return None;
            }
            let mut pts = Vec::new();
            ge.tessellate(el.major.xy().len() * 1e-3, &mut pts);
            pts.pop();
            Some(pts.into_iter().map(PolyVertex::new).collect())
        }
        EntityKind::Spline(sp) if sp.closed => Some(sp.tessellate(1e-3).into_iter().map(PolyVertex::new).collect()),
        _ => {
            let _ = d;
            None
        }
    }
}

/// Open curves that can make up an island together (a square drawn as four LINEs, two ARCs
/// forming a circle). Closed objects are islands on their own (see `closed_loop`).
fn island_curve(d: &Drawing, e: &Entity) -> bool {
    matches!(
        e.kind,
        EntityKind::Line(_)
            | EntityKind::Arc(_)
            | EntityKind::Ellipse(_)
            | EntityKind::LwPolyline(_)
            | EntityKind::Polyline3d(_)
            | EntityKind::Spline(_)
    ) && closed_loop(d, e).is_none()
}

/// Boundary loops (outer + islands) around an internal point.
pub(crate) fn loops_at(s: &Session, p: Vec2) -> Result<Vec<HatchLoop>> {
    loops_in(s.doc()?, &s.space(), p)
}

fn loops_in(d: &Drawing, space: &Space, p: Vec2) -> Result<Vec<HatchLoop>> {
    let ext = d.extents(space);
    let tol = ((ext.width() + ext.height()) * 1e-9).max(1e-9);
    let (polys, owners) = outlines(d, space, None);
    let found = kition_cad_geom::region::boundary_at(&polys, p, tol).ok_or_else(|| EngineError::Other("Valid hatch boundary not found.".into()))?;
    let outer = found.outer;
    let ob = Bounds2::from_points(outer.iter().copied());
    let mut loops = vec![HatchLoop { vertices: outer.iter().map(|q| PolyVertex::new(*q)).collect(), outer: true }];
    // Islands: closed objects entirely inside the outer loop that don't contain the pick point.
    if let Some(store) = d.space(space) {
        for e in store.iter() {
            if !d.is_visible(e) {
                continue;
            }
            let eb = entity_bounds(d, e, 0);
            if !ob.contains_box(&eb) {
                continue;
            }
            if let Some(vs) = closed_loop(d, e) {
                let pts = Polyline { vertices: vs.clone(), closed: true }.tessellate(tol.max(eb.width() * 1e-3));
                let inside = pts.iter().all(|q| point_in_polygon(&outer, *q) || outer.iter().any(|o| o.near(*q, tol * 10.0)));
                let same_as_outer = (kition_cad_geom::shoelace(&pts).abs() - kition_cad_geom::shoelace(&outer).abs()).abs() < tol.max(1e-6) * 1000.0;
                if inside && !same_as_outer && !point_in_polygon(&pts, p) {
                    loops.push(HatchLoop { vertices: vs, outer: false });
                }
            }
        }
    }
    // Islands made of separate open curves (four LINEs around a square). Groups that include a
    // closed object were handled above, object by object.
    for island in found.islands {
        let open_curves = !island.sources.is_empty()
            && island.sources.iter().all(|&i| owners.get(i).and_then(|h| d.entity(*h)).is_some_and(|e| island_curve(d, e)));
        if open_curves {
            loops.push(HatchLoop { vertices: island.outline.into_iter().map(PolyVertex::new).collect(), outer: false });
        }
    }
    Ok(loops)
}

/// Visible curves in the selected boundary's region, including its islands. Uses the same
/// boundary resolver as HATCH; historical guard replay calls this on the reconstructed drawing.
pub fn boundary_sources(d: &Drawing, space: &Space, p: Vec2) -> Vec<Handle> {
    let Ok(loops) = loops_in(d, space, p) else { return Vec::new() };
    let bounds = Bounds2::from_points(loops.iter().flat_map(|l| l.vertices.iter().map(|v| v.p)));
    let (_, mut owners) = outlines(d, space, Some(bounds));
    owners.sort();
    owners.dedup();
    owners
}

pub(crate) fn loops_from_handles(s: &Session, hs: &[Handle]) -> Result<Vec<HatchLoop>> {
    let d = s.doc()?;
    let mut loops = Vec::new();
    for h in hs {
        if let Some(vs) = d.entity(*h).and_then(|e| closed_loop(d, e)) {
            loops.push(HatchLoop { vertices: vs, outer: loops.is_empty() });
        }
    }
    if loops.is_empty() {
        return Err(EngineError::Other("No closed boundary objects selected.".into()));
    }
    Ok(loops)
}

#[derive(Clone)]
struct HatchSettings {
    pattern: String,
    scale: f64,
    angle: f64,
    gradient: Option<Gradient>,
    associative: bool,
}

impl HatchSettings {
    fn from(s: &Session, p: &Value, gradient: bool) -> Self {
        let hdr = s.doc().map(|d| (d.header.str("HPNAME", "ANSI31"), d.header.f64("HPSCALE", 1.0), d.header.f64("HPANG", 0.0))).unwrap_or((
            "ANSI31".into(),
            1.0,
            0.0,
        ));
        let pattern = str_param(p, "pattern").map(str::to_ascii_uppercase).unwrap_or(hdr.0);
        let g = gradient.then(|| Gradient {
            name: str_param(p, "name").unwrap_or("LINEAR").to_string(),
            color1: color_param("hatch.addGradient", p, "color1").ok().flatten().unwrap_or(Color::Index(5)),
            color2: color_param("hatch.addGradient", p, "color2").ok().flatten().unwrap_or(Color::Index(7)),
            angle: f64_or(p, "angle", 0.0).to_radians(),
            centered: true,
        });
        HatchSettings {
            pattern,
            scale: f64_or(p, "scale", hdr.1).max(1e-9),
            angle: p.get("angle").and_then(Value::as_f64).map(f64::to_radians).unwrap_or(hdr.2),
            gradient: g,
            associative: bool_or(p, "associative", true),
        }
    }
    fn hatch(&self, loops: Vec<HatchLoop>) -> EntityKind {
        let solid = self.gradient.is_some() || self.pattern == "SOLID";
        EntityKind::Hatch(Hatch {
            pattern: if self.gradient.is_some() { "SOLID".into() } else { self.pattern.clone() },
            solid,
            loops,
            scale: self.scale,
            angle: self.angle,
            associative: self.associative,
            style: 0,
            elevation: 0.0,
            gradient: self.gradient.clone(),
            origin: Vec2::ZERO,
            background: None,
            pattern_lines: Vec::new(),
        })
    }
}

fn make(s: &mut Session, p: &Value, gradient: bool) -> Result<Value> {
    // A zero or negative pattern scale would be clamped to a near-zero spacing.
    size_param(if gradient { "hatch.addGradient" } else { "hatch.add" }, p, "scale", false)?;
    if gradient {
        color_param("hatch.addGradient", p, "color1")?;
        color_param("hatch.addGradient", p, "color2")?;
    }
    let st = HatchSettings::from(s, p, gradient);
    let mut loops = Vec::new();
    if let Some(pts) = points_param(p, "points") {
        for q in pts {
            loops.extend(loops_at(s, q)?);
        }
    } else {
        let hs = targets(s, p)?;
        loops = loops_from_handles(s, &hs)?;
    }
    if loops.is_empty() {
        return Err(bad("hatch.add", "give internal `points` or boundary `ids`"));
    }
    let h = s.add_entity(st.hatch(loops))?;
    // Hatches go under other objects (HPDRAWORDER = behind boundary).
    let space = s.space();
    if let Some(store) = s.doc_mut()?.space_mut(&space) {
        store.send_to_back(h);
    }
    Ok(json!({ "id": h.hex() }))
}

fn run_hatch(s: &mut Session, p: &Value) -> Result<Value> {
    make(s, p, false)
}
fn run_gradient(s: &mut Session, p: &Value) -> Result<Value> {
    make(s, p, true)
}

fn boundary_at(s: &mut Session, q: Vec2) -> Result<Vec<Handle>> {
    let loops = loops_at(s, q)?;
    let mut out = Vec::new();
    for l in loops {
        out.push(s.add_entity(lwpoly(l.vertices, true))?);
    }
    Ok(out)
}

fn run_boundary(s: &mut Session, p: &Value) -> Result<Value> {
    let pts = points_param(p, "points").ok_or_else(|| bad("boundary.add", "`points` is required"))?;
    let mut out = Vec::new();
    for q in pts {
        out.extend(boundary_at(s, q)?.into_iter().map(|h| h.hex()));
    }
    Ok(json!({ "ids": out, "message": format!("BOUNDARY created {} polyline(s)", out.len()) }))
}

/// REGION: closed objects become closed polylines (our region representation for now).
fn run_region(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    let mut n = 0;
    for h in hs {
        let vs = {
            let d = s.doc()?;
            d.entity(h).and_then(|e| closed_loop(d, e).map(|v| (v, e.common.clone())))
        };
        if let Some((vs, common)) = vs {
            let d = s.doc_mut()?;
            d.modify_entity(h, |e| {
                e.kind = lwpoly(vs, true);
                e.common = common;
            })?;
            n += 1;
        }
    }
    Ok(json!({ "message": format!("{n} Region(s) created.") }))
}

fn run_hatchedit(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    if hs.is_empty() || hs.iter().any(|h| !s.doc().is_ok_and(|d| d.entity(*h).is_some_and(|e| matches!(e.kind, EntityKind::Hatch(_))))) {
        return Err(bad("hatch.edit", "give hatch objects only"));
    }
    let mut q = json!({"ids":hs.iter().map(|h| h.hex()).collect::<Vec<_>>()});
    for key in ["pattern", "scale", "angle"] {
        if let Some(value) = p.get(key) {
            q[key] = value.clone();
        }
    }
    s.execute("object.setProperties", &q)
}

/// What a HATCH sub-prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HatchAsk {
    Pattern,
    Scale,
    Angle,
}

/// The most objects a drawing has for HATCH to preview the area under the cursor.
pub const HOVER_HATCH_LIMIT: usize = 2000;

struct HatchM {
    gradient: bool,
    settings: HatchSettings,
    loops: Vec<HatchLoop>,
    asking: Option<HatchAsk>,
    /// "Select objects" mode instead of "Pick internal point"; the next HATCH starts in it again.
    selecting: bool,
}

impl HatchM {
    fn new(s: &Session, gradient: bool) -> Self {
        HatchM {
            gradient,
            settings: HatchSettings::from(s, &Value::Null, gradient),
            loops: Vec::new(),
            asking: None,
            selecting: s.last_used.hatch_select,
        }
    }
    fn set_mode(&mut self, s: &mut Session, selecting: bool) {
        self.selecting = selecting;
        s.last_used.hatch_select = selecting;
    }
    fn finish(&mut self, s: &mut Session) -> Result<Step> {
        if !self.loops.is_empty() {
            let k = self.settings.hatch(std::mem::take(&mut self.loops));
            let h = s.add_entity(k)?;
            let space = s.space();
            if let Some(store) = s.doc_mut()?.space_mut(&space) {
                store.send_to_back(h);
            }
        }
        Ok(Step::Done)
    }
    fn answer(&mut self, s: &mut Session, a: HatchAsk, t: &str) -> Result<()> {
        match a {
            HatchAsk::Pattern => {
                let up = t.trim().to_ascii_uppercase();
                if kition_cad_doc::library::pattern(&up).is_some() {
                    self.settings.pattern = up.clone();
                    s.doc_mut()?.header.set_str("HPNAME", &up);
                } else {
                    s.echo(format!(
                        "Unknown pattern {up}. Available: {}",
                        kition_cad_doc::library::standard_patterns().iter().map(|p| p.name).collect::<Vec<_>>().join(", ")
                    ));
                }
            }
            HatchAsk::Scale => {
                if let Some(v) = super::machines::number(t).filter(|v| v.is_finite() && *v > 0.0) {
                    self.settings.scale = v;
                    s.doc_mut()?.header.set_f64("HPSCALE", v);
                }
            }
            HatchAsk::Angle => {
                // Turns the pattern from the X axis (not from ANGBASE), clockwise when ANGDIR is 1.
                if let Some(a) = s.angle_settings().rotation(t).filter(|a| a.is_finite()) {
                    self.settings.angle = a;
                    s.doc_mut()?.header.set_f64("HPANG", a);
                }
            }
        }
        Ok(())
    }
}

impl Interactive for HatchM {
    fn name(&self) -> &'static str {
        if self.gradient { "GRADIENT" } else { "HATCH" }
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        s.echo(format!(
            "Current pattern: {}  Scale: {:.4}  Angle: {:.0}",
            self.settings.pattern,
            self.settings.scale,
            self.settings.angle.to_degrees()
        ));
        Ok(Step::Continue)
    }
    fn prompt(&self, s: &Session) -> Prompt {
        // The sub-prompts offer the current value: Enter keeps it.
        match self.asking {
            Some(HatchAsk::Pattern) => return Prompt::new("Enter a pattern name", Accept::TEXT).default(self.settings.pattern.clone()),
            Some(HatchAsk::Scale) => {
                return Prompt::new("Specify a scale for the hatch pattern", Accept::NUMBER).default(format!("{:.4}", self.settings.scale));
            }
            Some(HatchAsk::Angle) => {
                let (au, ap) = s.doc().map(|d| (d.header.i64("AUNITS", 0), d.header.i64("AUPREC", 0))).unwrap_or((0, 0));
                // Offered as it would be typed: clockwise is positive when ANGDIR is 1.
                let a = if s.angle_settings().clockwise { -self.settings.angle } else { self.settings.angle };
                let d = crate::units::format_angle(a, au, ap);
                return Prompt::new("Specify an angle for the hatch pattern", Accept::NUMBER).default(d);
            }
            None => {}
        }
        if self.selecting {
            return Prompt::new("Select objects", Accept::SELECT).kw(&["picK internal point", "Undo", "seTtings", "sCale", "Angle"]);
        }
        Prompt::new("Pick internal point", Accept::POINT).kw(&["Select objects", "Undo", "seTtings", "Pattern", "sCale", "Angle"])
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if let Some(a) = self.asking.take() {
            if let Input::Text(t) | Input::Keyword(t) = &i {
                self.answer(s, a, t)?;
            }
            return Ok(Step::Continue);
        }
        match i {
            Input::Point(p) if !self.selecting => {
                match loops_at(s, p) {
                    Ok(l) => {
                        s.echo(format!("Analyzing the selected data... {} loop(s)", l.len()));
                        self.loops.extend(l);
                    }
                    Err(e) => s.echo(e.to_string()),
                }
                Ok(Step::Continue)
            }
            Input::Pick(hs) => {
                match loops_from_handles(s, &hs) {
                    Ok(l) => {
                        s.echo(format!("{} found", hs.len()));
                        self.loops.extend(l);
                    }
                    Err(e) => s.echo(e.to_string()),
                }
                Ok(Step::Continue)
            }
            Input::Keyword(k) => {
                match k.as_str() {
                    "Select objects" => self.set_mode(s, true),
                    "picK internal point" => self.set_mode(s, false),
                    "Undo" => self.loops.clear(),
                    "Pattern" | "seTtings" => self.asking = Some(HatchAsk::Pattern),
                    "sCale" => self.asking = Some(HatchAsk::Scale),
                    "Angle" => self.asking = Some(HatchAsk::Angle),
                    _ => {}
                }
                Ok(Step::Continue)
            }
            // Enter ends boundary picking in either mode and creates the hatch.
            Input::Enter => self.finish(s),
            _ => Ok(Step::Continue),
        }
    }
    /// The hatch as it stands: the areas picked so far and, while internal points are picked,
    /// the area under the cursor, as a click there would add it (in drawings of at most
    /// [`HOVER_HATCH_LIMIT`] objects: finding an area reads every object).
    fn preview(&self, s: &Session, c: Vec2) -> Vec<EntityKind> {
        let mut loops = self.loops.clone();
        if !self.selecting && self.asking.is_none() && s.doc().is_ok_and(|d| d.model.len() <= HOVER_HATCH_LIMIT) {
            loops.extend(loops_at(s, c).unwrap_or_default());
        }
        if loops.is_empty() {
            return Vec::new();
        }
        vec![self.settings.hatch(loops)]
    }
}

struct BoundaryM {
    region: bool,
}

impl Interactive for BoundaryM {
    fn name(&self) -> &'static str {
        if self.region { "REGION" } else { "BOUNDARY" }
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        Prompt::new("Pick internal point", Accept::POINT)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Point(p) => {
                match boundary_at(s, p) {
                    Ok(hs) => s.echo(format!("BOUNDARY created {} polyline(s)", hs.len())),
                    Err(e) => s.echo(e.to_string()),
                }
                Ok(Step::Continue)
            }
            Input::Enter => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The drawing's only hatch and its handle (hatches go to the back of the draw order, so not the last entity).
    fn only_hatch(s: &Session) -> (String, Hatch) {
        let d = s.doc().unwrap();
        d.model.iter().find_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some((e.handle.hex(), h.clone())) } else { None }).unwrap()
    }

    #[test]
    fn hatchedit_pattern_replaces_gradient() {
        let mut s = Session::new();
        s.execute("rectangle.add", &json!({ "p1": [0, 0], "p2": [10, 10] })).unwrap();
        s.execute("hatch.addGradient", &json!({ "points": [[5, 5]], "color1": {"index": 1}, "color2": {"index": 3} })).unwrap();
        let (h, hatch) = only_hatch(&s);
        assert!(hatch.gradient.is_some());
        // Scale-only and angle-only edits keep the gradient.
        s.execute("hatch.edit", &json!({ "ids": [h.clone()], "scale": 2, "angle": 30 })).unwrap();
        assert!(only_hatch(&s).1.gradient.is_some());
        s.execute("hatch.edit", &json!({ "ids": [h], "pattern": "ANSI31" })).unwrap();
        let hatch = only_hatch(&s).1;
        assert_eq!(hatch.pattern, "ANSI31");
        assert!(!hatch.solid);
        assert!(hatch.gradient.is_none());
    }
}
