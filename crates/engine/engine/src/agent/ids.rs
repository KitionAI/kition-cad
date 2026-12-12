//! How an agent names the drawing's objects and writes its values (decisions batch 4, E1–E6):
//! typed id strings only, points as `{x, y}` objects (`z` optional), colours as `kdm.Color`, and
//! one "by layer" form for every value that has one. Numbers, names, arrays and strings read as
//! points, and pick points name nothing here: each is refused with the one form there is.

use kition_cad_color::Color;
use kition_cad_doc::{Drawing, Handle, Lineweight, Space, Transparency};
use kition_cad_geom::Vec2;
use serde_json::{Value, json};

use crate::EngineError;

type Result<T> = std::result::Result<T, EngineError>;

pub(crate) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

/// The id of model space, the one space that is not a layout record.
pub const MODEL: &str = "layout:model";

/// An entity's id: `entity:<handle in hexadecimal>`.
pub fn entity(h: Handle) -> String {
    format!("entity:{}", h.hex())
}

/// The kinds of named record an agent names, with the word the drawing keys their ids by and the
/// prefix of their id (the command namespace's word).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Layer,
    Linetype,
    TextStyle,
    DimStyle,
    Block,
    Layout,
    Group,
}

impl Record {
    /// The word the drawing keys the record's id under (`Drawing::record_names`).
    pub fn key(self) -> &'static str {
        match self {
            Record::Layer => "layer",
            Record::Linetype => "linetype",
            Record::TextStyle => "textstyle",
            Record::DimStyle => "dimstyle",
            Record::Block => "block",
            Record::Layout => "layout",
            Record::Group => "group",
        }
    }
    /// The id's prefix, with its colon.
    pub fn prefix(self) -> &'static str {
        match self {
            Record::Layer => "layer:",
            Record::Linetype => "linetype:",
            Record::TextStyle => "textStyle:",
            Record::DimStyle => "dimStyle:",
            Record::Block => "block:",
            Record::Layout => "layout:",
            Record::Group => "group:",
        }
    }
    fn what(self) -> &'static str {
        match self {
            Record::Layer => "layer",
            Record::Linetype => "linetype",
            Record::TextStyle => "text style",
            Record::DimStyle => "dimension style",
            Record::Block => "block",
            Record::Layout => "layout",
            Record::Group => "group",
        }
    }
    /// The kept command that makes a record of this kind, where an agent has one.
    fn maker(self) -> Option<&'static str> {
        match self {
            Record::Layer => Some("layer.add"),
            Record::Linetype => Some("linetype.add"),
            Record::Block => Some("block.add"),
            Record::Layout => Some("layout.add"),
            Record::Group => Some("arrange.group"),
            Record::TextStyle | Record::DimStyle => None,
        }
    }
    fn example(self) -> &'static str {
        match self {
            Record::Layer => "\"layer:Walls\"",
            Record::Linetype => "\"linetype:DASHED\"",
            Record::TextStyle => "\"textStyle:Standard\"",
            Record::DimStyle => "\"dimStyle:Standard\"",
            Record::Block => "\"block:Door\"",
            Record::Layout => "\"layout:Layout1\" (model space: \"layout:model\")",
            Record::Group => "\"group:G1\"",
        }
    }
}

/// The id of the record of kind `kind` named `name` (the identity the drawing keeps for it, which
/// a rename does not change).
pub fn record(d: &Drawing, kind: Record, name: &str) -> String {
    format!("{}{}", kind.prefix(), d.record_id(kind.key(), name, 0).unwrap_or(name))
}

/// The id of a space: [`MODEL`] or its layout's.
pub fn space(d: &Drawing, space: &Space) -> String {
    match space {
        Space::Model => MODEL.to_owned(),
        Space::Paper(name) => record(d, Record::Layout, name),
    }
}

