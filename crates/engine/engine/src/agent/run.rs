//! Runs an offered command: reads its parameters in their one form, runs the engine's own command
//! for it (the "main step", which the premise guard also reads), and answers in typed ids.

use std::collections::{BTreeMap, BTreeSet};

use kition_cad_doc::{Drawing, EntityKind, Handle, Space};
use kition_cad_fonts::{mtext_from_plain, plain_text, set_mtext, text_from_plain};
use kition_cad_geom::Vec2;
use serde_json::{Map, Value, json};

use super::catalog::{ANGLE_FORMATS, DIMENSION_TYPES, LENGTH_FORMATS, SET_MEMBERS};
use super::ids::{self, Record, bad, p2};
use crate::{EngineError, Session};

type Result<T> = std::result::Result<T, EngineError>;

/// The engine command an offered call comes down to, with the engine's parameters (handles in
/// hexadecimal, records by name); `space` and `layer` where it draws something new.
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub space: Option<Space>,
    pub layer: Option<String>,
}

impl Step {
    fn of(command: &'static str, params: Value) -> Self {
        Step { command, params, space: None, layer: None }
    }
}

fn hexes(list: &[Handle]) -> Value {
    json!(list.iter().map(|h| h.hex()).collect::<Vec<_>>())
}

fn get<'a>(p: &'a Value, key: &str) -> Option<&'a Value> {
    p.get(key).filter(|v| !v.is_null())
}

/// The plain texts of table cells, a list or a list of rows, as the MTEXT contents a cell holds.
fn cell_texts(v: &Value) -> Value {
    match v {
        Value::Array(list) => list.iter().map(cell_texts).collect(),
        Value::String(text) => json!(mtext_from_plain(text)),
        other => other.clone(),
    }
}

fn need<'a>(cmd: &str, p: &'a Value, key: &str, form: &str) -> Result<&'a Value> {
    get(p, key).ok_or_else(|| bad(cmd, format!("`{key}` is required: {form}")))
}

fn pt(cmd: &str, p: &Value, key: &str) -> Result<Vec2> {
    ids::point2(cmd, key, need(cmd, p, key, ids::POINT)?)
}

fn opt_pt(cmd: &str, p: &Value, key: &str) -> Result<Option<Vec2>> {
    get(p, key).map(|v| ids::point2(cmd, key, v)).transpose()
}

fn num(cmd: &str, p: &Value, key: &str) -> Result<f64> {
    ids::number(cmd, key, need(cmd, p, key, "a number")?)
}

fn opt_num(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    get(p, key).map(|v| ids::number(cmd, key, v)).transpose()
}

fn positive(cmd: &str, p: &Value, key: &str) -> Result<f64> {
    let v = num(cmd, p, key)?;
    if v > 0.0 { Ok(v) } else { Err(bad(cmd, format!("`{key}` is {v}: it must be above 0"))) }
}

fn opt_bool(cmd: &str, p: &Value, key: &str) -> Result<Option<bool>> {
    get(p, key).map(|v| v.as_bool().ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write true or false")))).transpose()
}

fn opt_str<'a>(cmd: &str, p: &'a Value, key: &str) -> Result<Option<&'a str>> {
    get(p, key).map(|v| v.as_str().ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write a string")))).transpose()
}

fn opt_int(cmd: &str, p: &Value, key: &str) -> Result<Option<i64>> {
    get(p, key).map(|v| v.as_i64().ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write a whole number")))).transpose()
}

fn word<'a>(cmd: &str, p: &'a Value, key: &str, list: &[&str]) -> Result<Option<&'a str>> {
    match get(p, key) {
        None => Ok(None),
        Some(v) => match v.as_str().filter(|w| list.contains(w)) {
            Some(w) => Ok(Some(w)),
            None => Err(bad(cmd, format!("`{key}` is {v}: write one of {}", list.join(", ")))),
        },
    }
}

/// A reference's `scale`, `{x, y}` factors; `z` left out, or as a reference reads it, equal to
/// `x` (a reference made here scales z as x).
fn insert_scale(cmd: &str, v: &Value) -> Result<Vec2> {
    let form = r#"scale factors {x, y} ("z" left out, or equal to x), such as {"x": 2, "y": 2}"#;
    let refuse = || bad(cmd, format!("`scale` is {v}: write {form}"));
    let o = v.as_object().filter(|o| o.keys().all(|k| matches!(k.as_str(), "x" | "y" | "z"))).ok_or_else(refuse)?;
    let n = |k: &str| o.get(k).and_then(Value::as_f64).filter(|x| x.is_finite() && *x != 0.0).ok_or_else(refuse);
    let (x, y) = (n("x")?, n("y")?);
    if o.contains_key("z") && n("z")? != x {
        return Err(refuse());
    }
    Ok(Vec2::new(x, y))
}

fn delta(cmd: &str, p: &Value, key: &str) -> Result<Vec2> {
    ids::vector2(cmd, key, need(cmd, p, key, ids::VECTOR)?)
}

fn entities(d: &Drawing, cmd: &str, p: &Value, key: &str) -> Result<Vec<Handle>> {
    ids::parse_entities(d, cmd, key, get(p, key))
}

fn one(d: &Drawing, cmd: &str, p: &Value, key: &str) -> Result<Handle> {
    ids::parse_entity(d, cmd, key, need(cmd, p, key, "an `entity:…` id")?)
}

fn record(d: &Drawing, cmd: &str, p: &Value, key: &str, kind: Record) -> Result<String> {
    ids::parse_record(d, cmd, key, kind, need(cmd, p, key, "an id")?)
}

fn opt_record(d: &Drawing, cmd: &str, p: &Value, key: &str, kind: Record) -> Result<Option<String>> {
    get(p, key).map(|v| ids::parse_record(d, cmd, key, kind, v)).transpose()
}

fn records(d: &Drawing, cmd: &str, p: &Value, key: &str, kind: Record) -> Result<Vec<String>> {
    let v = need(cmd, p, key, "an array of ids")?;
    let list = v.as_array().ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write an array of ids")))?;
    list.iter().map(|item| ids::parse_record(d, cmd, key, kind, item)).collect()
}

/// The engine's form of a lineweight.
fn lineweight_engine(w: kition_cad_doc::Lineweight) -> Value {
    serde_json::to_value(w).unwrap_or(Value::Null)
}

/// Where a create draws: the space and layer it names (left out: model space, layer 0).
fn place(d: &Drawing, cmd: &str, p: &Value, step: Step) -> Result<Step> {
    let space = get(p, "layout").map(|v| ids::parse_space(d, cmd, "layout", v)).transpose()?.unwrap_or(Space::Model);
    let layer = opt_record(d, cmd, p, "layer", Record::Layer)?.unwrap_or_else(|| d.layer("0").map_or_else(|| "0".to_owned(), |l| l.name.clone()));
    Ok(Step { space: Some(space), layer: Some(layer), ..step })
}

/// The look of a new or changed entity, read from the call.
#[derive(Default)]
struct Look {
    color: Option<kition_cad_color::Color>,
    linetype: Option<String>,
    lineweight: Option<kition_cad_doc::Lineweight>,
    ltscale: Option<f64>,
    opacity: Option<kition_cad_doc::Transparency>,
}

impl Look {
    fn read(d: &Drawing, cmd: &str, p: &Value) -> Result<Self> {
        Ok(Look {
            color: get(p, "color").map(|v| ids::color(cmd, "color", v)).transpose()?,
            linetype: get(p, "linetype").map(|v| ids::linetype(d, cmd, "linetype", v)).transpose()?,
            lineweight: get(p, "lineweight").map(|v| ids::lineweight(cmd, "lineweight", v)).transpose()?,
            ltscale: match opt_num(cmd, p, "ltscale")? {
                Some(s) if s <= 0.0 => return Err(bad(cmd, format!("`ltscale` is {s}: it must be above 0"))),
                other => other,
            },
            opacity: get(p, "opacity").map(|v| ids::opacity(cmd, "opacity", v)).transpose()?,
        })
    }
}

/// Every entity handle of the drawing's spaces.
fn handles(d: &Drawing) -> BTreeSet<Handle> {
    d.model.iter().chain(d.layouts.iter().flat_map(|l| l.entities.iter())).map(|e| e.handle).collect()
}

/// The engine's command `id` with `params`, inside the agent's call (one undo step).
pub(crate) fn engine(s: &mut Session, id: &str, params: &Value) -> Result<Value> {
    let spec = crate::cmd::find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.to_owned()))?;
    (spec.enabled)(s).map_err(|m| EngineError::Disabled(spec.id.into(), m))?;
    (spec.run)(s, params)
}

/// The engine step `cmd` comes down to, from the drawing `d` (no change).
pub fn main_step(d: &Drawing, cmd: &str, p: &Value) -> Result<Step> {
    step_of(d, cmd, p, true)
}

/// [`main_step`] for the premises a write rests on: a new record's name taken already is not
/// refused here (the premise guard holds the name's gap, and the run refuses the name).
pub fn premise_step(d: &Drawing, cmd: &str, p: &Value) -> Result<Step> {
    step_of(d, cmd, p, false)
}

