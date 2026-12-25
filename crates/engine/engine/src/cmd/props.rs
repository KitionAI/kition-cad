//! Properties: per-object property edits, current properties, MATCHPROP, linetypes, units, RENAME.

mod rename;

use kition_cad_color::Color;
use kition_cad_doc::{EntityKind, Lineweight, Transparency};
use kition_cad_geom::Vec3;
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

/// `dimensionStyle.open` and its Dimension menu entry, `dimensionStyle.openManager`.
const DIMSTYLE_PARAMS: &str = "{name: str, current?: bool (make it the current style; default true), tickSize?, arrowBlock?, textAbove?, …or any other dimension style field as its own key (arrowSize, linearUnit)} → styles";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("object.properties", "Properties", run_get).menu(&["Modify", "Properties"]).alias(&["pr", "props", "ch"]).params("{ids?} → properties of the selection").noundo(),
        CommandSpec::new("object.setProperties", "Set Properties", run_set).params("{ids?, layer?: string (a layer name), color?, linetype?, lineweight?, ltscale?: number, opacity?: {kind: byLayer|byBlock|amount, amount?: number (0.1 to 1, 1 opaque)}, hidden?: bool, dimStyle?: string (a dimension style name), start?: [x,y], end?: [x,y], length?: number (a line's), angle?: number (degrees; a line's, or a hatch pattern's), center?: [x,y] (a circle's, an arc's or an ellipse's), radius?: number, diameter?: number, circumference?: number, area?: number, startAngle?: number (degrees), endAngle?: number (degrees), text?: string, textOverride?: string (a dimension's), height?: number, rotation?: number (degrees), widthFactor?: number, width?: number (a polyline's or text frame's), position?: [x,y] (where a text, a paragraph, a point or a block reference is placed), vertex?: number (a polyline vertex, from 0, that vertexAt moves), vertexAt?: [x,y], closed?: bool, scale?: number (a block's or hatch pattern's), pattern?: string (a hatch pattern name)}"),
        CommandSpec::new("object.matchProperties", "Match Properties", run_matchprop).menu(&["Modify", "Match Properties"]).alias(&["ma", "painter"]).params("{source, ids: [str]}"),
        CommandSpec::new("property.color", "Color...", run_color).menu(&["Format", "Color..."]).alias(&["col", "colour"]).params("{color: {index: 1..255} | {rgb: \"#RRGGBB\"} | {byLayer: true} | {byBlock: true}}"),
        CommandSpec::new("property.linetype", "Linetype...", run_linetype).menu(&["Format", "Linetype..."]).alias(&["lt", "ltype"]).params("{current?: name, load?: name | \"*\"}"),
        CommandSpec::new("property.lineweight", "Lineweight...", run_lweight).menu(&["Format", "Lineweight..."]).alias(&["lw", "lineweight"]).params("{lineweight: {kind: byLayer|byBlock|default} | {kind: width, width: integer (hundredths of a millimetre, 0 to 211)}}"),
        CommandSpec::new("property.linetypeScale", "Linetype Scale", run_ltscale).alias(&["lts"]).params("{scale}"),
        CommandSpec::new("file.setUnits", "Units...", run_units).menu(&["Format", "Units..."]).alias(&["un"]).params("{lunits?: 1..5, luprec?: 0..8, aunits?: 0..4, auprec?: 0..8, insunits?}"),
        CommandSpec::new("file.setLimits", "Drawing Limits", run_limits).menu(&["Format", "Drawing Limits"]).params("{min: [x,y], max: [x,y]}"),
        CommandSpec::new("textStyle.open", "Text Style...", run_style)
            .menu(&["Format", "Text Style..."])
            .alias(&["st"])
            .params("{name, fontFamily?, bigFont?, height?, widthFactor?, oblique? (degrees), backwards?, upsideDown?, vertical?, annotative?, current?} → styles"),
        CommandSpec::new("textStyle.list", "List Text Styles", run_style_list).params("{} → text styles").noundo(),
        CommandSpec::new("textStyle.rename", "Rename Text Style", run_style_rename).params("{from, to}"),
        CommandSpec::new("textStyle.delete", "Delete Text Style", run_style_delete).params("{name} (not Standard, the current style or one in use)"),
        CommandSpec::new("textStyle.setCurrent", "Set Current Text Style", run_style_current).params("{name}"),
        CommandSpec::new("dimensionStyle.open", "Dimension Style...", run_dimstyle)
            .menu(&["Format", "Dimension Style..."])
            .alias(&["d", "dst", "ddim"])
            .params(DIMSTYLE_PARAMS),
        CommandSpec::new("dimensionStyle.openManager", "Dimension Style...", run_dimstyle).menu(&["Dimension", "Dimension Style..."]).params(DIMSTYLE_PARAMS),
        CommandSpec::new("dimensionStyle.list", "List Dimension Styles", run_dimstyle_list).params("{name?} → styles (with all variables for `name`)").noundo(),
        CommandSpec::new("dimensionStyle.rename", "Rename Dimension Style", run_dimstyle_rename).params("{from, to}"),
        CommandSpec::new("dimensionStyle.delete", "Delete Dimension Style", run_dimstyle_delete).params("{name} (not Standard, the current style or one in use)"),
        CommandSpec::new("dimensionStyle.setCurrent", "Set Current Dimension Style", run_dimstyle_current).params("{name}"),
        CommandSpec::new("dimensionStyle.override", "Dimension Style Override", dim_override)
            .params("{ids?, …any dimension style field as its own key with its value (tickSize, arrowBlock), clear?: bool} (per-dimension overrides)"),
        CommandSpec::new("tableStyle.open", "Table Style...", run_tablestyle)
            .menu(&["Format", "Table Style..."])
            .alias(&["ts"])
            .params("{name, textHeight?, margin?, title?, header?, current?} → styles"),
        CommandSpec::new("multileaderStyle.open", "Multileader Style...", run_mleaderstyle)
            .menu(&["Format", "Multileader Style..."])
            .alias(&["mls"])
            .params("{name, arrowSize?, textHeight?, landingGap?, dogleg?, textStyle?, current?} → styles"),
        CommandSpec::new("point.style", "Point Style...", run_ptype).menu(&["Format", "Point Style..."]).params("{pdmode, pdsize}"),
        CommandSpec::new("namedObject.rename", "Rename...", run_rename)
            .menu(&["Format", "Rename..."])
            .alias(&["ren", "-rename"])
            .params("{table: layer|linetype|style|dimstyle|block|mleaderstyle|tablestyle|view|ucs, from, to}")
            .interactive(|_| Ok(Box::new(rename::RenameM::default()))),
    ]
}