fn names_of(d: &Drawing, kind: Record) -> Vec<String> {
    match kind {
        Record::Layer => d.layers.iter().map(|r| r.name.clone()).collect(),
        Record::Linetype => d.linetypes.iter().map(|r| r.name.clone()).collect(),
        Record::TextStyle => d.text_styles.iter().map(|r| r.name.clone()).collect(),
        Record::DimStyle => d.dim_styles.iter().map(|r| r.name.clone()).collect(),
        Record::Block => d.blocks.keys().filter(|n| !n.starts_with('*')).cloned().collect(),
        Record::Layout => d.layouts.iter().map(|r| r.name.clone()).collect(),
        Record::Group => d.groups.iter().map(|r| r.name.clone()).collect(),
    }
}

/// The name of the record `id` names, as the drawing spells it now.
pub fn record_name(d: &Drawing, kind: Record, id: &str) -> Option<String> {
    let key = id.strip_prefix(kind.prefix())?;
    names_of(d, kind).into_iter().find(|name| d.record_id(kind.key(), name, 0).unwrap_or(name) == key)
}

/// Reads `v`, given for `key`, as the id of a record of kind `kind`; answers its name.
pub fn parse_record(d: &Drawing, cmd: &str, key: &str, kind: Record, v: &Value) -> Result<String> {
    let listed = || {
        let ids: Vec<String> = names_of(d, kind).iter().take(12).map(|n| record(d, kind, n)).collect();
        if ids.is_empty() { String::new() } else { format!(" (the drawing's: {})", ids.join(", ")) }
    };
    let Some(text) = v.as_str() else {
        return Err(bad(cmd, format!("`{key}` is {v}: a {} is named by its id, a string such as {}", kind.what(), kind.example())));
    };
    if !text.starts_with(kind.prefix()) {
        return Err(bad(
            cmd,
            format!(
                "`{key}` is {text:?}: a {} is named by its id `{}…`, such as {}, as cad_inspect and object.query read it; a name names nothing",
                kind.what(),
                kind.prefix(),
                kind.example()
            ),
        ));
    }
    record_name(d, kind, text).ok_or_else(|| {
        let make = kind.maker().map(|maker| format!("; {maker} makes one, earlier in the run")).unwrap_or_default();
        bad(cmd, format!("`{key}`: the drawing has no {} `{text}`{}{make}", kind.what(), listed()))
    })
}

/// Reads `v`, given for `key`, as a space: [`MODEL`] or a layout's id.
pub fn parse_space(d: &Drawing, cmd: &str, key: &str, v: &Value) -> Result<Space> {
    if v.as_str() == Some(MODEL) {
        return Ok(Space::Model);
    }
    parse_record(d, cmd, key, Record::Layout, v).map(Space::Paper)
}

/// Reads `v`, given for `key`, as an entity's id; the entity must be in the drawing (in a space).
pub fn parse_entity(d: &Drawing, cmd: &str, key: &str, v: &Value) -> Result<Handle> {
    let form = "an entity is named by its id, a string such as \"entity:1A2\", as object.query reads it";
    let h = match v.as_str() {
        Some(text) => match text.strip_prefix("entity:").and_then(Handle::parse_hex) {
            Some(h) => h,
            None => return Err(bad(cmd, format!("`{key}` is {text:?}: {form}"))),
        },
        None => return Err(bad(cmd, format!("`{key}` is {v}: {form}; a number names nothing"))),
    };
    if d.entity(h).is_none() {
        return Err(bad(cmd, format!("`{key}`: the drawing has no entity {} (object.query lists them)", entity(h))));
    }
    Ok(h)
}

/// Reads `ids`, a non-empty array of entity ids, without repeats.
pub fn parse_entities(d: &Drawing, cmd: &str, key: &str, v: Option<&Value>) -> Result<Vec<Handle>> {
    let Some(v) = v else { return Err(bad(cmd, format!("`{key}` is required: [\"entity:…\", …]"))) };
    let Some(list) = v.as_array() else {
        return Err(bad(cmd, format!("`{key}` is {v}: write an array of entity ids, as [\"entity:1A2\"]")));
    };
    if list.is_empty() {
        return Err(bad(cmd, format!("`{key}` is empty: name at least one entity, as [\"entity:1A2\"]")));
    }
    let mut out: Vec<Handle> = Vec::with_capacity(list.len());
    for item in list {
        let h = parse_entity(d, cmd, key, item)?;
        if !out.contains(&h) {
            out.push(h);
        }
    }
    Ok(out)
}

