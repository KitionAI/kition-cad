//! An entity as an agent reads it (`object.query`): its typed id, its space and records by id,
//! points as arrays, "by layer" in one form, and its members by the names `object.set`,
//! `viewport.set` and the creates take (`start`/`end` of a line, `at` of a text or a reference,
//! `startAngle`/`endAngle` of an arc, a paragraph's `text` with `\n` between its lines, an
//! attribute definition's text members beside its tag, its flag "not drawn in references" as
//! `invisible` beside the `hidden` every entity has). The drawing still stores some of these
//! under the file format's names; this is where the two are put into one, the stored form
//! untouched.

use kition_cad_doc::{Drawing, Entity, EntityKind};
use serde_json::{Map, Value, json};

use super::ids::{self, Record};

/// `{x, y, z}` objects as arrays: `[x, y]` where z is 0 (or the kind is planar), else `[x, y, z]`.
fn arrays(v: &mut Value, spatial: bool) {
    match v {
        Value::Object(o) => {
            let is_point = (o.len() == 2 || o.len() == 3)
                && o.contains_key("x")
                && o.contains_key("y")
                && o.values().all(Value::is_number)
                && (o.len() == 2 || o.contains_key("z"));
            if is_point {
                let x = o["x"].clone();
                let y = o["y"].clone();
                let z = o.get("z").and_then(Value::as_f64).unwrap_or(0.0);
                *v = if spatial || z != 0.0 { json!([x, y, z]) } else { json!([x, y]) };
                return;
            }
            for item in o.values_mut() {
                arrays(item, spatial);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|item| arrays(item, spatial)),
        _ => {}
    }
}

fn rename(o: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(v) = o.remove(from) {
        o.insert(to.to_owned(), v);
    }
}

fn record_ref(d: &Drawing, o: &mut Map<String, Value>, key: &str, kind: Record) {
    if let Some(name) = o.get(key).and_then(Value::as_str).map(str::to_owned) {
        o.insert(key.to_owned(), json!(ids::record(d, kind, &name)));
    }
}

/// A text's members as text.add and object.set take them: `at` the point it is placed by (the
/// alignment point of justified text), `text`, its style by id, `verticalAlign` in the create's
/// words.
fn text_members(d: &Drawing, o: &mut Map<String, Value>, t: &kition_cad_doc::Text) {
    o.remove("insert");
    o.remove("alignPt");
    let at = t.justify_point();
    o.insert("at".into(), json!([at.x, at.y]));
    rename(o, "value", "text");
    if o.get("verticalAlign").and_then(Value::as_str) == Some("center") {
        o.insert("verticalAlign".into(), json!("middle"));
    }
    record_ref(d, o, "style", Record::TextStyle);
}

/// The entity `e` of drawing `d` in the agent's form.
pub fn entity(d: &Drawing, e: &Entity) -> Value {
    let spatial = matches!(e.kind, EntityKind::Polyline3d(_) | EntityKind::Face3d(_));
    let mut kind = serde_json::to_value(&e.kind).unwrap_or(Value::Null);
    arrays(&mut kind, spatial);
    let mut o = kind.as_object().cloned().unwrap_or_default();
    o.remove("kind");
    match &e.kind {
        EntityKind::Line(_) => {
            rename(&mut o, "a", "start");
            rename(&mut o, "b", "end");
        }
        EntityKind::Point(_) => rename(&mut o, "p", "at"),
        EntityKind::Arc(_) | EntityKind::Ellipse(_) => {
            rename(&mut o, "start", "startAngle");
            rename(&mut o, "end", "endAngle");
        }
        EntityKind::Text(t) => text_members(d, &mut o, t),
        EntityKind::AttDef(a) => {
            // The definition's text beside its tag, prompt and flags: the members object.set takes.
            if let Some(Value::Object(mut inner)) = o.remove("text") {
                text_members(d, &mut inner, &a.text);
                o.extend(inner);
            }
            // Its flag "not drawn in references" is `invisible`, as attribute.define and object.set
            // write it; `hidden` is the entity's visibility, as for every kind.
            rename(&mut o, "hidden", "invisible");
        }
        EntityKind::MText(t) => {
            rename(&mut o, "insert", "at");
            o.remove("contents");
            o.insert("text".into(), json!(t.contents.replace("\\P", "\n")));
            record_ref(d, &mut o, "style", Record::TextStyle);
        }
        EntityKind::Insert(_) => {
            rename(&mut o, "insert", "at");
            record_ref(d, &mut o, "block", Record::Block);
            // Each attribute's flag "not drawn" by the definition's name, `invisible`.
            for attrib in o.get_mut("attribs").and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(fields) = attrib.as_object_mut() {
                    rename(fields, "hidden", "invisible");
                }
            }
        }
        EntityKind::Dimension(_) => {
            const POINTS: [(&str, &str); 6] =
                [("defpt", "definitionPoint"), ("p13", "p1"), ("p14", "p2"), ("p15", "p3"), ("p16", "arcPoint"), ("textMid", "textAt")];
            for (from, to) in POINTS.iter().chain(&[("text", "textOverride")]) {
                rename(&mut o, from, to);
            }
            // An association names the dimension's point by the same name.
            for item in o.get_mut("assoc").and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(to) =
                    item.get("point").and_then(Value::as_str).and_then(|p| POINTS.iter().find(|(from, _)| *from == p)).map(|(_, to)| *to)
                {
                    item["point"] = json!(to);
                }
            }
            record_ref(d, &mut o, "style", Record::DimStyle);
        }
        EntityKind::Hatch(_) => {
            rename(&mut o, "scale", "patternScale");
            rename(&mut o, "angle", "patternAngle");
        }
        EntityKind::LwPolyline(pl) => {
            o.insert("vertices".into(), json!(pl.vertices.iter().map(|v| json!([v.p.x, v.p.y])).collect::<Vec<_>>()));
            if pl.vertices.iter().any(|v| v.bulge != 0.0) {
                o.insert("bulges".into(), json!(pl.vertices.iter().map(|v| v.bulge).collect::<Vec<_>>()));
            }
            rename(&mut o, "constWidth", "width");
        }
        EntityKind::Polyline3d(_) => rename(&mut o, "points", "vertices"),
        EntityKind::Leader(_) => rename(&mut o, "vertices", "points"),
        EntityKind::Table(t) => {
            rename(&mut o, "insert", "at");
            o.insert("style".into(), json!(format!("tableStyle:{}", d.record_id("tablestyle", &t.style, 0).unwrap_or(&t.style))));
        }
        EntityKind::Viewport(v) => {
            if v.view_height > 0.0 {
                o.insert("scale".into(), json!(v.height / v.view_height));
            }
            if let Some(Value::Array(list)) = o.get_mut("frozenLayers") {
                for item in list.iter_mut() {
                    if let Some(name) = item.as_str().map(str::to_owned) {
                        *item = json!(ids::record(d, Record::Layer, &name));
                    }
                }
            }
        }
        _ => {}
    }
    let c = &e.common;
    let mut out = Map::new();
    out.insert("id".into(), json!(ids::entity(e.handle)));
    out.insert("kind".into(), json!(e.kind.kind_name()));
    if let Some(space) = d.space_of(e.handle) {
        out.insert("layout".into(), json!(ids::space(d, &space)));
    }
    out.insert("layer".into(), json!(ids::record(d, Record::Layer, &c.layer)));
    out.insert("color".into(), serde_json::to_value(c.color).unwrap_or(Value::Null));
    out.insert("linetype".into(), ids::linetype_json(d, &c.linetype));
    out.insert("lineweight".into(), ids::lineweight_json(c.lineweight));
    out.insert("ltscale".into(), json!(c.ltscale));
    out.insert("opacity".into(), ids::opacity_json(c.transparency));
    out.insert("hidden".into(), json!(!c.visible));
    out.extend(o);
    Value::Object(out)
}