pub(super) fn entity_props(d: &kition_cad_doc::Drawing, e: &kition_cad_doc::Entity) -> Value {
    let mut v = json!({
        "id": e.handle.hex(),
        "kind": e.kind.kind_name(),
        "layer": e.common.layer,
        "color": color_json(e.common.color),
        "linetype": e.common.linetype,
        "lineweight": super::lineweight_json(e.common.lineweight),
        "ltscale": e.common.ltscale,
        "opacity": opacity_value(e.common.transparency),
        "hidden": !e.common.visible,
    });
    let geo = serde_json::to_value(&e.kind).unwrap_or(Value::Null);
    if let (Some(o), Some(g)) = (v.as_object_mut(), geo.as_object()) {
        o.insert("geometry".into(), Value::Object(g.clone()));
        let b = kition_cad_doc::entity_bounds(d, e, 0);
        if !b.is_empty() {
            // The rectangle around the object, read only (`area` is an area).
            o.insert("extents".into(), json!({ "x": b.min.x, "y": b.min.y, "width": b.width(), "height": b.height() }));
        }
        match &e.kind {
            EntityKind::Line(l) => {
                o.insert("length".into(), json!(l.a.xy().dist(l.b.xy())));
                o.insert("angle".into(), json!(l.a.xy().angle_to(l.b.xy()).to_degrees()));
            }
            EntityKind::Circle(c) => {
                o.insert("diameter".into(), json!(c.radius * 2.0));
                o.insert("circumference".into(), json!(c.radius * kition_cad_geom::TAU));
                o.insert("area".into(), json!(c.radius * c.radius * kition_cad_geom::PI));
            }
            EntityKind::Arc(a) => {
                o.insert("arcLength".into(), json!(a.radius * kition_cad_geom::ccw_sweep(a.start, a.end)));
                o.insert("totalAngle".into(), json!(kition_cad_geom::ccw_sweep(a.start, a.end).to_degrees()));
            }
            EntityKind::LwPolyline(p) => {
                let pl = kition_cad_geom::Polyline { vertices: p.vertices.clone(), closed: p.closed };
                o.insert("length".into(), json!(pl.len()));
                if p.closed {
                    o.insert("area".into(), json!(pl.area().abs()));
                }
            }
            _ => {}
        }
    }
    v
}

fn run_get(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    let d = s.doc()?;
    if hs.is_empty() {
        let h = &d.header;
        return Ok(json!({
            "selection": "No selection",
            "color": color_json(Color::from_aci(h.i64("CECOLOR", 256) as i16)),
            "layer": h.str("CLAYER", "0"),
            "linetype": h.str("CELTYPE", "ByLayer"),
            "ltscale": h.f64("CELTSCALE", 1.0),
            "lineweight": super::lineweight_json(Lineweight::from_dxf(h.i64("CELWEIGHT", -1) as i16)),
            "textStyle": h.str("TEXTSTYLE", "Standard"),
            "dimStyle": h.str("DIMSTYLE", "Standard"),
            "textHeight": h.f64("TEXTSIZE", 0.2),
        }));
    }
    let ents: Vec<Value> = hs.iter().filter_map(|h| d.entity(*h).map(|e| entity_props(d, e))).collect();
    Ok(json!({ "count": ents.len(), "objects": ents }))
}

/// An entity's opacity as the drawing stores it, the form `object.setProperties` takes.
pub(crate) fn opacity_value(t: Transparency) -> Value {
    serde_json::to_value(t).unwrap_or(Value::Null)
}

/// An opacity in its stored form; a refusal names the forms there are.
pub(super) fn parse_opacity(cmd: &str, v: &Value) -> Result<Transparency> {
    serde_json::from_value(v.clone()).map_err(|why| {
        bad(
            cmd,
            format!(
                "`opacity` is {v} ({why}): write {{\"kind\": \"byLayer\"}}, {{\"kind\": \"byBlock\"}} or {{\"kind\": \"amount\", \"amount\": 0.1 to 1}} (1 opaque)"
            ),
        )
    })
}

fn set_xy(p: &mut Vec3, v: &Value) {
    if let Some(q) = point_value(v) {
        p.x = q.x;
        p.y = q.y;
    }
}

/// The members `object.setProperties` writes on an object of `kind` besides the look every object
/// has; a member none of the objects has is refused ([`check_set`]).
fn members_of(kind: &EntityKind) -> &'static [&'static str] {
    match kind {
        EntityKind::Line(_) => &["start", "end", "length", "angle"],
        EntityKind::Circle(_) => &["center", "radius", "diameter", "circumference", "area"],
        EntityKind::Arc(_) => &["center", "radius", "startAngle", "endAngle"],
        EntityKind::Text(_) | EntityKind::AttDef(_) => &["text", "height", "rotation", "widthFactor", "position"],
        EntityKind::MText(_) => &["text", "height", "width", "rotation", "position"],
        EntityKind::LwPolyline(_) => &["width", "closed", "vertex", "vertexAt"],
        EntityKind::Ellipse(_) => &["center"],
        EntityKind::Point(_) => &["position"],
        EntityKind::Insert(_) => &["position", "rotation", "scale"],
        EntityKind::Dimension(_) => &["textOverride", "dimStyle"],
        EntityKind::Hatch(_) => &["pattern", "scale", "angle"],
        _ => &[],
    }
}

/// The members every object takes, and the call's own (`ids`, `id`).
const LOOK: &[&str] = &["ids", "id", "layer", "color", "linetype", "lineweight", "ltscale", "opacity", "hidden"];

/// Refuses, before anything changes, a member of an `object.setProperties` call that would not be
/// written as given: a value in another form (`start: [7]`, `height: "2"`), one out of its range
/// (`ltscale: -2`, `radius: 0`), or a member none of the objects `kinds` has (`radius` for a
/// line). Each refusal names the member, what it received and what to write.
fn check_set(p: &Value, kinds: &[&EntityKind]) -> Result<()> {
    const CMD: &str = "object.setProperties";
    let Some(members) = p.as_object() else { return Ok(()) };
    for (key, v) in members.iter().filter(|(_, v)| !v.is_null()) {
        let key = key.as_str();
        let number = || v.as_f64().filter(|x| x.is_finite());
        let wrong = |write: &str| Err(bad(CMD, format!("`{key}` is {v}: write {write}")));
        let hatch = kinds.iter().any(|k| matches!(k, EntityKind::Hatch(_)));
        match key {
            "start" | "end" | "center" | "position" | "vertexAt" if point_value(v).is_none() => return wrong("a point [x, y], such as [10, 20]"),
            "ltscale" | "radius" | "diameter" | "circumference" | "area" | "height" | "widthFactor" if !number().is_some_and(|x| x > 0.0) => {
                return wrong("a number above 0");
            }
            "length" if !number().is_some_and(|x| x > 0.0 && x < 1e15) => return wrong("a length above 0"),
            "width" if !number().is_some_and(|x| x >= 0.0) => return wrong("a number, 0 or above"),
            "scale" if hatch && !number().is_some_and(|x| x > 0.0) => return wrong("a number above 0 (a hatch pattern's scale)"),
            "scale" if !number().is_some_and(|x| x != 0.0) => {
                return wrong("a number other than 0 (a block reference's scale; below 0 mirrors it)");
            }
            "angle" | "startAngle" | "endAngle" | "rotation" if number().is_none() => return wrong("a number of degrees"),
            "text" | "textOverride" | "pattern" | "layer" | "linetype" | "dimStyle" if !v.is_string() => return wrong("a string"),
            "closed" if !v.is_boolean() => return wrong("true or false"),
            _ => {}
        }
        if !kinds.is_empty() && !LOOK.contains(&key) && !kinds.iter().any(|kind| members_of(kind).contains(&key)) {
            let mut names: Vec<&str> = kinds.iter().map(|kind| kind.type_name()).collect();
            names.sort_unstable();
            names.dedup();
            return Err(bad(
                CMD,
                format!(
                    "`{key}` is not a property of the objects given ({}): nothing was changed; object.describeProperties lists what they take",
                    names.join(", ")
                ),
            ));
        }
    }
    Ok(())
}

