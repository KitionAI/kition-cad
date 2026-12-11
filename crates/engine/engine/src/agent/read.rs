//! An entity as an agent reads it (`object.query`): its typed id, its space and records by id,
//! points as arrays, "by layer" in one form, and its members by the names `object.set` and the
//! creates take (`start`/`end` of a line, `at` of a text or a reference, `startAngle`/`endAngle`
//! of an arc). The drawing still stores some of these under the file format's names; `cad_query`
//! reads the stored form (the kit's docs list where the two differ).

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
        EntityKind::Text(_) | EntityKind::AttDef(_) => {
            rename(&mut o, "insert", "at");
            rename(&mut o, "value", "text");
            record_ref(d, &mut o, "style", Record::TextStyle);
        }
        EntityKind::MText(_) => {
            rename(&mut o, "insert", "at");
            record_ref(d, &mut o, "style", Record::TextStyle);
        }
        EntityKind::Insert(_) => {
            rename(&mut o, "insert", "at");
            record_ref(d, &mut o, "block", Record::Block);
        }
        EntityKind::Dimension(_) => {
            for (from, to) in [("defpt", "definitionPoint"), ("p13", "p1"), ("p14", "p2"), ("p15", "p3"), ("p16", "arcPoint"), ("textMid", "textAt")]
            {
                rename(&mut o, from, to);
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
        EntityKind::Table(_) => rename(&mut o, "insert", "at"),
        EntityKind::Viewport(_) => {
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