/// A finite number given for `key`.
pub fn number(cmd: &str, key: &str, v: &Value) -> Result<f64> {
    v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write a number")))
}

/// The one form of a point, as a refusal says it.
pub const POINT: &str = r#"a point {x, y} ("z" left out: 0), as cad_query and object.query read it, such as {"x": 10, "y": 20}"#;

/// The one form of a displacement or direction, as a refusal says it.
pub const VECTOR: &str = r#"a displacement {x, y} ("z" left out: 0), such as {"x": 10, "y": 0}"#;

/// `{x, y, z?}`: x and y numbers, z a number when given; no other member, nothing else.
fn xyz(v: &Value) -> Option<[f64; 3]> {
    let o = v.as_object()?;
    if !o.keys().all(|k| matches!(k.as_str(), "x" | "y" | "z")) {
        return None;
    }
    let n = |k: &str| o.get(k).map(|v| v.as_f64().filter(|x| x.is_finite()));
    let (x, y) = (n("x")??, n("y")??);
    let z = match n("z") {
        None => 0.0,
        Some(z) => z?,
    };
    Some([x, y, z])
}

fn planar(cmd: &str, key: &str, v: &Value, form: &str) -> Result<Vec2> {
    let [x, y, z] = xyz(v).ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write {form}")))?;
    if z != 0.0 {
        return Err(bad(cmd, format!("`{key}` is {v}: it lies in the drawing's plane, so its z is 0 or left out; write {form}")));
    }
    Ok(Vec2::new(x, y))
}

/// A point in the plane, `{x, y}` (`z` left out or 0); nothing else is a point here.
pub fn point2(cmd: &str, key: &str, v: &Value) -> Result<Vec2> {
    planar(cmd, key, v, POINT)
}

/// A displacement or a direction in the plane, `{x, y}` (`z` left out or 0).
pub fn vector2(cmd: &str, key: &str, v: &Value) -> Result<Vec2> {
    planar(cmd, key, v, VECTOR)
}

/// A point in space, `{x, y, z}` (`z` left out: 0).
pub fn point3(cmd: &str, key: &str, v: &Value) -> Result<[f64; 3]> {
    xyz(v).ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write {POINT}")))
}

/// A list of at least `min` planar points.
pub fn points2(cmd: &str, key: &str, v: &Value, min: usize) -> Result<Vec<Vec2>> {
    let list = v.as_array().ok_or_else(|| bad(cmd, format!("`{key}` is {v}: write a list of points, each {POINT}")))?;
    if list.len() < min {
        return Err(bad(cmd, format!("`{key}` has {} points: it needs at least {min}", list.len())));
    }
    list.iter().map(|p| point2(cmd, key, p)).collect()
}

/// A point for the engine's own commands: `[x, y]`.
pub fn p2(p: Vec2) -> Value {
    json!([p.x, p.y])
}

/// A point in the plane as an agent reads it: `{x, y}`, the form it writes and cad_query reads.
pub fn point_json(p: Vec2) -> Value {
    json!({ "x": p.x, "y": p.y })
}

/// The colour forms, as a refusal says them.
pub const COLOR: &str = r##"kdm.Color: {"index": 1 to 255}, {"rgb": "#RRGGBB"}, {"byLayer": true} or {"byBlock": true}"##;

pub fn color(cmd: &str, key: &str, v: &Value) -> Result<Color> {
    serde_json::from_value(v.clone()).map_err(|_| bad(cmd, format!("`{key}` is {v}: write {COLOR}")))
}

/// A layer's colour: an index or an rgb (a layer is not by layer or by block).
pub fn layer_color(cmd: &str, key: &str, v: &Value) -> Result<Color> {
    match color(cmd, key, v)? {
        Color::ByLayer | Color::ByBlock => {
            Err(bad(cmd, format!("`{key}` is {v}: a layer's colour is {{\"index\": 1 to 255}} or {{\"rgb\": \"#RRGGBB\"}}")))
        }
        c => Ok(c),
    }
}