fn run_set(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    if hs.is_empty() {
        return Err(bad("object.setProperties", "nothing selected"));
    }
    let color = color_param("object.setProperties", p, "color")?;
    let transparency = p.get("opacity").map(|v| parse_opacity("object.setProperties", v)).transpose()?;
    let hidden = p
        .get("hidden")
        .map(|v| v.as_bool().ok_or_else(|| bad("object.setProperties", format!("`hidden` is {v}: write true or false"))))
        .transpose()?;
    let lw = p.get("lineweight").map(|v| super::lineweight_param("object.setProperties", "lineweight", v)).transpose()?;
    let d = s.doc_mut()?;
    if let Some(lt) = str_param(p, "linetype")
        && !["bylayer", "byblock"].contains(&lt.to_ascii_lowercase().as_str())
        && d.linetype(lt).is_none()
    {
        return Err(bad("object.setProperties", format!("linetype `{lt}` is not loaded")));
    }
    if let Some(l) = str_param(p, "layer") {
        d.ensure_layer(l);
    }
    let dim_style = str_param(p, "dimStyle")
        .map(|n| d.dim_style(n).map(|st| st.name.clone()).ok_or_else(|| bad("object.setProperties", format!("dimension style `{n}` not found"))))
        .transpose()?;
    // A failed command leaves the drawing as it was (`Session::execute`), the layer made above too.
    let kinds: Vec<&EntityKind> = hs.iter().filter_map(|h| d.entity(*h)).map(|e| &e.kind).collect();
    check_set(p, &kinds)?;
    // `vertex` with `vertexAt` moves one polyline vertex; one without the other is refused.
    let vertex = match (p.get("vertex"), p.get("vertexAt")) {
        (None, None) => None,
        (Some(v), Some(at)) => {
            if point_value(at).is_none_or(|q| !q.is_finite()) {
                return Err(bad("object.setProperties", "`vertexAt` must be a point [x, y]"));
            }
            Some(
                v.as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| bad("object.setProperties", "`vertex` must be a vertex number from 0"))?,
            )
        }
        _ => return Err(bad("object.setProperties", "`vertex` and `vertexAt` go together")),
    };
    if let Some(index) = vertex {
        for h in &hs {
            if let Some(EntityKind::LwPolyline(pl)) = d.entity(*h).map(|e| &e.kind)
                && index >= pl.vertices.len()
            {
                return Err(bad("object.setProperties", format!("the polyline has no vertex {index} (it has {})", pl.vertices.len())));
            }
        }
    }
    for h in &hs {
        d.modify_entity(*h, |e| {
            if let Some(l) = str_param(p, "layer") {
                e.common.layer = l.to_string();
            }
            if let Some(c) = color {
                e.common.color = c;
            }
            if let Some(lt) = str_param(p, "linetype") {
                e.common.linetype = lt.to_string();
            }
            if let Some(w) = lw {
                e.common.lineweight = w;
            }
            if let Some(x) = p.get("ltscale").and_then(Value::as_f64).filter(|x| *x > 0.0) {
                e.common.ltscale = x;
            }
            if let Some(t) = transparency {
                e.common.transparency = t;
            }
            if let Some(h) = hidden {
                e.common.visible = !h;
            }
            let num = |k: &str| p.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
            match &mut e.kind {
                EntityKind::Line(l) => {
                    if let Some(v) = p.get("start") {
                        set_xy(&mut l.a, v);
                    }
                    if let Some(v) = p.get("end") {
                        set_xy(&mut l.b, v);
                    }
                    // Length / angle keep the start point and move the end point.
                    let (a, b) = (l.a.xy(), l.b.xy());
                    let len = num("length").filter(|x| *x > 0.0 && *x < 1e15).unwrap_or_else(|| a.dist(b));
                    let ang = num("angle").map(f64::to_radians).unwrap_or_else(|| a.angle_to(b));
                    if num("length").is_some() || num("angle").is_some() {
                        let e = kition_cad_geom::Vec2::polar(a, len, ang);
                        if e.is_finite() {
                            l.b.x = e.x;
                            l.b.y = e.y;
                        }
                    }
                }
                EntityKind::Circle(c) => {
                    if let Some(v) = p.get("center") {
                        set_xy(&mut c.center, v);
                    }
                    if let Some(r) = num("radius").filter(|r| *r > 0.0) {
                        c.radius = r;
                    }
                    if let Some(dm) = num("diameter").filter(|r| *r > 0.0) {
                        c.radius = dm / 2.0;
                    }
                    if let Some(cf) = num("circumference").filter(|x| *x > 0.0) {
                        c.radius = cf / kition_cad_geom::TAU;
                    }
                    if let Some(a) = num("area").filter(|x| *x > 0.0) {
                        c.radius = (a / kition_cad_geom::PI).sqrt();
                    }
                }
                EntityKind::Arc(a) => {
                    if let Some(v) = p.get("center") {
                        set_xy(&mut a.center, v);
                    }
                    if let Some(r) = num("radius").filter(|r| *r > 0.0) {
                        a.radius = r;
                    }
                    if let Some(x) = num("startAngle") {
                        a.start = kition_cad_geom::norm_angle(x.to_radians());
                    }
                    if let Some(x) = num("endAngle") {
                        a.end = kition_cad_geom::norm_angle(x.to_radians());
                    }
                }
                // An attribute definition's text as a text's.
                EntityKind::Text(t) | EntityKind::AttDef(kition_cad_doc::Attrib { text: t, .. }) => {
                    if let Some(v) = str_param(p, "text") {
                        t.value = v.to_string();
                    }
                    if let Some(x) = num("height").filter(|x| *x > 0.0) {
                        t.height = x;
                    }
                    if let Some(x) = num("rotation") {
                        t.rotation = x.to_radians();
                    }
                    if let Some(x) = num("widthFactor").filter(|x| *x > 0.0) {
                        t.width_factor = x;
                    }
                    // The position is the point the text is placed by: moving it moves the text.
                    if let Some(to) = p.get("position").and_then(point_value) {
                        let d = to - t.justify_point();
                        for q in std::iter::once(&mut t.insert).chain(t.align_pt.as_mut()) {
                            q.x += d.x;
                            q.y += d.y;
                        }
                    }
                }
                EntityKind::MText(t) => {
                    if let Some(v) = str_param(p, "text") {
                        t.contents = v.replace('\n', "\\P");
                    }
                    if let Some(x) = num("height").filter(|x| *x > 0.0) {
                        t.height = x;
                    }
                    if let Some(x) = num("width").filter(|x| *x >= 0.0) {
                        t.width = x;
                    }
                    if let Some(x) = num("rotation") {
                        t.rotation = x.to_radians();
                    }
                    if let Some(v) = p.get("position") {
                        set_xy(&mut t.insert, v);
                    }
                }
                EntityKind::LwPolyline(pl) => {
                    if let Some(x) = num("width").filter(|x| *x >= 0.0) {
                        pl.const_width = x;
                    }
                    if let Some(c) = p.get("closed").and_then(Value::as_bool) {
                        pl.closed = c;
                    }
                    // One vertex moved: `vertex` (from 0) to `vertexAt`; the others stay.
                    if let (Some(index), Some(to)) = (vertex, p.get("vertexAt").and_then(point_value))
                        && let Some(v) = pl.vertices.get_mut(index)
                    {
                        v.p = to;
                    }
                }
                EntityKind::Ellipse(el) => {
                    if let Some(v) = p.get("center") {
                        set_xy(&mut el.center, v);
                    }
                }
                EntityKind::Point(pt) => {
                    if let Some(v) = p.get("position") {
                        set_xy(&mut pt.p, v);
                    }
                }
                EntityKind::Insert(i) => {
                    // The insertion point moves the reference with its attributes.
                    if let Some(to) = p.get("position").and_then(point_value) {
                        let d = to - i.insert.xy();
                        i.insert.x = to.x;
                        i.insert.y = to.y;
                        for a in &mut i.attribs {
                            for q in std::iter::once(&mut a.text.insert).chain(a.text.align_pt.as_mut()) {
                                q.x += d.x;
                                q.y += d.y;
                            }
                        }
                    }
                    if let Some(x) = num("rotation") {
                        i.rotation = x.to_radians();
                    }
                    if let Some(x) = num("scale").filter(|x| *x != 0.0) {
                        i.scale = Vec3::new(x, x, x);
                    }
                }
                EntityKind::Dimension(dm) => {
                    if let Some(v) = str_param(p, "textOverride") {
                        dm.text = v.to_string();
                        dm.block = None;
                    }
                    if let Some(st) = &dim_style {
                        dm.style.clone_from(st);
                        dm.block = None;
                    }
                }
                EntityKind::Hatch(h) => {
                    if let Some(v) = str_param(p, "pattern") {
                        h.pattern = v.to_ascii_uppercase();
                        h.solid = h.pattern == "SOLID";
                        if !h.solid {
                            // A named pattern replaces the gradient fill; the renderer draws the gradient first when it is set.
                            h.gradient = None;
                        }
                    }
                    if let Some(x) = num("scale").filter(|x| *x > 0.0) {
                        h.scale = x;
                    }
                    if let Some(x) = num("angle") {
                        h.angle = x.to_radians();
                    }
                }
                _ => {}
            }
        })?;
    }
    Ok(json!({ "changed": hs.len() }))
}