fn step_of(d: &Drawing, cmd: &str, p: &Value, names: bool) -> Result<Step> {
    let s = |command: &'static str, params: Value| Ok(Step::of(command, params));
    match cmd {
        "line.add" => place(d, cmd, p, Step::of("line.add", json!({ "points": [p2(pt(cmd, p, "start")?), p2(pt(cmd, p, "end")?)] }))),
        "polyline.add" => {
            let vertices = ids::points2(cmd, "vertices", need(cmd, p, "vertices", "a list of points")?, 2)?;
            let mut e =
                json!({ "vertices": vertices.iter().map(|v| p2(*v)).collect::<Vec<_>>(), "closed": opt_bool(cmd, p, "closed")?.unwrap_or(false) });
            if let Some(w) = opt_num(cmd, p, "width")? {
                e["width"] = json!(w);
            }
            place(d, cmd, p, Step::of("polyline.add", e))
        }
        "polyline.add3d" => {
            let v = need(cmd, p, "vertices", "a list of points")?;
            let list = v
                .as_array()
                .filter(|a| a.len() >= 2)
                .ok_or_else(|| bad(cmd, format!("`vertices` is {v}: write at least two points, each {}", ids::POINT)))?;
            let points: Vec<Value> = list.iter().map(|q| ids::point3(cmd, "vertices", q).map(|q| json!(q))).collect::<Result<_>>()?;
            place(d, cmd, p, Step::of("polyline.add3d", json!({ "points": points, "closed": opt_bool(cmd, p, "closed")?.unwrap_or(false) })))
        }
        "circle.add" => {
            place(d, cmd, p, Step::of("circle.add", json!({ "center": p2(pt(cmd, p, "center")?), "radius": positive(cmd, p, "radius")? })))
        }
        "arc.add" => place(
            d,
            cmd,
            p,
            Step::of(
                "arc.add",
                json!({ "center": p2(pt(cmd, p, "center")?), "radius": positive(cmd, p, "radius")?, "start": num(cmd, p, "startAngle")?, "end": num(cmd, p, "endAngle")? }),
            ),
        ),
        "ellipse.add" => {
            let major = ids::vector2(cmd, "major", need(cmd, p, "major", ids::VECTOR)?)?;
            if major.len() == 0.0 {
                return Err(bad(cmd, "`major` is {\"x\": 0, \"y\": 0}: it is the vector from the centre to the end of the major axis"));
            }
            let ratio = num(cmd, p, "ratio")?;
            if !(ratio > 0.0 && ratio <= 1.0) {
                return Err(bad(cmd, format!("`ratio` is {ratio}: the minor axis over the major, above 0 and at most 1")));
            }
            let mut e = json!({ "center": p2(pt(cmd, p, "center")?), "major": p2(major), "ratio": ratio });
            if let Some(a) = opt_num(cmd, p, "startAngle")? {
                e["start"] = json!(a);
            }
            if let Some(a) = opt_num(cmd, p, "endAngle")? {
                e["end"] = json!(a);
            }
            place(d, cmd, p, Step::of("ellipse.add", e))
        }
        "spline.add" => {
            let fit = ids::points2(cmd, "fit", need(cmd, p, "fit", "a list of points")?, 2)?;
            place(
                d,
                cmd,
                p,
                Step::of(
                    "spline.add",
                    json!({ "fit": fit.iter().map(|v| p2(*v)).collect::<Vec<_>>(), "closed": opt_bool(cmd, p, "closed")?.unwrap_or(false) }),
                ),
            )
        }
        "point.add" => place(d, cmd, p, Step::of("point.add", json!({ "at": p2(pt(cmd, p, "at")?) }))),
        "ray.add" | "constructionLine.add" => {
            let base = pt(cmd, p, "base")?;
            let dir = ids::vector2(cmd, "direction", need(cmd, p, "direction", ids::VECTOR)?)?;
            if dir.len() == 0.0 {
                return Err(bad(cmd, "`direction` is {\"x\": 0, \"y\": 0}: give the direction it runs, as {\"x\": 1, \"y\": 0}"));
            }
            let id: &'static str = if cmd == "ray.add" { "ray.add" } else { "constructionLine.add" };
            place(d, cmd, p, Step::of(id, json!({ "base": p2(base), "through": p2(base + dir) })))
        }
        "text.add" => {
            let text = opt_str(cmd, p, "text")?.ok_or_else(|| bad(cmd, "`text` is required: the text"))?;
            let mut e = json!({ "at": p2(pt(cmd, p, "at")?), "text": text_from_plain(text) });
            if let Some(h) = opt_num(cmd, p, "height")? {
                e["height"] = json!(h);
            }
            if let Some(r) = opt_num(cmd, p, "rotation")? {
                e["rotation"] = json!(r);
            }
            if let Some(a) = word(cmd, p, "align", &["left", "center", "right"])? {
                e["align"] = json!(a);
            }
            if let Some(a) = word(cmd, p, "verticalAlign", &["baseline", "bottom", "middle", "top"])? {
                e["verticalAlign"] = json!(if a == "middle" { "center" } else { a });
            }
            opt_record(d, cmd, p, "style", Record::TextStyle)?;
            place(d, cmd, p, Step::of("text.add", e))
        }
        "multilineText.add" => {
            let text = opt_str(cmd, p, "text")?.ok_or_else(|| bad(cmd, "`text` is required: the text"))?;
            let mut e = json!({ "at": p2(pt(cmd, p, "at")?), "text": mtext_from_plain(text) });
            for key in ["height", "width", "rotation"] {
                if let Some(v) = opt_num(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            if let Some(a) =
                word(cmd, p, "attach", &["topLeft", "top", "topRight", "left", "center", "right", "bottomLeft", "bottom", "bottomRight"])?
            {
                e["attach"] = json!(a);
            }
            if let Some(style) = opt_record(d, cmd, p, "style", Record::TextStyle)? {
                e["style"] = json!(style);
            }
            place(d, cmd, p, Step::of("multilineText.add", e))
        }
        "dimension.add" => {
            let kind = word(cmd, p, "type", DIMENSION_TYPES)?
                .ok_or_else(|| bad(cmd, format!("`type` is required: one of {}", DIMENSION_TYPES.join(", "))))?;
            opt_record(d, cmd, p, "style", Record::DimStyle)?;
            let only = |allowed: &[&str]| -> Result<()> {
                for key in ["p1", "p2", "vertex", "at", "rotation", "id", "feature", "leader", "axis"] {
                    if get(p, key).is_some() && !allowed.contains(&key) {
                        return Err(bad(cmd, format!("`{key}` is not a member of a {kind} dimension: write {kind} as {}", dimension_form(kind))));
                    }
                }
                Ok(())
            };
            let step = match kind {
                "linear" => {
                    only(&["p1", "p2", "at", "rotation"])?;
                    let mut e = json!({ "p1": p2(pt(cmd, p, "p1")?), "p2": p2(pt(cmd, p, "p2")?), "at": p2(pt(cmd, p, "at")?) });
                    e["rotation"] = json!(opt_num(cmd, p, "rotation")?.unwrap_or(0.0));
                    Step::of("dimension.addLinear", e)
                }
                "aligned" => {
                    only(&["p1", "p2", "at"])?;
                    Step::of("dimension.addAligned", json!({ "p1": p2(pt(cmd, p, "p1")?), "p2": p2(pt(cmd, p, "p2")?), "at": p2(pt(cmd, p, "at")?) }))
                }
                "angular" => {
                    only(&["vertex", "p1", "p2", "at"])?;
                    Step::of(
                        "dimension.addAngular",
                        json!({ "vertex": p2(pt(cmd, p, "vertex")?), "p1": p2(pt(cmd, p, "p1")?), "p2": p2(pt(cmd, p, "p2")?), "at": p2(pt(cmd, p, "at")?) }),
                    )
                }
                "radius" | "diameter" => {
                    only(&["id", "at"])?;
                    let h = one(d, cmd, p, "id")?;
                    if !matches!(d.entity(h).map(|e| &e.kind), Some(EntityKind::Circle(_) | EntityKind::Arc(_))) {
                        return Err(bad(cmd, format!("`id`: {} is not a circle or an arc", ids::entity(h))));
                    }
                    let mut e = json!({ "id": h.hex() });
                    if let Some(at) = opt_pt(cmd, p, "at")? {
                        e["at"] = p2(at);
                    }
                    Step::of(if kind == "radius" { "dimension.addRadius" } else { "dimension.addDiameter" }, e)
                }
                "arcLength" => {
                    only(&["id", "at"])?;
                    let h = one(d, cmd, p, "id")?;
                    Step::of("dimension.addArcLength", json!({ "id": h.hex(), "at": p2(pt(cmd, p, "at")?) }))
                }
                _ => {
                    only(&["feature", "leader", "axis"])?;
                    let axis = word(cmd, p, "axis", &["x", "y"])?.ok_or_else(|| bad(cmd, "`axis` is required: \"x\" or \"y\""))?;
                    Step::of(
                        "dimension.addOrdinate",
                        json!({ "feature": p2(pt(cmd, p, "feature")?), "leader": p2(pt(cmd, p, "leader")?), "xtype": axis == "x" }),
                    )
                }
            };
            place(d, cmd, p, step)
        }
        "leader.add" | "multileader.add" => {
            let points = ids::points2(cmd, "points", need(cmd, p, "points", "a list of points")?, 2)?;
            let mut e = json!({ "points": points.iter().map(|v| p2(*v)).collect::<Vec<_>>() });
            if let Some(t) = opt_str(cmd, p, "text")? {
                e["text"] = json!(mtext_from_plain(t));
            }
            let id: &'static str = if cmd == "leader.add" { "leader.add" } else { "multileader.add" };
            place(d, cmd, p, Step::of(id, e))
        }
        "hatch.add" => {
            let boundary = entities(d, cmd, p, "boundary")?;
            let mut e = json!({ "ids": hexes(&boundary), "pattern": opt_str(cmd, p, "pattern")?.unwrap_or("ANSI31") });
            if let Some(v) = opt_num(cmd, p, "patternScale")? {
                e["scale"] = json!(v);
            }
            if let Some(v) = opt_num(cmd, p, "patternAngle")? {
                e["angle"] = json!(v);
            }
            place(d, cmd, p, Step::of("hatch.add", e))
        }
        "block.insert" => {
            let block = record(d, cmd, p, "block", Record::Block)?;
            let mut e = json!({ "name": block, "at": p2(pt(cmd, p, "at")?) });
            if let Some(scale) = get(p, "scale") {
                e["scale"] = p2(insert_scale(cmd, scale)?);
            }
            if let Some(r) = opt_num(cmd, p, "rotation")? {
                e["rotation"] = json!(r);
            }
            if let Some(a) = get(p, "attribs") {
                if !a.as_object().is_some_and(|o| o.values().all(Value::is_string)) {
                    return Err(bad(cmd, format!("`attribs` is {a}: write {{\"TAG\": \"value\"}}")));
                }
                e["attribs"] = a.clone();
            }
            place(d, cmd, p, Step::of("block.insert", e))
        }
        "attribute.define" => {
            let mut e = json!({ "tag": opt_str(cmd, p, "tag")?.ok_or_else(|| bad(cmd, "`tag` is required"))?, "at": p2(pt(cmd, p, "at")?) });
            for key in ["prompt", "default"] {
                if let Some(v) = opt_str(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            if let Some(h) = opt_num(cmd, p, "height")? {
                e["height"] = json!(h);
            }
            // Not drawn in references: the definition's own flag, `invisible`, beside the
            // entity's `hidden` (its visibility) that every kind has.
            if let Some(h) = opt_bool(cmd, p, "invisible")? {
                e["hidden"] = json!(h);
            }
            place(d, cmd, p, Step::of("attribute.define", e))
        }
        "table.add" => {
            let mut e = json!({ "at": p2(pt(cmd, p, "at")?) });
            for key in ["rows", "cols"] {
                e[key] = json!(
                    opt_int(cmd, p, key)?.filter(|n| *n >= 1).ok_or_else(|| bad(cmd, format!("`{key}` is required: a whole number, at least 1")))?
                );
            }
            for key in ["rowHeight", "colWidth", "textHeight"] {
                if let Some(v) = opt_num(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            // A cell holds MTEXT contents, as a paragraph does.
            for key in ["cells", "title", "header"] {
                if let Some(v) = get(p, key) {
                    e[key] = cell_texts(v);
                }
            }
            place(d, cmd, p, Step::of("table.add", e))
        }
        "wipeout.add" => {
            let v = ids::points2(cmd, "vertices", need(cmd, p, "vertices", "a list of points")?, 3)?;
            place(d, cmd, p, Step::of("wipeout.add", json!({ "points": v.iter().map(|q| p2(*q)).collect::<Vec<_>>() })))
        }
        "object.set" => set_step(d, cmd, p),
        "table.set" | "table.insertRow" | "table.deleteRow" | "table.insertColumn" | "table.deleteColumn" | "table.merge" | "table.unmerge" => {
            let h = one(d, cmd, p, "id")?;
            if !matches!(d.entity(h).map(|e| &e.kind), Some(EntityKind::Table(_))) {
                return Err(bad(cmd, format!("`id`: {} is not a table", ids::entity(h))));
            }
            let mut e = p.clone();
            e["id"] = json!(h.hex());
            if cmd == "table.set"
                && let Some(text) = get(p, "text")
            {
                e["text"] = cell_texts(text);
            }
            let id: &'static str = super::catalog::kept().into_iter().find(|k| k.id == cmd).map_or("table.set", |k| k.id);
            s(id, e)
        }
        "attribute.edit" => {
            let h = one(d, cmd, p, "id")?;
            let values = need(cmd, p, "values", "{\"TAG\": \"value\"}")?;
            if !values.as_object().is_some_and(|o| o.values().all(Value::is_string)) {
                return Err(bad(cmd, format!("`values` is {values}: write {{\"TAG\": \"value\"}}")));
            }
            s("attribute.edit", json!({ "id": h.hex(), "values": values }))
        }
        "object.move" => s("object.move", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?), "delta": p2(delta(cmd, p, "delta")?) })),
        "object.rotate" => {
            s("object.rotate", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?), "base": p2(pt(cmd, p, "base")?), "angle": num(cmd, p, "angle")? }))
        }
        "object.scale" => s(
            "object.scale",
            json!({ "ids": hexes(&entities(d, cmd, p, "ids")?), "base": p2(pt(cmd, p, "base")?), "factor": positive(cmd, p, "factor")? }),
        ),
        "object.mirror" => s(
            "object.mirror",
            json!({ "ids": hexes(&entities(d, cmd, p, "ids")?), "p1": p2(pt(cmd, p, "p1")?), "p2": p2(pt(cmd, p, "p2")?), "erase": opt_bool(cmd, p, "erase")?.unwrap_or(false) }),
        ),
        "edit.duplicate" => {
            let delta = match get(p, "delta") {
                Some(_) => delta(cmd, p, "delta")?,
                None => Vec2::ZERO,
            };
            s("object.copy", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?), "delta": p2(delta) }))
        }
        "object.offset" => s(
            "object.offset",
            json!({ "id": one(d, cmd, p, "id")?.hex(), "distance": positive(cmd, p, "distance")?, "side": p2(pt(cmd, p, "side")?), "layer": "source" }),
        ),
        "object.break" => {
            let h = one(d, cmd, p, "id")?;
            match opt_pt(cmd, p, "p2")? {
                Some(b) => s("object.break", json!({ "id": h.hex(), "p1": p2(pt(cmd, p, "p1")?), "p2": p2(b) })),
                None => s("object.breakAtPoint", json!({ "id": h.hex(), "at": p2(pt(cmd, p, "p1")?) })),
            }
        }
        "object.trim" | "object.extend" => {
            let mut e = json!({ "id": one(d, cmd, p, "id")?.hex(), "pick": p2(pt(cmd, p, "pick")?) });
            if get(p, "edges").is_some() {
                e["edges"] = hexes(&entities(d, cmd, p, "edges")?);
            }
            if let Some(mode) = word(cmd, p, "edgeMode", &["extend", "none"])? {
                e["edgeMode"] = json!(mode);
            }
            s(if cmd == "object.trim" { "object.trim" } else { "object.extend" }, e)
        }
        "object.fillet" | "object.chamfer" => {
            let (a, b) = (one(d, cmd, p, "id1")?, one(d, cmd, p, "id2")?);
            if a == b {
                return Err(bad(cmd, "`id1` and `id2` name one entity: the corner is between two"));
            }
            let mut e = json!({ "id1": a.hex(), "p1": p2(pt(cmd, p, "p1")?), "id2": b.hex(), "p2": p2(pt(cmd, p, "p2")?) });
            let at_least_0 = |key: &str| -> Result<Option<f64>> {
                match opt_num(cmd, p, key)? {
                    Some(v) if v < 0.0 => Err(bad(cmd, format!("`{key}` is {v}: a distance, 0 or more"))),
                    v => Ok(v),
                }
            };
            if cmd == "object.fillet" {
                e["radius"] = json!(at_least_0("radius")?.ok_or_else(|| bad(cmd, "`radius` is required: the arc's radius, 0 or more"))?);
            } else {
                let d1 = at_least_0("d1")?.ok_or_else(|| bad(cmd, "`d1` is required: the distance from the corner along the first line"))?;
                e["d1"] = json!(d1);
                e["d2"] = json!(at_least_0("d2")?.unwrap_or(d1));
            }
            e["trim"] = json!(opt_bool(cmd, p, "trim")?.unwrap_or(true));
            s(if cmd == "object.fillet" { "object.fillet" } else { "object.chamfer" }, e)
        }
        "object.join" => {
            let list = entities(d, cmd, p, "ids")?;
            if list.len() < 2 {
                return Err(bad(cmd, "`ids` names one entity: joining needs at least two"));
            }
            s("object.join", json!({ "ids": hexes(&list) }))
        }
        "object.explode" => s("object.explode", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?) })),
        "object.array" => {
            let list = entities(d, cmd, p, "ids")?;
            let kind =
                word(cmd, p, "kind", &["rectangular", "polar"])?.ok_or_else(|| bad(cmd, "`kind` is required: \"rectangular\" or \"polar\""))?;
            let rect = ["rows", "cols", "rowSpacing", "colSpacing"];
            let polar = ["center", "count", "angle", "rotate"];
            let (mine, other) = if kind == "rectangular" { (&rect, &polar) } else { (&polar, &rect) };
            if let Some(key) = other.iter().find(|k| get(p, k).is_some()) {
                return Err(bad(
                    cmd,
                    format!(
                        "`{key}` is not a member of a {kind} array: write {}",
                        if kind == "rectangular" {
                            "{ids, kind: \"rectangular\", rows, cols, rowSpacing, colSpacing}"
                        } else {
                            "{ids, kind: \"polar\", center, count, angle?, rotate?}"
                        }
                    ),
                ));
            }
            let mut e = json!({ "ids": hexes(&list), "kind": kind });
            if kind == "rectangular" {
                for key in ["rows", "cols"] {
                    e[key] = json!(
                        opt_int(cmd, p, key)?
                            .filter(|n| *n >= 1)
                            .ok_or_else(|| bad(cmd, format!("`{key}` is required: a whole number, at least 1")))?
                    );
                }
                for key in ["rowSpacing", "colSpacing"] {
                    e[key] = json!(num(cmd, p, key)?);
                }
            } else {
                e["center"] = p2(pt(cmd, p, "center")?);
                e["count"] =
                    json!(opt_int(cmd, p, "count")?.filter(|n| *n >= 2).ok_or_else(|| bad(cmd, "`count` is required: a whole number, at least 2"))?);
                e["angle"] = json!(opt_num(cmd, p, "angle")?.unwrap_or(360.0));
                e["rotate"] = json!(opt_bool(cmd, p, "rotate")?.unwrap_or(true));
            }
            let _ = mine;
            s("object.array", e)
        }
        "object.changeSpace" => {
            let list = entities(d, cmd, p, "ids")?;
            let space = ids::parse_space(d, cmd, "layout", need(cmd, p, "layout", "\"layout:model\" or a layout's id")?)?;
            let to = match &space {
                Space::Model => "model".to_owned(),
                Space::Paper(name) => name.clone(),
            };
            s("object.changeSpace", json!({ "ids": hexes(&list), "to": to }))
        }
        "edit.delete" => s("object.delete", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?) })),
        "arrange.bringToFront" => s("arrange.bringToFront", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?) })),
        "arrange.sendToBack" => s("arrange.sendToBack", json!({ "ids": hexes(&entities(d, cmd, p, "ids")?) })),
        "arrange.group" => {
            let mut e = json!({ "ids": hexes(&entities(d, cmd, p, "ids")?) });
            if let Some(name) = opt_str(cmd, p, "name")? {
                if names && d.groups.iter().any(|g| g.name.eq_ignore_ascii_case(name)) {
                    return Err(bad(cmd, format!("`name`: the drawing has a group {name:?} already")));
                }
                e["name"] = json!(name);
            }
            s("arrange.group", e)
        }
        "arrange.ungroup" => s("arrange.ungroup", json!({ "name": records(d, cmd, p, "ids", Record::Group)? })),
        "layer.add" => {
            let name = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required"))?;
            if names && d.layer(name).is_some() {
                return Err(bad(cmd, format!("`name`: the drawing has a layer {name:?} already ({})", ids::record(d, Record::Layer, name))));
            }
            let mut e = json!({ "name": name, "current": false });
            if let Some(c) = get(p, "color") {
                e["color"] = serde_json::to_value(ids::layer_color(cmd, "color", c)?).unwrap_or(Value::Null);
            }
            if let Some(lt) = get(p, "linetype") {
                e["linetype"] = json!(ids::layer_linetype(d, cmd, "linetype", lt)?);
            }
            if let Some(w) = get(p, "lineweight") {
                e["lineweight"] = lineweight_engine(layer_lineweight(cmd, w)?);
            }
            s("layer.add", e)
        }
        "layer.set" => {
            let name = record(d, cmd, p, "id", Record::Layer)?;
            let mut e = json!({ "name": name });
            if let Some(n) = opt_str(cmd, p, "name")?.filter(|n| *n != name) {
                e["newName"] = json!(n);
            }
            for key in ["on", "frozen", "locked", "plot"] {
                if let Some(b) = opt_bool(cmd, p, key)? {
                    e[key] = json!(b);
                }
            }
            if let Some(t) = opt_str(cmd, p, "description")? {
                e["description"] = json!(t);
            }
            if let Some(c) = get(p, "color") {
                e["color"] = serde_json::to_value(ids::layer_color(cmd, "color", c)?).unwrap_or(Value::Null);
            }
            if let Some(lt) = get(p, "linetype") {
                e["linetype"] = json!(ids::layer_linetype(d, cmd, "linetype", lt)?);
            }
            if let Some(w) = get(p, "lineweight") {
                e["lineweight"] = lineweight_engine(layer_lineweight(cmd, w)?);
            }
            if let Some(o) = opt_num(cmd, p, "opacity")? {
                if !(0.1..=1.0).contains(&o) {
                    return Err(bad(cmd, format!("`opacity` is {o}: a number from 0.1 to 1, 1 opaque")));
                }
                e["opacity"] = json!(o);
            }
            s("layer.set", e)
        }
        "layer.delete" => s("layer.delete", json!({ "name": record(d, cmd, p, "id", Record::Layer)? })),
        "layer.merge" => {
            s("layer.merge", json!({ "from": records(d, cmd, p, "ids", Record::Layer)?, "to": record(d, cmd, p, "into", Record::Layer)? }))
        }
        "linetype.add" => {
            let name = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required: a linetype of the kit's library, as \"DASHED\""))?;
            if names && d.linetype(name).is_some() {
                return Err(bad(cmd, format!("`name`: the drawing has the linetype {name:?} already ({})", ids::record(d, Record::Linetype, name))));
            }
            s("property.linetype", json!({ "load": name }))
        }
        "textStyle.add" | "textStyle.set" => {
            let (name, rename) = if cmd == "textStyle.add" {
                let name = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required"))?;
                if names && d.text_style(name).is_some() {
                    return Err(bad(
                        cmd,
                        format!("`name`: the drawing has a text style {name:?} already ({})", ids::record(d, Record::TextStyle, name)),
                    ));
                }
                (name.to_owned(), None)
            } else {
                let name = record(d, cmd, p, "id", Record::TextStyle)?;
                let rename = opt_str(cmd, p, "name")?.filter(|n| *n != name);
                (name, rename)
            };
            let mut e = json!({ "name": name, "current": false });
            if let Some(f) = opt_str(cmd, p, "fontFamily")? {
                e["fontFamily"] = json!(f);
            }
            for key in ["height", "widthFactor", "oblique"] {
                if let Some(v) = opt_num(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            if let Some(n) = rename {
                e["$rename"] = json!(n);
            }
            s("textStyle.open", e)
        }
        "textStyle.delete" => s("textStyle.delete", json!({ "name": record(d, cmd, p, "id", Record::TextStyle)? })),
        "dimensionStyle.add" | "dimensionStyle.set" => {
            let (name, rename) = if cmd == "dimensionStyle.add" {
                let name = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required"))?;
                if names && d.dim_style(name).is_some() {
                    return Err(bad(
                        cmd,
                        format!("`name`: the drawing has a dimension style {name:?} already ({})", ids::record(d, Record::DimStyle, name)),
                    ));
                }
                (name.to_owned(), None)
            } else {
                let name = record(d, cmd, p, "id", Record::DimStyle)?;
                let rename = opt_str(cmd, p, "name")?.filter(|n| *n != name);
                (name, rename)
            };
            let mut e = json!({ "name": name, "current": false });
            for key in ["textHeight", "arrowSize", "scale"] {
                if let Some(v) = opt_num(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            if let Some(v) = opt_int(cmd, p, "decimals")? {
                e["decimals"] = json!(v.clamp(0, 8));
            }
            if let Some(t) = opt_record(d, cmd, p, "textStyle", Record::TextStyle)? {
                e["textStyle"] = json!(t);
            }
            if cmd == "dimensionStyle.add" {
                e["$from"] = json!(opt_record(d, cmd, p, "from", Record::DimStyle)?.unwrap_or_else(|| "Standard".into()));
            }
            if let Some(n) = rename {
                e["$rename"] = json!(n);
            }
            s("dimensionStyle.open", e)
        }
        "dimensionStyle.delete" => s("dimensionStyle.delete", json!({ "name": record(d, cmd, p, "id", Record::DimStyle)? })),
        "block.add" => {
            let name = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required"))?;
            if names && d.block(name).is_some() {
                return Err(bad(cmd, format!("`name`: the drawing has a block {name:?} already ({})", ids::record(d, Record::Block, name))));
            }
            let keep = word(cmd, p, "keep", &["delete", "retain", "convert"])?.unwrap_or("delete");
            s("block.add", json!({ "name": name, "base": p2(pt(cmd, p, "base")?), "ids": hexes(&entities(d, cmd, p, "ids")?), "keep": keep }))
        }
        "layout.add" => {
            let name = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required"))?;
            if names && (name.eq_ignore_ascii_case("model") || d.layout(name).is_some()) {
                return Err(bad(cmd, format!("`name`: the drawing has a space named {name:?} already")));
            }
            s("layout.add", json!({ "name": name, "viewport": false }))
        }
        "layout.rename" => {
            let from = record(d, cmd, p, "id", Record::Layout)?;
            let to = opt_str(cmd, p, "name")?.ok_or_else(|| bad(cmd, "`name` is required: its new name"))?;
            s("layout.rename", json!({ "from": from, "to": to }))
        }
        "layout.delete" => s("layout.delete", json!({ "name": record(d, cmd, p, "id", Record::Layout)? })),
        "layout.duplicate" => {
            let mut e = json!({ "from": record(d, cmd, p, "id", Record::Layout)? });
            if let Some(n) = opt_str(cmd, p, "name")? {
                e["to"] = json!(n);
            }
            s("layout.duplicate", e)
        }
        "plot.pageSetup" => {
            let mut e = json!({ "layout": record(d, cmd, p, "layout", Record::Layout)? });
            if let Some(v) = opt_str(cmd, p, "paper")? {
                e["paper"] = json!(v);
            }
            for key in ["width", "height", "scale"] {
                if let Some(v) = opt_num(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            // A paper and a width and height say one size, as a read gives both: what is as it
            // was is no change; a new paper with its own size (or the size unchanged) is the
            // paper; a new paper and another new size are two ways to say it, refused.
            let current = d.layout(e["layout"].as_str().unwrap_or_default()).map(|l| l.page.clone()).unwrap_or_default();
            let same = |a: f64, b: f64| (a - b).abs() <= 1e-6;
            let same_size = |w: f64, h: f64, cw: f64, ch: f64| same(w.min(h), cw.min(ch)) && same(w.max(h), cw.max(ch));
            let paper = e["paper"].as_str().map(str::to_owned);
            let size = e["width"].as_f64().zip(e["height"].as_f64());
            let paper_changed =
                paper.as_deref().is_some_and(|p| kition_cad_render::paper_size(p).map_or(p != current.paper, |ps| ps.name != current.paper));
            let size_changed = size.is_some_and(|(w, h)| !same_size(w, h, current.width_mm, current.height_mm));
            let o = e.as_object_mut().ok_or_else(|| bad(cmd, "its parameters are an object"))?;
            if paper.is_some() && !paper_changed {
                o.remove("paper");
            }
            if size.is_some() && !size_changed {
                o.remove("width");
                o.remove("height");
            }
            if let (true, true, Some(p), Some((w, h))) = (paper_changed, size_changed, paper.as_deref(), size) {
                match kition_cad_render::paper_size(p) {
                    Some(ps) if same_size(w, h, ps.width_mm, ps.height_mm) => {
                        o.remove("width");
                        o.remove("height");
                    }
                    _ => return Err(bad(cmd, "`paper` and `width`/`height` both give the paper's size: give `paper` or `width` and `height`")),
                }
            }
            for key in ["landscape", "scaleToFit", "lineweights"] {
                if let Some(v) = opt_bool(cmd, p, key)? {
                    e[key] = json!(v);
                }
            }
            if let Some(v) = opt_str(cmd, p, "plotStyleTable")? {
                e["plotStyleTable"] = json!(v);
            }
            if let Some(m) = get(p, "margins") {
                let form = "{left, top, right, bottom} in millimetres, as {\"left\": 10, \"top\": 10, \"right\": 10, \"bottom\": 10}";
                let o = m.as_object().ok_or_else(|| bad(cmd, format!("`margins` is {m}: write {form}")))?;
                if let Some(k) = o.keys().find(|k| !["left", "top", "right", "bottom"].contains(&k.as_str())) {
                    return Err(bad(cmd, format!("`margins` has `{k}`: write {form}")));
                }
                let mut sides = Map::new();
                for (k, v) in o {
                    sides.insert(k.clone(), json!(ids::number(cmd, &format!("margins.{k}"), v)?));
                }
                e["margins"] = Value::Object(sides);
            }
            s("plot.pageSetup", e)
        }
        "viewport.add" => {
            let name = record(d, cmd, p, "layout", Record::Layout)?;
            let step =
                Step::of("viewport.add", json!({ "p1": p2(pt(cmd, p, "p1")?), "p2": p2(pt(cmd, p, "p2")?), "count": 1, "layout": name.clone() }));
            Ok(Step { space: Some(Space::Paper(name)), ..step })
        }
        "viewport.set" => {
            let h = one(d, cmd, p, "id")?;
            if !matches!(d.entity(h).map(|e| &e.kind), Some(EntityKind::Viewport(_))) {
                return Err(bad(cmd, format!("`id`: {} is not a viewport", ids::entity(h))));
            }
            let mut e = json!({ "id": h.hex() });
            if let Some(v) = opt_num(cmd, p, "scale")? {
                if v <= 0.0 {
                    return Err(bad(cmd, format!("`scale` is {v}: paper units per model unit, above 0")));
                }
                e["scale"] = json!(v);
            }
            if let Some(v) = opt_num(cmd, p, "viewHeight")? {
                if e.get("scale").is_some() {
                    let current = match d.entity(h).map(|e| &e.kind) {
                        Some(EntityKind::Viewport(vp)) if vp.view_height > 0.0 => Some((vp.height / vp.view_height, vp.view_height)),
                        _ => None,
                    };
                    // Read together and written back, the two say one zoom: the one that changed is the one meant.
                    match current {
                        Some((scale, _)) if (e["scale"].as_f64().unwrap_or(0.0) - scale).abs() <= 1e-9 * scale.abs().max(1.0) => {
                            e.as_object_mut().map(|o| o.remove("scale"));
                            e["viewHeight"] = json!(v);
                        }
                        Some((_, height)) if (v - height).abs() <= 1e-9 * height.abs().max(1.0) => {}
                        _ => return Err(bad(cmd, "`scale` and `viewHeight` both set the zoom: give one")),
                    }
                } else {
                    e["viewHeight"] = json!(v);
                }
            }
            if let Some(c) = opt_pt(cmd, p, "viewCenter")? {
                e["center"] = p2(c);
            }
            if let Some(b) = opt_bool(cmd, p, "locked")? {
                e["locked"] = json!(b);
            }
            if get(p, "frozenLayers").is_some() {
                let wanted: Vec<String> = match get(p, "frozenLayers").and_then(Value::as_array) {
                    Some(list) if list.is_empty() => Vec::new(),
                    Some(_) => records(d, cmd, p, "frozenLayers", Record::Layer)?,
                    None => return Err(bad(cmd, "`frozenLayers` is a list of `layer:…` ids ([] for none)")),
                };
                let now: Vec<String> = match d.entity(h).map(|e| &e.kind) {
                    Some(EntityKind::Viewport(vp)) => vp.frozen_layers.clone(),
                    _ => Vec::new(),
                };
                let has = |list: &[String], name: &String| list.iter().any(|n| n.eq_ignore_ascii_case(name));
                let freeze: Vec<&String> = wanted.iter().filter(|n| !has(&now, n)).collect();
                let thaw: Vec<&String> = now.iter().filter(|n| !has(&wanted, n)).collect();
                if !freeze.is_empty() {
                    e["freeze"] = json!(freeze);
                }
                if !thaw.is_empty() {
                    e["thaw"] = json!(thaw);
                }
            }
            s("viewport.set", e)
        }
        "file.setUnits" => {
            let mut e = json!({});
            if let Some(w) = word(cmd, p, "lengthFormat", LENGTH_FORMATS)? {
                e["lunits"] = json!(LENGTH_FORMATS.iter().position(|x| *x == w).unwrap_or(1) + 1);
            }
            if let Some(w) = word(cmd, p, "angleFormat", ANGLE_FORMATS)? {
                e["aunits"] = json!(ANGLE_FORMATS.iter().position(|x| *x == w).unwrap_or(0));
            }
            for (key, var) in [("lengthPrecision", "luprec"), ("anglePrecision", "auprec")] {
                if let Some(n) = opt_int(cmd, p, key)? {
                    if !(0..=8).contains(&n) {
                        return Err(bad(cmd, format!("`{key}` is {n}: 0 to 8 decimal places")));
                    }
                    e[var] = json!(n);
                }
            }
            if let Some(v) = get(p, "insertUnits") {
                let words = kition_cad_doc::INSERT_UNIT_WORDS;
                let code = v.as_str().and_then(|w| words.iter().find(|(_, x)| *x == w)).map(|(c, _)| *c).ok_or_else(|| {
                    bad(cmd, format!("`insertUnits` is {v}: write one of {}", words.iter().map(|(_, w)| *w).collect::<Vec<_>>().join(", ")))
                })?;
                e["insunits"] = json!(code);
            }
            s("file.setUnits", e)
        }
        "file.setLimits" => s("file.setLimits", json!({ "min": p2(pt(cmd, p, "min")?), "max": p2(pt(cmd, p, "max")?) })),
        "file.properties" => {
            if let Some(set) = get(p, "set") {
                let o = set
                    .as_object()
                    .ok_or_else(|| bad(cmd, format!("`set` is {set}: write {{linetypeScale?, dimensionScale?, pointMode?, pointSize?}}")))?;
                for (k, v) in o {
                    match k.as_str() {
                        "linetypeScale" | "dimensionScale" => {
                            if !v.as_f64().is_some_and(|x| x.is_finite() && x > 0.0) {
                                return Err(bad(cmd, format!("`set.{k}` is {v}: a number above 0")));
                            }
                        }
                        "pointSize" => {
                            ids::number(cmd, "set.pointSize", v)?;
                        }
                        "pointMode" => {
                            if !v.as_i64().is_some_and(|m| POINT_MODES.contains(&m)) {
                                return Err(bad(
                                    cmd,
                                    format!(
                                        "`set.pointMode` is {v}: one of {POINT_MODES:?} (0 a dot, 1 nothing, 2 a plus, 3 a cross, 4 a tick; +32 a circle, +64 a square)"
                                    ),
                                ));
                            }
                        }
                        _ => {
                            return Err(bad(cmd, format!("`set` has `{k}`: {SETTINGS}")));
                        }
                    }
                }
            }
            s("file.properties", json!({}))
        }
        "file.audit" => s("file.audit", json!({ "fix": opt_bool(cmd, p, "fix")?.unwrap_or(false) })),
        "file.purge" => s(
            "file.purge",
            json!({ "kind": word(cmd, p, "kind", &["all", "blocks", "dimStyles", "groups", "layers", "linetypes", "mleaderStyles", "tableStyles", "textStyles"])?.unwrap_or("all") }),
        ),
        "object.query" => s("object.query", json!({})),
        "object.measure" => {
            let given: Vec<&str> = ["extents", "distance", "intersections"].into_iter().filter(|k| get(p, k).is_some()).collect();
            if given.len() != 1 {
                return Err(bad(cmd, "give one of `extents: [ids]`, `distance: [a, b]` or `intersections: [id, id]`"));
            }
            let e = match given[0] {
                "extents" => json!({ "extents": hexes(&entities(d, cmd, p, "extents")?) }),
                "intersections" => {
                    let list = entities(d, cmd, p, "intersections")?;
                    if list.len() != 2 {
                        return Err(bad(cmd, "`intersections` names two entities: [\"entity:…\", \"entity:…\"]"));
                    }
                    json!({ "intersections": hexes(&list) })
                }
                _ => {
                    let v = need(cmd, p, "distance", "[a, b]")?;
                    let pair = v
                        .as_array()
                        .filter(|a| a.len() == 2)
                        .ok_or_else(|| bad(cmd, format!("`distance` is {v}: write [a, b], each an `entity:…` id or {}", ids::POINT)))?;
                    let item = |x: &Value| -> Result<Value> {
                        if x.is_string() {
                            Ok(json!(ids::parse_entity(d, cmd, "distance", x)?.hex()))
                        } else {
                            Ok(p2(ids::point2(cmd, "distance", x)?))
                        }
                    };
                    json!({ "distance": [item(&pair[0])?, item(&pair[1])?] })
                }
            };
            s("object.measure", e)
        }
        _ => Err(bad(cmd, "is not a command an agent runs")),
    }
}

const SETTINGS: &str = "the settings are linetypeScale, dimensionScale, pointMode and pointSize";

const POINT_MODES: [i64; 15] = [0, 1, 2, 3, 4, 32, 33, 34, 35, 36, 64, 65, 66, 67, 68];

fn dimension_form(kind: &str) -> &'static str {
    match kind {
        "linear" => "{type: \"linear\", p1, p2, at, rotation?}",
        "aligned" => "{type: \"aligned\", p1, p2, at}",
        "angular" => "{type: \"angular\", vertex, p1, p2, at}",
        "radius" => "{type: \"radius\", id, at?}",
        "diameter" => "{type: \"diameter\", id, at?}",
        "arcLength" => "{type: \"arcLength\", id, at}",
        _ => "{type: \"ordinate\", feature, leader, axis}",
    }
}

fn layer_lineweight(cmd: &str, v: &Value) -> Result<kition_cad_doc::Lineweight> {
    match ids::lineweight(cmd, "lineweight", v)? {
        kition_cad_doc::Lineweight::ByLayer | kition_cad_doc::Lineweight::ByBlock => {
            Err(bad(cmd, format!("`lineweight` is {v}: a layer's lineweight is {{\"default\": true}} or {{\"width\": 25}}")))
        }
        w => Ok(w),
    }
}

/// The members `object.set` writes of every kind: its look.
pub const SET_LOOK: &[&str] = &["layer", "color", "linetype", "lineweight", "ltscale", "opacity", "hidden"];

/// The members `object.set` writes of an entity of `kind` besides its look, by the names
/// object.query reads them.
pub fn set_members_of(kind: &EntityKind) -> &'static [&'static str] {
    match kind {
        EntityKind::Line(_) => &["start", "end"],
        EntityKind::Circle(_) => &["center", "radius"],
        EntityKind::Arc(_) => &["center", "radius", "startAngle", "endAngle"],
        EntityKind::Ellipse(_) => &["center"],
        EntityKind::Text(_) => &["at", "text", "height", "rotation", "widthFactor", "style"],
        EntityKind::MText(_) => &["at", "text", "height", "rotation", "width", "style"],
        EntityKind::AttDef(_) => &["at", "text", "height", "rotation", "widthFactor", "style", "invisible"],
        EntityKind::Insert(_) => &["at", "rotation"],
        EntityKind::Point(_) => &["at"],
        EntityKind::LwPolyline(_) => &["closed", "width"],
        EntityKind::Hatch(_) => &["pattern", "patternScale", "patternAngle"],
        EntityKind::Dimension(_) => &["style", "textOverride"],
        _ => &[],
    }
}

/// A value of `member` an agent can copy into object.set for an entity of `kind`.
fn set_example(kind: &EntityKind, member: &str) -> &'static str {
    match member {
        "start" | "end" | "center" | "at" => "{\"x\": 0, \"y\": 0}",
        "radius" => "10",
        "text" => "\"Text\"",
        "height" => "2.5",
        "widthFactor" | "patternScale" => "1",
        "closed" => "true",
        "invisible" => "false",
        "pattern" => "\"ANSI31\"",
        "style" if matches!(kind, EntityKind::Dimension(_)) => "\"dimStyle:Standard\"",
        "style" => "\"textStyle:Standard\"",
        "textOverride" => "\"\"",
        _ => "0",
    }
}

/// `object.set`: the engine's property command for the members it has; `style` of texts and the
/// geometry members the engine has no member for are written by [`run`] itself.
fn set_step(d: &Drawing, cmd: &str, p: &Value) -> Result<Step> {
    let list = entities(d, cmd, p, "ids")?;
    let o = p.as_object().cloned().unwrap_or_default();
    if let Some(k) = o.keys().find(|k| k.as_str() != "ids" && !SET_MEMBERS.contains(&k.as_str())) {
        return Err(bad(cmd, format!("`{k}` is not a member object.set writes: it writes {}", SET_MEMBERS.join(", "))));
    }
    if o.len() == 1 {
        return Err(bad(cmd, format!("nothing to change: give one or more of {}", SET_MEMBERS.join(", "))));
    }
    // A member that does not apply to an entity's kind is refused, naming it and what the kind
    // takes, rather than left unwritten.
    for h in &list {
        let Some(entity) = d.entity(*h) else { continue };
        let takes = set_members_of(&entity.kind);
        if let Some(k) = o.keys().find(|k| k.as_str() != "ids" && !SET_LOOK.contains(&k.as_str()) && !takes.contains(&k.as_str())) {
            let kind = entity.kind.kind_name();
            let id = ids::entity(*h);
            let example = match takes.first() {
                Some(first) => format!("{{\"ids\": [\"{id}\"], \"{first}\": {}}}", set_example(&entity.kind, first)),
                None => format!("{{\"ids\": [\"{id}\"], \"color\": {{\"index\": 1}}}}"),
            };
            let members = if takes.is_empty() {
                format!("a `{kind}` takes only the look ({})", SET_LOOK.join(", "))
            } else {
                format!("a `{kind}` takes {} and the look ({})", takes.join(", "), SET_LOOK.join(", "))
            };
            return Err(bad(cmd, format!("`{k}` does not apply to {id}, a `{kind}`: {members}; for example {example}")));
        }
    }
    let kinds: Vec<&EntityKind> = list.iter().filter_map(|h| d.entity(*h).map(|e| &e.kind)).collect();
    let mut e = Map::new();
    e.insert("ids".into(), hexes(&list));
    if let Some(l) = opt_record(d, cmd, p, "layer", Record::Layer)? {
        e.insert("layer".into(), json!(l));
    }
    let look = Look::read(d, cmd, p)?;
    if let Some(c) = look.color {
        e.insert("color".into(), serde_json::to_value(c).unwrap_or(Value::Null));
    }
    if let Some(lt) = look.linetype {
        e.insert("linetype".into(), json!(lt));
    }
    if let Some(w) = look.lineweight {
        e.insert("lineweight".into(), lineweight_engine(w));
    }
    if let Some(s) = look.ltscale {
        e.insert("ltscale".into(), json!(s));
    }
    if let Some(t) = look.opacity {
        e.insert("opacity".into(), crate::cmd::props::opacity_value(t));
    }
    if let Some(b) = opt_bool(cmd, p, "hidden")? {
        e.insert("hidden".into(), json!(b));
    }
    for key in ["start", "end", "center"] {
        if let Some(v) = opt_pt(cmd, p, key)? {
            e.insert(key.into(), p2(v));
        }
    }
    if let Some(v) = opt_pt(cmd, p, "at")? {
        e.insert("position".into(), p2(v));
    }
    for key in ["radius", "startAngle", "endAngle", "height", "rotation", "widthFactor", "width"] {
        if let Some(v) = opt_num(cmd, p, key)? {
            e.insert(key.into(), json!(v));
        }
    }
    if let Some(v) = opt_num(cmd, p, "patternScale")? {
        e.insert("scale".into(), json!(v));
    }
    if let Some(v) = opt_num(cmd, p, "patternAngle")? {
        e.insert("angle".into(), json!(v));
    }
    if let Some(v) = opt_bool(cmd, p, "closed")? {
        e.insert("closed".into(), json!(v));
    }
    for key in ["text", "pattern", "textOverride"] {
        if let Some(v) = opt_str(cmd, p, key)? {
            e.insert(key.into(), json!(v));
        }
    }
    if let Some(style) = get(p, "style") {
        let dims = kinds.iter().all(|k| matches!(k, EntityKind::Dimension(_)));
        let texts = kinds.iter().all(|k| matches!(k, EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::AttDef(_)));
        if dims {
            e.insert("dimStyle".into(), json!(ids::parse_record(d, cmd, "style", Record::DimStyle, style)?));
        } else if texts {
            e.insert("$textStyle".into(), json!(ids::parse_record(d, cmd, "style", Record::TextStyle, style)?));
        } else {
            return Err(bad(cmd, "`style`: give it for texts (a `textStyle:` id) or for dimensions (a `dimStyle:` id), not both in one call"));
        }
    }
    Ok(Step::of("object.setProperties", Value::Object(e)))
}

/// Refuses a call that would leave some of its `ids` as they are, naming each and why: an entity on
/// a locked layer, which the engine's command passes over for the person who selected it, and one
/// the drawing keeps as its file wrote it (`unknown`), whose geometry nothing here can move.
fn refuse_unchangeable(d: &Drawing, cmd: &str, p: &Value) -> Result<()> {
    let (locks, moves) = match cmd {
        "object.move" | "object.rotate" | "object.scale" => (true, true),
        "object.mirror" => (opt_bool(cmd, p, "erase")?.unwrap_or(false), true),
        // A copy in place moves nothing: what the drawing keeps as it came is copied as it came.
        "edit.duplicate" => (false, get(p, "delta").is_some() && delta(cmd, p, "delta")? != Vec2::ZERO),
        "object.array" => (false, true),
        "edit.delete" => (true, false),
        _ => return Ok(()),
    };
    let mut left: Vec<String> = Vec::new();
    for h in entities(d, cmd, p, "ids")? {
        let Some(entity) = d.entity(h) else { continue };
        let id = ids::entity(h);
        match &entity.kind {
            EntityKind::Unknown(u) if moves => left.push(format!("{id} is a kind of entity Kition CAD keeps but cannot change ({})", u.dxf_type)),
            _ if locks && d.layer(&entity.common.layer).is_some_and(|l| l.locked) => {
                left.push(format!("{id} is on the locked layer {}", ids::record(d, Record::Layer, &entity.common.layer)));
            }
            _ => {}
        }
    }
    if left.is_empty() {
        return Ok(());
    }
    // A long list is told by its first ids and its length: one answer has to hold it.
    const NAMED: usize = 20;
    let more = left.len().saturating_sub(NAMED);
    left.truncate(NAMED);
    let more = if more > 0 { format!("; and {more} more") } else { String::new() };
    Err(bad(cmd, format!("{}{more}. Nothing was changed: leave them out of `ids`, or unlock the layer (layer.set)", left.join("; "))))
}

/// Runs the offered command `cmd`; answers in typed ids.
pub fn run(s: &mut Session, cmd: &str, p: &Value) -> Result<Value> {
    if !p.is_object() && !p.is_null() {
        return Err(bad(cmd, format!("its parameters are an object, not {p}")));
    }
    let p = if p.is_null() { json!({}) } else { p.clone() };
    let step = main_step(s.doc()?, cmd, &p)?;
    match cmd {
        "object.query" => return query(s.doc()?, cmd, &p),
        "file.properties" => return properties(s, &p),
        // Its report; without `fix`, or with nothing to fix, the drawing stays the object it was,
        // so nothing is to save.
        "file.audit" => return Ok(typed_ids(engine(s, step.command, &step.params)?)),
        _ => {}
    }
    if step.space.is_some() && cmd != "viewport.add" {
        return create(s, cmd, &p, step);
    }
    refuse_unchangeable(s.doc()?, cmd, &p)?;
    let before = handles(s.doc()?);
    let layouts_before: Vec<String> = s.doc()?.layouts.iter().map(|l| l.name.clone()).collect();
    let mut params = step.params.clone();
    let rename = params.as_object_mut().and_then(|o| o.remove("$rename"));
    let from = params.as_object_mut().and_then(|o| o.remove("$from"));
    let text_style = params.as_object_mut().and_then(|o| o.remove("$textStyle"));
    match cmd {
        "dimensionStyle.add" => {
            let from = from.and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| "Standard".into());
            let current = s.doc()?.header.str("DIMSTYLE", "Standard");
            s.doc_mut()?.header.set_str("DIMSTYLE", &from);
            let r = engine(s, step.command, &params);
            s.doc_mut()?.header.set_str("DIMSTYLE", &current);
            r?;
        }
        "object.set" => {
            let value = opt_str(cmd, &p, "text")?.map(str::to_owned);
            let text_override = opt_str(cmd, &p, "textOverride")?.map(str::to_owned);
            // Keep the original codes when the agent writes the same words back.
            let mut contents: BTreeMap<Handle, String> = BTreeMap::new();
            if value.is_some() || text_override.is_some() {
                let d = s.doc()?;
                for h in entities(d, cmd, &p, "ids")? {
                    let new = match (d.entity(h).map(|e| &e.kind), &value, &text_override) {
                        (Some(EntityKind::Text(t) | EntityKind::AttDef(kition_cad_doc::Attrib { text: t, .. })), Some(v), _) => {
                            if plain_text(&t.value) == *v { t.value.clone() } else { text_from_plain(v) }
                        }
                        (Some(EntityKind::MText(t)), Some(v), _) => set_mtext(&t.contents, v),
                        (Some(EntityKind::Dimension(dm)), _, Some(v)) => set_mtext(&dm.text, v),
                        _ => continue,
                    };
                    contents.insert(h, new);
                }
            }
            let fields = params.as_object().map_or(0, |o| o.len());
            if fields > 1 {
                engine(s, step.command, &params)?;
            }
            for (h, new) in contents {
                s.doc_mut()?
                    .modify_entity(h, |e| match &mut e.kind {
                        EntityKind::Text(t) | EntityKind::AttDef(kition_cad_doc::Attrib { text: t, .. }) => t.value = new,
                        EntityKind::MText(t) => t.contents = new,
                        EntityKind::Dimension(dm) => dm.text = new,
                        _ => {}
                    })
                    .map_err(|e| EngineError::Other(e.to_string()))?;
            }
            // An attribute definition's text members, which the engine's property command leaves
            // to the definition dialog: written here, by the names object.query reads.
            let at = opt_pt(cmd, &p, "at")?;
            let (height, rotation, width_factor) = (opt_num(cmd, &p, "height")?, opt_num(cmd, &p, "rotation")?, opt_num(cmd, &p, "widthFactor")?);
            let invisible = opt_bool(cmd, &p, "invisible")?;
            if at.is_some() || height.is_some() || rotation.is_some() || width_factor.is_some() || invisible.is_some() {
                let list = entities(s.doc()?, cmd, &p, "ids")?;
                let d = s.doc_mut()?;
                for h in list {
                    d.modify_entity(h, |e| {
                        if let EntityKind::AttDef(a) = &mut e.kind {
                            if let Some(flag) = invisible {
                                a.hidden = flag;
                            }
                            let t = &mut a.text;
                            if let Some(x) = height.filter(|x| *x > 0.0) {
                                t.height = x;
                            }
                            if let Some(x) = rotation {
                                t.rotation = x.to_radians();
                            }
                            if let Some(x) = width_factor.filter(|x| *x > 0.0) {
                                t.width_factor = x;
                            }
                            if let Some(to) = at {
                                let delta = to - t.justify_point();
                                for q in std::iter::once(&mut t.insert).chain(t.align_pt.as_mut()) {
                                    q.x += delta.x;
                                    q.y += delta.y;
                                }
                            }
                        }
                    })
                    .map_err(|e| EngineError::Other(e.to_string()))?;
                }
            }
            if let Some(name) = text_style.as_ref().and_then(Value::as_str) {
                let list = entities(s.doc()?, cmd, &p, "ids")?;
                let d = s.doc_mut()?;
                for h in list {
                    d.modify_entity(h, |e| match &mut e.kind {
                        EntityKind::Text(t) | EntityKind::AttDef(kition_cad_doc::Attrib { text: t, .. }) => t.style = name.to_owned(),
                        EntityKind::MText(t) => t.style = name.to_owned(),
                        _ => {}
                    })
                    .map_err(|e| EngineError::Other(e.to_string()))?;
                }
            }
            return Ok(json!({ "changed": entities(s.doc()?, cmd, &p, "ids")?.len() }));
        }
        _ => {
            let answer = engine(s, step.command, &params)?;
            if cmd == "object.measure" {
                // A read: its answer is what was measured, the entities by their typed ids and
                // the points in the form an agent writes them.
                let mut answer = typed_ids(answer);
                for key in ["from", "to"] {
                    if let Some(q) = answer.get_mut(key) {
                        *q = engine_point(q);
                    }
                }
                if let Some(list) = answer.get_mut("points").and_then(Value::as_array_mut) {
                    list.iter_mut().for_each(|q| *q = engine_point(q));
                }
                return Ok(answer);
            }
            match cmd {
                "object.trim" => return Ok(typed_ids(json!({ "ids": answer["ids"] }))),
                "object.fillet" => return Ok(typed_ids(json!({ "id": answer["arc"] }))),
                "object.chamfer" => return Ok(typed_ids(json!({ "id": answer["line"] }))),
                _ => {}
            }
            if cmd == "viewport.add" {
                let h = answer["viewports"].get(0).and_then(Value::as_str).and_then(Handle::parse_hex);
                return h.map(|h| json!({ "id": ids::entity(h) })).ok_or_else(|| bad(cmd, "made no viewport"));
            }
            if cmd == "arrange.group" {
                let name = answer["name"].as_str().unwrap_or_default();
                return Ok(json!({ "id": ids::record(s.doc()?, Record::Group, name) }));
            }
        }
    }
    if let Some(to) = rename.as_ref().and_then(Value::as_str) {
        let from = params["name"].as_str().unwrap_or_default().to_owned();
        let id: &str = if cmd.starts_with("textStyle") { "textStyle.rename" } else { "dimensionStyle.rename" };
        engine(s, id, &json!({ "from": from, "to": to }))?;
    }
    s.doc_mut()?.ensure_record_ids();
    let d = s.doc()?;
    let made: Vec<Handle> = handles(d).difference(&before).copied().collect();
    let name = |key: &str| params[key].as_str().unwrap_or_default().to_owned();
    Ok(match cmd {
        "layer.add" => {
            let id = ids::record(d, Record::Layer, &name("name"));
            let extra: Map<String, Value> =
                ["on", "frozen", "locked", "plot", "description"].iter().filter_map(|k| get(&p, k).map(|v| ((*k).to_owned(), v.clone()))).collect();
            if !extra.is_empty() {
                let mut e = Value::Object(extra);
                e["name"] = json!(name("name"));
                engine(s, "layer.set", &e)?;
            }
            json!({ "id": id })
        }
        "linetype.add" => json!({ "id": ids::record(d, Record::Linetype, &name("load")) }),
        "textStyle.add" => json!({ "id": ids::record(d, Record::TextStyle, &name("name")) }),
        "dimensionStyle.add" => json!({ "id": ids::record(d, Record::DimStyle, &name("name")) }),
        "block.add" => json!({ "id": ids::record(d, Record::Block, &name("name")) }),
        "layout.add" => json!({ "id": ids::record(d, Record::Layout, &name("name")) }),
        "layout.duplicate" => {
            let added = d.layouts.iter().find(|l| {
                !d.layouts.is_empty()
                    && ids::record(d, Record::Layout, &l.name) != ids::record(d, Record::Layout, &name("from"))
                    && !layouts_before.contains(&l.name)
            });
            json!({ "id": added.map(|l| ids::record(d, Record::Layout, &l.name)) })
        }
        "object.offset" | "object.join" => match made.as_slice() {
            [one] => json!({ "id": ids::entity(*one) }),
            _ => json!({ "ids": made.iter().map(|h| ids::entity(*h)).collect::<Vec<_>>() }),
        },
        "edit.duplicate" | "object.mirror" | "object.explode" | "object.array" | "object.break" => {
            json!({ "ids": made.iter().map(|h| ids::entity(*h)).collect::<Vec<_>>() })
        }
        "layer.set"
        | "layer.delete"
        | "layer.merge"
        | "textStyle.set"
        | "textStyle.delete"
        | "dimensionStyle.set"
        | "dimensionStyle.delete"
        | "layout.rename"
        | "layout.delete"
        | "arrange.ungroup"
        | "file.setUnits"
        | "file.setLimits"
        | "plot.pageSetup"
        | "viewport.set" => json!({ "done": true }),
        _ => answer_typed(d, json!({ "done": true })),
    })
}