/// "By layer" and "by block", one form for every value that has them.
fn inherited(v: &Value) -> Option<&'static str> {
    let o = v.as_object().filter(|o| o.len() == 1)?;
    match (o.get("byLayer"), o.get("byBlock")) {
        (Some(Value::Bool(true)), _) => Some("ByLayer"),
        (_, Some(Value::Bool(true))) => Some("ByBlock"),
        _ => None,
    }
}

pub const LINEWEIGHT: &str = r#"{"byLayer": true}, {"byBlock": true}, {"default": true} or {"width": 25} (hundredths of a millimetre, 0 to 211)"#;

pub fn lineweight(cmd: &str, key: &str, v: &Value) -> Result<Lineweight> {
    let refuse = || bad(cmd, format!("`{key}` is {v}: write {LINEWEIGHT}"));
    match inherited(v) {
        Some("ByLayer") => return Ok(Lineweight::ByLayer),
        Some(_) => return Ok(Lineweight::ByBlock),
        None => {}
    }
    let o = v.as_object().filter(|o| o.len() == 1).ok_or_else(refuse)?;
    if o.get("default") == Some(&Value::Bool(true)) {
        return Ok(Lineweight::Default);
    }
    let w = o.get("width").and_then(Value::as_u64).filter(|w| *w <= 211).ok_or_else(refuse)?;
    Ok(Lineweight::Mm100(w as u16))
}

pub fn lineweight_json(w: Lineweight) -> Value {
    match w {
        Lineweight::ByLayer => json!({ "byLayer": true }),
        Lineweight::ByBlock => json!({ "byBlock": true }),
        Lineweight::Default => json!({ "default": true }),
        Lineweight::Mm100(w) => json!({ "width": w }),
    }
}

pub const OPACITY: &str = r#"{"byLayer": true}, {"byBlock": true} or {"amount": 0.5} (0.1 to 1, 1 opaque)"#;

pub fn opacity(cmd: &str, key: &str, v: &Value) -> Result<Transparency> {
    let refuse = || bad(cmd, format!("`{key}` is {v}: write {OPACITY}"));
    match inherited(v) {
        Some("ByLayer") => return Ok(Transparency::ByLayer),
        Some(_) => return Ok(Transparency::ByBlock),
        None => {}
    }
    let o = v.as_object().filter(|o| o.len() == 1).ok_or_else(refuse)?;
    let amount = o.get("amount").and_then(Value::as_f64).filter(|a| (0.1..=1.0).contains(a)).ok_or_else(refuse)?;
    Ok(Transparency::Percent(((1.0 - amount) * 100.0).round().clamp(0.0, 90.0) as u8))
}

pub fn opacity_json(t: Transparency) -> Value {
    match t {
        Transparency::ByLayer => json!({ "byLayer": true }),
        Transparency::ByBlock => json!({ "byBlock": true }),
        Transparency::Percent(p) => json!({ "amount": (100.0 - f64::from(p)) / 100.0 }),
    }
}

pub const LINETYPE: &str = r#"a linetype's id ("linetype:DASHED"), {"byLayer": true} or {"byBlock": true}"#;

/// An entity's linetype: answers the name the drawing stores (`ByLayer`, `ByBlock` or a loaded
/// linetype's name).
pub fn linetype(d: &Drawing, cmd: &str, key: &str, v: &Value) -> Result<String> {
    if let Some(word) = inherited(v) {
        return Ok(word.to_owned());
    }
    if !v.is_string() {
        return Err(bad(cmd, format!("`{key}` is {v}: write {LINETYPE}")));
    }
    parse_record(d, cmd, key, Record::Linetype, v)
}

/// A layer's linetype: a loaded linetype's id only.
pub fn layer_linetype(d: &Drawing, cmd: &str, key: &str, v: &Value) -> Result<String> {
    parse_record(d, cmd, key, Record::Linetype, v)
}

pub fn linetype_json(d: &Drawing, name: &str) -> Value {
    match name.to_ascii_lowercase().as_str() {
        "bylayer" | "" => json!({ "byLayer": true }),
        "byblock" => json!({ "byBlock": true }),
        _ => json!(record(d, Record::Linetype, name)),
    }
}