fn run_matchprop(s: &mut Session, p: &Value) -> Result<Value> {
    let src = p
        .get("source")
        .and_then(Value::as_str)
        .and_then(kition_cad_doc::Handle::parse_hex)
        .ok_or_else(|| bad("object.matchProperties", "`source` is required"))?;
    let tg: Vec<kition_cad_doc::Handle> = p
        .get("ids")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().and_then(kition_cad_doc::Handle::parse_hex)).collect())
        .unwrap_or_default();
    let d = s.doc_mut()?;
    let c = d.entity(src).map(|e| e.common.clone()).ok_or_else(|| bad("object.matchProperties", "no such source"))?;
    for h in &tg {
        d.modify_entity(*h, |e| {
            e.common.layer = c.layer.clone();
            e.common.color = c.color;
            e.common.linetype = c.linetype.clone();
            e.common.lineweight = c.lineweight;
            e.common.ltscale = c.ltscale;
            e.common.transparency = c.transparency;
        })?;
    }
    Ok(json!({ "changed": tg.len() }))
}

fn run_color(s: &mut Session, p: &Value) -> Result<Value> {
    let c = color_param("property.color", p, "color")?
        .ok_or_else(|| bad("property.color", format!("`color` is required: {}", kition_cad_color::COLOR_FORMS)))?;
    let d = s.doc_mut()?;
    match c {
        Color::True(rgb) => {
            d.header.set_i64("CECOLOR", i64::from(kition_cad_color::nearest_aci(rgb)));
            d.header.set_i64("CECOLOR_RGB", i64::from(rgb.to_u32()));
        }
        other => {
            d.header.set_i64("CECOLOR", i64::from(other.to_aci()));
            d.header.vars.remove("CECOLOR_RGB");
        }
    }
    ok()
}

fn run_linetype(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.doc_mut()?;
    if let Some(load) = str_param(p, "load") {
        let lib = kition_cad_doc::library::standard_linetypes_for(d);
        let mut n = 0;
        for lt in lib {
            if (load == "*" || lt.name.eq_ignore_ascii_case(load)) && d.linetype(&lt.name).is_none() {
                d.linetypes.push(lt);
                n += 1;
            }
        }
        if n == 0 && load != "*" && d.linetype(load).is_none() {
            return Err(bad("property.linetype", format!("linetype `{load}` not found in the library")));
        }
    }
    if let Some(cur) = str_param(p, "current") {
        if !["bylayer", "byblock"].contains(&cur.to_ascii_lowercase().as_str()) && d.linetype(cur).is_none() {
            return Err(bad("property.linetype", format!("linetype `{cur}` is not loaded")));
        }
        d.header.set_str("CELTYPE", cur);
    }
    Ok(
        json!({ "loaded": d.linetypes.iter().map(|l| json!({"name": l.name, "description": l.description})).collect::<Vec<_>>(), "library": kition_cad_doc::library::standard_linetypes().iter().map(|l| l.name.clone()).collect::<Vec<_>>() }),
    )
}

fn run_lweight(s: &mut Session, p: &Value) -> Result<Value> {
    let v = p.get("lineweight").ok_or_else(|| bad("property.lineweight", format!("`lineweight` is required: write {}", super::LINEWEIGHT_FORMS)))?;
    let w = super::lineweight_param("property.lineweight", "lineweight", v)?;
    s.doc_mut()?.header.set_i64("CELWEIGHT", i64::from(w.to_dxf()));
    ok()
}

fn run_ltscale(s: &mut Session, p: &Value) -> Result<Value> {
    let v = f64_req("property.linetypeScale", p, "scale")?;
    if v <= 0.0 {
        return Err(bad("property.linetypeScale", "scale must be positive"));
    }
    s.doc_mut()?.header.set_f64("LTSCALE", v);
    Ok(json!({ "message": "Regenerating model." }))
}