/// A point of an engine answer (`[x, y]`) as an agent reads it ([`ids::point_json`]).
fn engine_point(v: &Value) -> Value {
    match v.as_array().map(Vec::as_slice) {
        Some([x, y]) => ids::point_json(Vec2::new(x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0))),
        _ => v.clone(),
    }
}

/// `v` with every entity handle under an `id` or `ids` key as an agent names it (`entity:<hex>`).
fn typed_ids(mut v: Value) -> Value {
    fn typed(h: &mut Value) {
        let text = h.as_str().filter(|t| !t.contains(':') && Handle::parse_hex(t).is_some()).map(|t| format!("entity:{t}"));
        if let Some(t) = text {
            *h = json!(t);
        }
    }
    fn walk(v: &mut Value) {
        match v {
            Value::Object(o) => {
                for (k, item) in o.iter_mut() {
                    if k == "id" {
                        typed(item);
                    } else if k == "ids" && item.is_array() {
                        item.as_array_mut().into_iter().flatten().for_each(typed);
                    } else {
                        walk(item);
                    }
                }
            }
            Value::Array(list) => list.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    v
}

fn answer_typed(_d: &Drawing, v: Value) -> Value {
    v
}

/// A create: draws in its space on its layer, with its look, leaving the person's space,
/// selection and current layer as they were.
fn create(s: &mut Session, cmd: &str, p: &Value, step: Step) -> Result<Value> {
    let look = Look::read(s.doc()?, cmd, p)?;
    let space = step.space.clone().unwrap_or_default();
    let layer = step.layer.clone().unwrap_or_else(|| "0".into());
    let style = match cmd {
        "text.add" | "multilineText.add" => {
            Some(("TEXTSTYLE", opt_record(s.doc()?, cmd, p, "style", Record::TextStyle)?.or_else(|| standard(s.doc().ok()?, Record::TextStyle))))
        }
        "dimension.add" => {
            Some(("DIMSTYLE", opt_record(s.doc()?, cmd, p, "style", Record::DimStyle)?.or_else(|| standard(s.doc().ok()?, Record::DimStyle))))
        }
        _ => None,
    };
    let mut params = step.params.clone();
    if cmd == "text.add" && params.get("height").is_none() {
        let fixed = style.as_ref().and_then(|(_, n)| n.as_ref()).and_then(|n| s.doc().ok()?.text_style(n).map(|t| t.height)).filter(|h| *h > 0.0);
        params["height"] = json!(fixed.unwrap_or(2.5));
    }
    let before = handles(s.doc()?);
    let kept = s.editor_state();
    let previous_layer = s.layer_override.replace(layer.clone());
    let previous_style = match &style {
        Some((var, Some(name))) => {
            let was = s.doc()?.header.str(var, "Standard");
            s.doc_mut()?.header.set_str(var, name);
            Some((*var, was))
        }
        _ => None,
    };
    let result = s.set_call_context(Some(space), Some(Vec::new())).and_then(|()| engine(s, step.command, &params));
    s.layer_override = previous_layer;
    if let Some((var, was)) = previous_style {
        s.doc_mut()?.header.set_str(var, &was);
    }
    if let Some(kept) = kept {
        s.restore_editor_state(&kept)?;
    }
    result?;
    let made: Vec<Handle> = handles(s.doc()?).difference(&before).copied().collect();
    let Some(first) = made.first().copied() else { return Err(bad(cmd, "made nothing")) };
    let d = s.doc_mut()?;
    for h in &made {
        d.modify_entity(*h, |e| {
            e.common.layer = layer.clone();
            e.common.color = look.color.unwrap_or_default();
            e.common.linetype = look.linetype.clone().unwrap_or_else(|| "ByLayer".into());
            e.common.lineweight = look.lineweight.unwrap_or_default();
            e.common.ltscale = look.ltscale.unwrap_or(1.0);
            e.common.transparency = look.opacity.unwrap_or_default();
        })
        .map_err(|e| EngineError::Other(e.to_string()))?;
    }
    if cmd == "dimension.add"
        && let Some(t) = opt_str(cmd, p, "text")?
    {
        engine(s, "object.setProperties", &json!({ "ids": [first.hex()], "textOverride": mtext_from_plain(t) }))?;
    }
    Ok(json!({ "id": ids::entity(first) }))
}

fn standard(d: &Drawing, kind: Record) -> Option<String> {
    match kind {
        Record::TextStyle => d.text_style("Standard").map(|t| t.name.clone()),
        Record::DimStyle => d.dim_style("Standard").map(|t| t.name.clone()),
        _ => None,
    }
}

/// The length of the entities one answer of `object.query` holds, as JSON: Kition's run tool cuts a
/// step's answer to 8,000 bytes, and a cut list would no longer be what `returned` counts.
const PAGE_BYTES: usize = 7_800;

/// `object.query`: entities of one space in the agent's form ([`super::read::entity`]). `returned`
/// is how many the answer holds: at most `limit`, and no more than fit ([`PAGE_BYTES`], but
/// always one); while more match, `nextOffset` says where the next page starts.
fn query(d: &Drawing, cmd: &str, p: &Value) -> Result<Value> {
    let space = get(p, "layout").map(|v| ids::parse_space(d, cmd, "layout", v)).transpose()?.unwrap_or(Space::Model);
    let kind = crate::cmd::kind_param(cmd, p, "kind")?;
    let layer = opt_record(d, cmd, p, "layer", Record::Layer)?;
    let window = match get(p, "window") {
        None => None,
        Some(w) => {
            let a = w
                .as_array()
                .filter(|a| a.len() == 2)
                .ok_or_else(|| bad(cmd, format!("`window` is {w}: write two corners [a, b], each {}", ids::POINT)))?;
            Some(kition_cad_geom::Bounds2::new(ids::point2(cmd, "window", &a[0])?, ids::point2(cmd, "window", &a[1])?))
        }
    };
    let limit = opt_int(cmd, p, "limit")?.map_or(200, |n| n.max(0) as usize);
    let offset = opt_int(cmd, p, "offset")?.map_or(0, |n| n.max(0) as usize);
    let Some(store) = d.space(&space) else { return Ok(json!({ "count": 0, "entities": [] })) };
    let tol = window.as_ref().map(crate::select::window_tol).unwrap_or(0.0);
    let matches: Vec<_> = store
        .iter()
        .filter(|e| kind.is_none_or(|k| e.kind.kind_name() == k))
        .filter(|e| layer.as_ref().is_none_or(|l| e.common.layer.eq_ignore_ascii_case(l)))
        .filter(|e| window.as_ref().is_none_or(|w| crate::select::in_window(d, e, None, w, false, tol)))
        .collect();
    let mut page: Vec<Value> = Vec::new();
    let mut bytes = 0;
    for e in matches.iter().skip(offset).take(limit) {
        let entity = super::read::entity(d, e);
        bytes += entity.to_string().len() + 1;
        if bytes > PAGE_BYTES && !page.is_empty() {
            break;
        }
        page.push(entity);
    }
    let next = offset + page.len();
    let mut answer = json!({ "count": matches.len(), "returned": page.len(), "offset": offset, "entities": page });
    if answer["returned"] != 0 && next < matches.len() {
        answer["nextOffset"] = json!(next);
    }
    Ok(answer)
}

/// `file.properties`: the facts, and the settings an agent reads and sets.
fn properties(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(set) = get(p, "set").and_then(Value::as_object) {
        let d = s.doc_mut()?;
        for (k, v) in set {
            match k.as_str() {
                "linetypeScale" => d.header.set("LTSCALE", kition_cad_doc::HVal::Real(v.as_f64().unwrap_or(1.0))),
                "dimensionScale" => {
                    d.header.set("DIMSCALE", kition_cad_doc::HVal::Real(v.as_f64().unwrap_or(1.0)));
                }
                "pointMode" => d.header.set_i64("PDMODE", v.as_i64().unwrap_or(0)),
                _ => d.header.set("PDSIZE", kition_cad_doc::HVal::Real(v.as_f64().unwrap_or(0.0))),
            }
        }
    }
    let facts = engine(s, "file.properties", &json!({}))?;
    let h = &s.doc()?.header;
    // The units and limits by the names file.setUnits and file.setLimits take.
    let mut units = json!({
        "lengthPrecision": h.i64("LUPREC", 4),
        "anglePrecision": h.i64("AUPREC", 0),
    });
    if let Some(w) = usize::try_from(h.i64("LUNITS", 2) - 1).ok().and_then(|i| LENGTH_FORMATS.get(i)) {
        units["lengthFormat"] = json!(w);
    }
    if let Some(w) = usize::try_from(h.i64("AUNITS", 0)).ok().and_then(|i| ANGLE_FORMATS.get(i)) {
        units["angleFormat"] = json!(w);
    }
    let code = h.i64("INSUNITS", 0);
    if let Some((_, w)) = kition_cad_doc::INSERT_UNIT_WORDS.iter().find(|(c, _)| i64::from(*c) == code) {
        units["insertUnits"] = json!(w);
    }
    let corner = |name: &str| serde_json::to_value(h.point(name).unwrap_or_default()).unwrap_or(Value::Null);
    Ok(json!({
        "facts": facts["facts"],
        "settings": {
            "linetypeScale": h.f64("LTSCALE", 1.0),
            "dimensionScale": h.f64("DIMSCALE", 1.0),
            "pointMode": h.i64("PDMODE", 0),
            "pointSize": h.f64("PDSIZE", 0.0),
        },
        "units": units,
        "limits": { "min": corner("LIMMIN"), "max": corner("LIMMAX") },
    }))
}