fn run_units(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.doc_mut()?;
    for (k, lo, hi) in [("lunits", 1, 5), ("luprec", 0, 8), ("aunits", 0, 4), ("auprec", 0, 8), ("insunits", 0, 24)] {
        if let Some(v) = p.get(k).and_then(Value::as_i64) {
            d.header.set_i64(&k.to_ascii_uppercase(), v.clamp(lo, hi));
        }
    }
    let h = &d.header;
    Ok(
        json!({ "lunits": h.i64("LUNITS", 2), "luprec": h.i64("LUPREC", 4), "aunits": h.i64("AUNITS", 0), "auprec": h.i64("AUPREC", 0), "insunits": h.i64("INSUNITS", 1) }),
    )
}

fn run_limits(s: &mut Session, p: &Value) -> Result<Value> {
    let a = point_req("file.setLimits", p, "min")?;
    let b = point_req("file.setLimits", p, "max")?;
    let d = s.doc_mut()?;
    d.header.set("LIMMIN", kition_cad_doc::HVal::Point(a.to3(0.0)));
    d.header.set("LIMMAX", kition_cad_doc::HVal::Point(b.to3(0.0)));
    ok()
}

fn style_json(st: &kition_cad_doc::TextStyle, current: &str) -> Value {
    json!({
        "name": st.name,
        "fontFamily": st.font,
        "bigFont": st.big_font,
        "height": st.height,
        "widthFactor": st.width_factor,
        "oblique": st.oblique.to_degrees(),
        "backwards": st.backwards,
        "upsideDown": st.upside_down,
        "vertical": st.vertical,
        "annotative": st.annotative,
        "current": st.name.eq_ignore_ascii_case(current),
        "trueType": kition_cad_fonts::TextFont::resolve(&st.font).is_outline() || kition_cad_fonts::ttf::is_known(&st.font),
    })
}

fn styles_json(d: &kition_cad_doc::Drawing) -> Value {
    let cur = d.header.str("TEXTSTYLE", "Standard");
    json!({ "current": cur, "styles": d.text_styles.iter().map(|t| style_json(t, &cur)).collect::<Vec<_>>() })
}

fn run_style(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("textStyle.open", "`name` is required"))?.trim().to_string();
    if name.is_empty() || name.len() > 255 {
        return Err(bad("textStyle.open", "bad style name"));
    }
    let d = s.doc_mut()?;
    let idx = match d.text_styles.iter().position(|t| t.name.eq_ignore_ascii_case(&name)) {
        Some(i) => i,
        None => {
            d.text_styles.push(kition_cad_doc::TextStyle { name: name.clone(), ..Default::default() });
            d.text_styles.len() - 1
        }
    };
    let num = |k: &str| p.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    if let Some(st) = d.text_styles.get_mut(idx) {
        if let Some(f) = str_param(p, "fontFamily").map(str::trim).filter(|f| !f.is_empty()) {
            st.font = f.to_string();
        }
        if let Some(f) = str_param(p, "bigFont") {
            st.big_font = f.to_string();
        }
        if let Some(h) = num("height").filter(|h| *h >= 0.0) {
            st.height = h;
        }
        if let Some(w) = num("widthFactor").filter(|w| *w > 0.0 && *w <= 100.0) {
            st.width_factor = w;
        }
        if let Some(o) = num("oblique").filter(|o| o.abs() <= 85.0) {
            st.oblique = o.to_radians();
        }
        for (k, slot) in [
            ("backwards", &mut st.backwards),
            ("upsideDown", &mut st.upside_down),
            ("vertical", &mut st.vertical),
            ("annotative", &mut st.annotative),
        ] {
            if let Some(b) = p.get(k).and_then(Value::as_bool) {
                *slot = b;
            }
        }
    }
    if bool_or(p, "current", true) {
        d.header.set_str("TEXTSTYLE", &name);
    }
    Ok(styles_json(d))
}

fn run_style_list(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(styles_json(s.doc()?))
}

fn run_style_current(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("textStyle.setCurrent", "`name` is required"))?;
    let d = s.doc_mut()?;
    let n = d.text_style(name).map(|t| t.name.clone()).ok_or_else(|| bad("textStyle.setCurrent", format!("no text style `{name}`")))?;
    d.header.set_str("TEXTSTYLE", &n);
    ok()
}

/// Text style names used by entities (in model, paper spaces and blocks) and dimension styles.
pub(super) fn text_styles_in_use(d: &kition_cad_doc::Drawing) -> Vec<String> {
    let mut out: Vec<String> = d.dim_styles.iter().map(|s| s.text_style.clone()).collect();
    out.extend(d.mleader_styles.iter().map(|s| s.text_style.clone()));
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).chain(d.blocks.values().map(|b| &b.entities));
    for st in stores {
        for e in st.iter() {
            match &e.kind {
                EntityKind::Text(t) => out.push(t.style.clone()),
                EntityKind::MText(t) => out.push(t.style.clone()),
                EntityKind::AttDef(a) => out.push(a.text.style.clone()),
                EntityKind::Insert(i) => out.extend(i.attribs.iter().map(|a| a.text.style.clone())),
                EntityKind::MLeader(m) => out.extend(m.text.iter().map(|t| t.style.clone())),
                _ => {}
            }
        }
    }
    out
}

fn run_style_rename(s: &mut Session, p: &Value) -> Result<Value> {
    let from = str_param(p, "from").ok_or_else(|| bad("textStyle.rename", "`from` is required"))?.to_string();
    let to = str_param(p, "to").map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad("textStyle.rename", "`to` is required"))?.to_string();
    let d = s.doc_mut()?;
    if from.eq_ignore_ascii_case("Standard") {
        return Err(bad("textStyle.rename", "the Standard style cannot be renamed"));
    }
    if d.text_style(&to).is_some() && !to.eq_ignore_ascii_case(&from) {
        return Err(bad("textStyle.rename", format!("a text style `{to}` already exists")));
    }
    let st = d.text_styles.iter_mut().find(|t| t.name.eq_ignore_ascii_case(&from)).ok_or_else(|| bad("textStyle.rename", "no such style"))?;
    let old = st.name.clone();
    st.name = to.clone();
    d.rename_record_id("textstyle", &old, &to);
    // References follow the new name.
    let fix = |n: &mut String| {
        if n.eq_ignore_ascii_case(&from) {
            *n = to.clone();
        }
    };
    if d.header.str("TEXTSTYLE", "Standard").eq_ignore_ascii_case(&from) {
        d.header.set_str("TEXTSTYLE", &to);
    }
    d.dim_styles.iter_mut().for_each(|x| fix(&mut x.text_style));
    d.mleader_styles.iter_mut().for_each(|x| fix(&mut x.text_style));
    let uses = |kind: &EntityKind| match kind {
        EntityKind::Text(t) => t.style.eq_ignore_ascii_case(&from),
        EntityKind::MText(t) => t.style.eq_ignore_ascii_case(&from),
        EntityKind::AttDef(a) => a.text.style.eq_ignore_ascii_case(&from),
        EntityKind::Insert(i) => i.attribs.iter().any(|a| a.text.style.eq_ignore_ascii_case(&from)),
        EntityKind::MLeader(m) => m.text.as_ref().is_some_and(|t| t.style.eq_ignore_ascii_case(&from)),
        _ => false,
    };
    let stores = std::iter::once(&mut d.model)
        .chain(d.layouts.iter_mut().map(|l| &mut l.entities))
        .chain(d.blocks.values_mut().filter(|b| b.entities.iter().any(|e| uses(&e.kind))).map(|b| &mut std::sync::Arc::make_mut(b).entities));
    for store in stores {
        let hs: Vec<_> = store.iter().filter(|e| uses(&e.kind)).map(|e| e.handle).collect();
        for h in hs {
            store.modify(h, |e| match &mut e.kind {
                EntityKind::Text(t) => fix(&mut t.style),
                EntityKind::MText(t) => fix(&mut t.style),
                EntityKind::AttDef(a) => fix(&mut a.text.style),
                EntityKind::Insert(i) => i.attribs.iter_mut().for_each(|a| fix(&mut a.text.style)),
                EntityKind::MLeader(m) => m.text.iter_mut().for_each(|t| fix(&mut t.style)),
                _ => {}
            });
        }
    }
    Ok(styles_json(d))
}

fn run_style_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("textStyle.delete", "`name` is required"))?.to_string();
    let d = s.doc_mut()?;
    if name.eq_ignore_ascii_case("Standard") {
        return Err(bad("textStyle.delete", "the Standard style cannot be deleted"));
    }
    if d.header.str("TEXTSTYLE", "Standard").eq_ignore_ascii_case(&name) {
        return Err(bad("textStyle.delete", "the current text style cannot be deleted"));
    }
    if text_styles_in_use(d).iter().any(|n| n.eq_ignore_ascii_case(&name)) {
        return Err(bad("textStyle.delete", format!("text style `{name}` is in use")));
    }
    let before = d.text_styles.len();
    d.text_styles.retain(|t| !t.name.eq_ignore_ascii_case(&name));
    if d.text_styles.len() == before {
        return Err(bad("textStyle.delete", format!("no text style `{name}`")));
    }
    Ok(styles_json(d))
}

fn dimstyles_json(d: &kition_cad_doc::Drawing) -> Value {
    json!({ "current": d.header.str("DIMSTYLE", "Standard"), "styles": d.dim_styles.iter().map(|s| s.name.clone()).collect::<Vec<_>>() })
}

/// The dimension style fields a command's parameters set, by their stored names (`tickSize`,
/// `arrowBlock`), and the keys that name no field. A DIM* system variable name is refused with
/// the field it stands for: it is a name for `variable.set`, not a parameter.
pub(super) fn style_fields(
    command: &str,
    src: &serde_json::Map<String, Value>,
    own: &[&str],
) -> Result<(serde_json::Map<String, Value>, Vec<String>)> {
    let mut fields = serde_json::Map::new();
    let mut unknown = Vec::new();
    for (k, v) in src.iter().filter(|(k, _)| !own.contains(&k.as_str())) {
        match kition_cad_doc::DimStyle::field(k).filter(|f| *f != "name") {
            Some(f) => {
                if v.is_number() && matches!(f, "dimLineColor" | "extLineColor" | "textColor") {
                    return Err(bad(
                        command,
                        format!(
                            "`{f}` is a colour: write {{\"index\": {v}}}, {{\"rgb\": \"#RRGGBB\"}}, {{\"byLayer\": true}} or {{\"byBlock\": true}}, not {v}"
                        ),
                    ));
                }
                if let Some(words) = kition_cad_doc::DimStyle::words(f)
                    && !v.as_str().is_some_and(|w| words.iter().any(|(_, x)| *x == w))
                {
                    let words: Vec<&str> = words.iter().map(|(_, w)| *w).collect();
                    return Err(bad(command, format!("`{f}` is {v}: write one of {}", words.join(", "))));
                }
                if let Some(words) = kition_cad_doc::DimStyle::flag_words(f)
                    && !v.as_array().is_some_and(|l| l.iter().all(|w| w.as_str().is_some_and(|w| words.iter().any(|(_, x)| *x == w))))
                {
                    let words: Vec<&str> = words.iter().map(|(_, w)| *w).collect();
                    return Err(bad(command, format!("`{f}` is {v}: write an array of {}", words.join(", "))));
                }
                fields.insert(f.to_string(), v.clone());
            }
            None => match kition_cad_doc::DimStyle::variable_field(k) {
                Some(f) => return Err(bad(command, format!("`{k}` is a system variable, not a parameter: write the dimension style field `{f}`"))),
                None => unknown.push(k.clone()),
            },
        }
    }
    Ok((fields, unknown))
}

fn run_dimstyle(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("dimensionStyle.open", "`name` is required"))?.trim().to_string();
    if name.is_empty() || name.len() > 255 {
        return Err(bad("dimensionStyle.open", "bad style name"));
    }
    let d = s.doc_mut()?;
    let base = d.dim_style(&d.header.str("DIMSTYLE", "Standard")).cloned().unwrap_or_default();
    let idx = match d.dim_styles.iter().position(|t| t.name.eq_ignore_ascii_case(&name)) {
        Some(i) => i,
        None => {
            d.dim_styles.push(kition_cad_doc::DimStyle { name: name.clone(), ..base });
            d.dim_styles.len() - 1
        }
    };
    let mut rejected = Vec::new();
    if let (Some(st), Some(src)) = (d.dim_styles.get_mut(idx), p.as_object()) {
        let (fields, unknown) = style_fields("dimensionStyle.open", src, &["name", "current"])?;
        rejected = unknown;
        rejected.extend(st.apply_fields(&fields));
    }
    if bool_or(p, "current", true) {
        d.header.set_str("DIMSTYLE", &name);
    }
    // Editing or making the current style current clears the SETVAR overrides.
    if d.header.str("DIMSTYLE", "Standard").eq_ignore_ascii_case(&name) {
        d.sync_dim_vars();
    }
    let mut out = dimstyles_json(d);
    if !rejected.is_empty()
        && let Some(o) = out.as_object_mut()
    {
        o.insert("ignored".into(), json!(rejected));
    }
    Ok(out)
}

fn run_dimstyle_list(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.doc()?;
    let mut out = dimstyles_json(d);
    if let Some(n) = str_param(p, "name") {
        let st = d.dim_style(n).ok_or_else(|| bad("dimensionStyle.list", format!("no dimension style `{n}`")))?;
        if let Some(o) = out.as_object_mut() {
            o.insert("style".into(), serde_json::to_value(st).unwrap_or(Value::Null));
        }
    }
    Ok(out)
}

fn run_dimstyle_current(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("dimensionStyle.setCurrent", "`name` is required"))?;
    let d = s.doc_mut()?;
    let n = d.dim_style(name).map(|t| t.name.clone()).ok_or_else(|| bad("dimensionStyle.setCurrent", format!("no dimension style `{name}`")))?;
    d.header.set_str("DIMSTYLE", &n);
    d.sync_dim_vars();
    Ok(dimstyles_json(d))
}

fn uses_dim_style(kind: &EntityKind, name: &str) -> bool {
    match kind {
        EntityKind::Dimension(dm) => dm.style.eq_ignore_ascii_case(name),
        EntityKind::Leader(l) => l.style.eq_ignore_ascii_case(name),
        _ => false,
    }
}

fn dims_using(d: &kition_cad_doc::Drawing, name: &str) -> Vec<kition_cad_doc::Handle> {
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).chain(d.blocks.values().map(|b| &b.entities));
    stores.flat_map(|st| st.iter().filter(|e| uses_dim_style(&e.kind, name)).map(|e| e.handle)).collect()
}

/// Eligibility consumed by record deletion and freezing. Keep usage resolution shared with
/// the handlers, including references in block definitions and auxiliary style records.
pub fn record_eligibility(d: &kition_cad_doc::Drawing) -> Value {
    let used_text: std::collections::BTreeSet<_> = text_styles_in_use(d).into_iter().map(|name| name.to_ascii_lowercase()).collect();
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).chain(d.blocks.values().map(|b| &b.entities));
    let used_dim: std::collections::BTreeSet<_> = stores
        .flat_map(|store| store.iter())
        .filter_map(|entity| match &entity.kind {
            EntityKind::Dimension(dimension) => Some(dimension.style.to_ascii_lowercase()),
            EntityKind::Leader(leader) => Some(leader.style.to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    json!({
        "textStyleCanDelete": d.text_styles.iter().map(|s| (s.name.to_ascii_lowercase(),
            !s.name.eq_ignore_ascii_case("Standard")
            && !d.header.str("TEXTSTYLE", "Standard").eq_ignore_ascii_case(&s.name)
            && !used_text.contains(&s.name.to_ascii_lowercase()))).collect::<std::collections::BTreeMap<_, _>>(),
        "dimStyleCanDelete": d.dim_styles.iter().map(|s| (s.name.to_ascii_lowercase(),
            !s.name.eq_ignore_ascii_case("Standard")
            && !d.header.str("DIMSTYLE", "Standard").eq_ignore_ascii_case(&s.name)
            && !used_dim.contains(&s.name.to_ascii_lowercase()))).collect::<std::collections::BTreeMap<_, _>>(),
        "layerCanFreeze": d.layers.iter().map(|l| (l.name.to_ascii_lowercase(),
            !d.header.str("CLAYER", "0").eq_ignore_ascii_case(&l.name))).collect::<std::collections::BTreeMap<_, _>>(),
        "layoutCanDelete": d.layouts.len() > 1,
    })
}

fn run_dimstyle_rename(s: &mut Session, p: &Value) -> Result<Value> {
    let from = str_param(p, "from").ok_or_else(|| bad("dimensionStyle.rename", "`from` is required"))?.to_string();
    let to = str_param(p, "to").map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad("dimensionStyle.rename", "`to` is required"))?.to_string();
    let d = s.doc_mut()?;
    if from.eq_ignore_ascii_case("Standard") {
        return Err(bad("dimensionStyle.rename", "the Standard style cannot be renamed"));
    }
    if d.dim_style(&to).is_some() && !to.eq_ignore_ascii_case(&from) {
        return Err(bad("dimensionStyle.rename", format!("a dimension style `{to}` already exists")));
    }
    let st = d
        .dim_styles
        .iter_mut()
        .find(|t| t.name.eq_ignore_ascii_case(&from))
        .ok_or_else(|| bad("dimensionStyle.rename", "no such dimension style"))?;
    let old = st.name.clone();
    st.name = to.clone();
    d.rename_record_id("dimstyle", &old, &to);
    if d.header.str("DIMSTYLE", "Standard").eq_ignore_ascii_case(&from) {
        d.header.set_str("DIMSTYLE", &to);
    }
    let stores = std::iter::once(&mut d.model).chain(d.layouts.iter_mut().map(|l| &mut l.entities)).chain(
        d.blocks
            .values_mut()
            .filter(|b| b.entities.iter().any(|e| uses_dim_style(&e.kind, &from)))
            .map(|b| &mut std::sync::Arc::make_mut(b).entities),
    );
    for store in stores {
        let hs: Vec<_> = store.iter().filter(|e| uses_dim_style(&e.kind, &from)).map(|e| e.handle).collect();
        for h in hs {
            store.modify(h, |e| match &mut e.kind {
                EntityKind::Dimension(dm) => dm.style = to.clone(),
                EntityKind::Leader(l) => l.style = to.clone(),
                _ => {}
            });
        }
    }
    Ok(dimstyles_json(d))
}

fn run_dimstyle_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("dimensionStyle.delete", "`name` is required"))?.to_string();
    let d = s.doc_mut()?;
    if name.eq_ignore_ascii_case("Standard") {
        return Err(bad("dimensionStyle.delete", "the Standard style cannot be deleted"));
    }
    if d.header.str("DIMSTYLE", "Standard").eq_ignore_ascii_case(&name) {
        return Err(bad("dimensionStyle.delete", "the current dimension style cannot be deleted"));
    }
    if !dims_using(d, &name).is_empty() {
        return Err(bad("dimensionStyle.delete", format!("dimension style `{name}` is in use")));
    }
    let before = d.dim_styles.len();
    d.dim_styles.retain(|t| !t.name.eq_ignore_ascii_case(&name));
    if d.dim_styles.len() == before {
        return Err(bad("dimensionStyle.delete", format!("no dimension style `{name}`")));
    }
    Ok(dimstyles_json(d))
}

/// Per-dimension style overrides (DIMOVERRIDE): merge fields, or `clear` them.
pub(super) fn dim_override(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    let clear = bool_or(p, "clear", false);
    let empty = serde_json::Map::new();
    let (fields, mut rejected) = style_fields("dimension.override", p.as_object().unwrap_or(&empty), &["ids", "id", "clear"])?;
    // Validate against a scratch style; store the values as the style stores them (a colour as a
    // colour, a switch as a boolean, a count as an integer), whatever form they were typed in
    // (KitModel M28).
    let mut scratch = kition_cad_doc::DimStyle::default();
    let invalid = scratch.apply_fields(&fields);
    let stored = serde_json::to_value(&scratch).unwrap_or_default();
    let good: serde_json::Map<String, Value> =
        fields.keys().filter(|k| !invalid.contains(k)).filter_map(|f| Some((f.clone(), stored.get(f.as_str())?.clone()))).collect();
    rejected.extend(invalid);
    if !clear && good.is_empty() {
        return Err(bad("dimension.override", format!("no valid dimension style fields given (ignored: {})", rejected.join(", "))));
    }
    let d = s.doc_mut()?;
    let mut n = 0;
    for h in &hs {
        d.modify_entity(*h, |e| {
            if let EntityKind::Dimension(dm) = &mut e.kind {
                if clear {
                    dm.overrides.clear();
                }
                for (k, v) in &good {
                    dm.overrides.insert(k.clone(), v.clone());
                }
                dm.block = None;
                n += 1;
            }
        })?;
    }
    Ok(json!({ "changed": n, "ignored": rejected }))
}

fn run_tablestyle(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.doc_mut()?;
    if let Some(name) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
        let idx = match d.table_styles.iter().position(|t| t.name.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => {
                d.table_styles.push(kition_cad_doc::TableStyle { name: name.to_string(), ..Default::default() });
                d.table_styles.len() - 1
            }
        };
        if let Some(st) = d.table_styles.get_mut(idx) {
            if let Some(h) = p.get("textHeight").and_then(Value::as_f64).filter(|h| h.is_finite() && *h > 0.0) {
                st.text_height = h;
            }
            if let Some(m) = p.get("margin").and_then(Value::as_f64).filter(|h| h.is_finite() && *h >= 0.0) {
                st.margin = m;
            }
            if let Some(b) = p.get("title").and_then(Value::as_bool) {
                st.title = b;
            }
            if let Some(b) = p.get("header").and_then(Value::as_bool) {
                st.header = b;
            }
        }
        if bool_or(p, "current", true) {
            d.header.set_str("CTABLESTYLE", name);
        }
    }
    Ok(json!({ "current": d.header.str("CTABLESTYLE", "Standard"), "styles": serde_json::to_value(&d.table_styles).unwrap_or(Value::Null) }))
}

fn run_mleaderstyle(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.doc_mut()?;
    if let Some(name) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
        if let Some(t) = str_param(p, "textStyle")
            && d.text_style(t).is_none()
        {
            return Err(bad("multileaderStyle.open", format!("no text style `{t}`")));
        }
        let idx = match d.mleader_styles.iter().position(|t| t.name.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => {
                d.mleader_styles.push(kition_cad_doc::MLeaderStyle { name: name.to_string(), ..Default::default() });
                d.mleader_styles.len() - 1
            }
        };
        if let Some(st) = d.mleader_styles.get_mut(idx) {
            let num = |k: &str| p.get(k).and_then(Value::as_f64).filter(|h| h.is_finite() && *h >= 0.0);
            if let Some(v) = num("arrowSize") {
                st.arrow_size = v;
            }
            if let Some(v) = num("textHeight").filter(|v| *v > 0.0) {
                st.text_height = v;
            }
            if let Some(v) = num("landingGap") {
                st.landing_gap = v;
            }
            if let Some(v) = num("dogleg") {
                st.dogleg = v;
            }
            if let Some(t) = str_param(p, "textStyle") {
                st.text_style = t.to_string();
            }
        }
        if bool_or(p, "current", true) {
            d.header.set_str("CMLEADERSTYLE", name);
        }
    }
    Ok(json!({ "current": d.header.str("CMLEADERSTYLE", "Standard"), "styles": serde_json::to_value(&d.mleader_styles).unwrap_or(Value::Null) }))
}

fn run_ptype(s: &mut Session, p: &Value) -> Result<Value> {
    // PDMODE is a shape 0..=4 plus 32 (circle) and/or 64 (square).
    let mode = match p.get("pdmode") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .filter(|m| (0..=100).contains(m) && m & !96 <= 4)
                .ok_or_else(|| bad("point.style", "`pdmode` must be 0..4, plus 32 and/or 64"))?,
        ),
    };
    let d = s.doc_mut()?;
    if let Some(m) = mode {
        d.header.set_i64("PDMODE", m);
    }
    if let Some(z) = p.get("pdsize").and_then(Value::as_f64) {
        d.header.set_f64("PDSIZE", z);
    }
    ok()
}

fn run_rename(s: &mut Session, p: &Value) -> Result<Value> {
    let table = str_param(p, "table").unwrap_or("layer").to_ascii_lowercase();
    let from = str_param(p, "from").ok_or_else(|| bad("namedObject.rename", "`from` is required"))?.to_string();
    let to = str_param(p, "to").ok_or_else(|| bad("namedObject.rename", "`to` is required"))?.to_string();
    match table.as_str() {
        "layer" => {
            // The command body, not `execute`: RENAME records the one undo step.
            let set = find_command("layer.set").ok_or_else(|| bad("namedObject.rename", "no layer.set command"))?;
            (set.run)(s, &json!({ "name": from, "newName": to }))?;
        }
        "block" => rename::block(s, &from, &to)?,
        "mleaderstyle" | "multileaderstyle" => rename::simple(s, "mleaderstyle", &from, &to)?,
        "tablestyle" | "view" | "ucs" => rename::simple(s, &table, &from, &to)?,
        "style" | "textstyle" => {
            run_style_rename(s, &json!({ "from": from, "to": to }))?;
        }
        "dimstyle" => {
            run_dimstyle_rename(s, &json!({ "from": from, "to": to }))?;
        }
        "linetype" | "ltype" => {
            let d = s.doc_mut()?;
            if ["ByBlock", "ByLayer", "Continuous"].iter().any(|n| from.eq_ignore_ascii_case(n)) {
                return Err(bad("namedObject.rename", format!("the {from} linetype cannot be renamed")));
            }
            if d.linetype(&to).is_some() && !to.eq_ignore_ascii_case(&from) {
                return Err(bad("namedObject.rename", format!("a linetype `{to}` already exists")));
            }
            let st =
                d.linetypes.iter_mut().find(|t| t.name.eq_ignore_ascii_case(&from)).ok_or_else(|| bad("namedObject.rename", "no such linetype"))?;
            let old = st.name.clone();
            st.name = to.clone();
            d.rename_record_id("linetype", &old, &to);
            // References follow the new name.
            let fix = |n: &mut String| {
                if n.eq_ignore_ascii_case(&from) {
                    *n = to.clone();
                }
            };
            d.layers.iter_mut().for_each(|l| fix(&mut l.linetype));
            if d.header.str("CELTYPE", "ByLayer").eq_ignore_ascii_case(&from) {
                d.header.set_str("CELTYPE", &to);
            }
            let users = |st: &kition_cad_doc::EntityStore| -> Vec<kition_cad_doc::Handle> {
                st.iter().filter(|e| e.common.linetype.eq_ignore_ascii_case(&from)).map(|e| e.handle).collect()
            };
            let mut hs = users(&d.model);
            hs.extend(d.layouts.iter().flat_map(|l| users(&l.entities)));
            for h in hs {
                d.modify_entity(h, |e| fix(&mut e.common.linetype))?;
            }
            for block in d.blocks.values_mut() {
                let hs = users(&block.entities);
                if !hs.is_empty() {
                    let b = std::sync::Arc::make_mut(block);
                    for h in hs {
                        b.entities.modify(h, |e| fix(&mut e.common.linetype));
                    }
                }
            }
        }
        _ => return Err(bad("namedObject.rename", "unsupported table")),
    }
    ok()
}
