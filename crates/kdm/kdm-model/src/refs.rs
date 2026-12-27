//! Handles stored as data, inside the JSON of a register: written as the object id of the entity
//! they name, read back as that entity's handle (`tests/id_fields.rs` lists every model field
//! that holds a handle, so a new one fails a test until it is handled here):
//! - a dimension's associations: `assoc[].id` and an intersection snap's `other`
//!   (`{"kind":"intersection","other":…}`);
//! - a group's `members`;
//! - a constraint's `refs[].id`;
//! - the parametric settings' `barExceptions` and `dimExceptions`.
//!
//! A handle that names no entity of the view (a file's dangling reference) is written as
//! `"#<hex>"` and read back as that handle; an object id the reader does not hold (an entity a
//! merge deleted) reads as "none": the reference is dropped.
//!
//! Header values are written with their kind (`{"kind":"integer","value":…}`, `real`, `string`,
//! `point` with `[x, y, z]`): the KDM writes a whole double as an integer, and an untagged real
//! would read back as an integer variable.

use kition_cad_doc::geom::Vec3;
use kition_cad_doc::{EntityKind, HVal, Handle};
use kition_kit::kdm::ObjectId;
use serde_json::{Value, json};

use crate::{Ids, KdmResult, kdm_err};

/// The largest integer every KDM implementation reads back exactly.
const SAFE: u64 = 1 << 53;

/// A handle as written: the object id of the entity it names, else `"#<hex>"`.
pub(crate) fn handle_out(h: Handle, ids: &Ids) -> Value {
    match ids.entities.object(h) {
        Some(object) => Value::String(object.as_str().to_owned()),
        None => Value::String(format!("#{:X}", h.0)),
    }
}

/// A handle read back: `None` when it names an entity the reader does not hold.
pub(crate) fn handle_in(v: &Value, ids: &Ids) -> Option<Handle> {
    match v {
        Value::String(s) => match s.strip_prefix('#') {
            Some(hex) => Handle::parse_hex(hex),
            None => ids.entities.local(&ObjectId::from_string(s.as_str())),
        },
        Value::Number(n) => n.as_u64().map(Handle),
        _ => None,
    }
}

/// Every handle-valued slot of an entity's `kind` JSON (a dimension's associations).
fn each_kind_handle(v: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    if v.get("kind").and_then(Value::as_str) != Some("dimension") {
        return;
    }
    let Some(assoc) = v.get_mut("assoc").and_then(Value::as_array_mut) else { return };
    for a in assoc {
        if let Some(h) = a.get_mut("id") {
            f(h);
        }
        if let Some(other) = a.get_mut("snap").and_then(|s| s.get_mut("other")) {
            f(other);
        }
    }
}

/// The editable DXF body. The geometry register can also arrive from an older
/// checkpoint or a direct object-model write carrying the string at this path.
pub(crate) fn body_path(kind: &Value) -> Option<&'static str> {
    match kind["kind"].as_str()? {
        "text" => Some("/value"),
        "mText" | "mtext" => Some("/contents"),
        "dimension" => Some("/text"),
        "attDef" | "attdef" => Some("/text/value"),
        _ => None,
    }
}

/// The label's slot in a kind's register, made (holding `null`, in memory only, never written)
/// when the register leaves it out: a register whose label is the entity's `text` field does not
/// hold it.
pub(crate) fn body_slot(kind: &mut Value) -> Option<&mut Value> {
    let path = body_path(kind)?;
    let (parent, key) = path.rsplit_once('/')?;
    let parent = if parent.is_empty() { kind } else { kind.pointer_mut(parent)? };
    Some(parent.as_object_mut()?.entry(key).or_insert(Value::Null))
}

/// Takes the label out of a kind's register (the member is left out, never written as `null`).
pub(crate) fn split_body(kind: &mut Value) -> Option<String> {
    let path = body_path(kind)?;
    let (parent, key) = path.rsplit_once('/')?;
    let parent = if parent.is_empty() { kind } else { kind.pointer_mut(parent)? };
    parent.as_object_mut()?.remove(key)?.as_str().map(str::to_owned)
}

/// A text field's characters as a change journal gives its value (a string, or its runs).
fn text_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(runs) => runs.iter().filter_map(|run| run.get("insert").and_then(Value::as_str)).collect(),
        _ => String::new(),
    }
}

/// An entity's kind as it was at an earlier moment: `before` holds the values then of the fields
/// that changed since (`kind`, the geometry register; `text`, the label; `removedText`), `now` the
/// kind as it is now. `inline` says that the register keeps its label inline
/// (`crate::inline_text`): typing into such a label leaves its register as it was, so the label
/// then cannot be told once `text` or `removedText` changed (`None`), nor for an object without
/// a kind now whose label did not change.
pub(crate) fn kind_then(now: Option<&EntityKind>, before: &serde_json::Map<String, Value>, inline: bool, ids: &Ids) -> KdmResult<Option<EntityKind>> {
    let label_changed = before.contains_key("text") || before.contains_key("removedText");
    if inline && label_changed {
        return Ok(None);
    }
    if !label_changed && !before.contains_key("kind") {
        return Ok(now.cloned());
    }
    let now = now.map(serde_json::to_value).transpose().map_err(kdm_err)?;
    let label = match before.get("text") {
        Some(text) => Some(text_value(text)),
        None => now.as_ref().and_then(|kind| kind.pointer(body_path(kind)?)?.as_str().map(str::to_owned)),
    };
    // The label goes where the kind keeps it; a kind with no label takes none.
    let fill = |kind: &mut Value| -> bool {
        let Some(slot) = body_slot(kind) else { return true };
        let Some(label) = &label else { return false };
        *slot = Value::String(label.clone());
        true
    };
    if let Some(register) = before.get("kind") {
        let mut register = register.clone();
        return if fill(&mut register) { kind_in(register, ids).map(Some) } else { Ok(None) };
    }
    let Some(mut kind) = now else { return Ok(None) };
    if !fill(&mut kind) {
        return Ok(None);
    }
    serde_json::from_value(kind).map(Some).map_err(kdm_err)
}

/// An entity's geometry register.
pub(crate) fn kind_out(kind: &EntityKind, ids: &Ids) -> KdmResult<Value> {
    if !crate::finite::is_finite(kind) {
        return Err(kdm_err("the drawing holds an object with infinite or undefined coordinates; it cannot be shared"));
    }
    let mut v = serde_json::to_value(kind).map_err(kdm_err)?;
    workspace_image_path(&mut v);
    if matches!(kind, EntityKind::Table(_))
        && let Some(cells) = v.get_mut("cells")
    {
        // The grid only: each cell's text is its `TableCell` object's (`crate::cells`).
        let rows = cells.as_array().ok_or_else(|| kdm_err("table cells must be rows"))?;
        *cells = Value::Object(
            rows.iter()
                .enumerate()
                .map(|(r, row)| {
                    let cols = row
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .map(|(c, v)| {
                            let mut cell = v.clone();
                            if let Some(cell) = cell.as_object_mut() {
                                cell.remove("text");
                            }
                            (c.to_string(), cell)
                        })
                        .collect();
                    (r.to_string(), Value::Object(cols))
                })
                .collect(),
        );
    }
    each_kind_handle(&mut v, &mut |slot| {
        if let Some(h) = slot.as_u64() {
            *slot = handle_out(Handle(h), ids);
        }
    });
    Ok(v)
}

/// A raster image's file as the KDM state keeps it: a path relative to the drawing (`/`
/// separators, no `.` segment, and `..` only as the `../` it may begin with), or nothing. An
/// absolute path (`/…`, `~`, `C:\…`, `\\server\…`, a URL), often another computer's, stays only in
/// the exchange file it was read from (the DXF's IMAGEDEF): it is not written to the KDM state or a
/// `.kcad`. Nor is one with a backslash: a relative path has none any more once its exchange file is
/// read (`kition_cad_io`). Nothing else of a path is changed, so that the file asked for is the same
/// before a save and after it. Whether the steps up at the start stay in the workspace is the host's to
/// say when it is asked for the file: only it knows the drawing's folder.
pub fn workspace_path(path: &str) -> Option<String> {
    let mut below = path;
    while let Some(rest) = below.strip_prefix("../") {
        below = rest;
    }
    let up = &path[..path.len() - below.len()];
    let name = below.trim_start();
    let drive = name.as_bytes().get(1) == Some(&b':') && name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    if name.is_empty() || name.starts_with(['/', '~']) || drive || name.contains("://") || name.starts_with("file:") || path.contains('\\') {
        return None;
    }
    let parts: Vec<&str> = below.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
    if parts.is_empty() || parts.contains(&"..") || path.chars().any(char::is_control) {
        return None;
    }
    Some(format!("{up}{}", parts.join("/")))
}

/// An image `kind` (JSON) with its file's link (`file`, `{"kind":"media","target":{"path":…}}`)
/// as [`workspace_path`] keeps it, or without one; other kinds unchanged.
pub(crate) fn workspace_image_path(kind: &mut Value) {
    if kind.get("kind").and_then(Value::as_str) != Some("image") {
        return;
    }
    let kept = kind.pointer("/file/target/path").and_then(Value::as_str).and_then(workspace_path);
    match (kept, kind.pointer_mut("/file/target/path")) {
        (Some(path), Some(slot)) => *slot = Value::String(path),
        _ => {
            if let Some(kind) = kind.as_object_mut() {
                kind.remove("file");
            }
        }
    }
}

/// An entity's `kind` read back; a dimension's associations with entities the reader does not
/// hold are dropped. A table's cells read with empty text: their text is their `TableCell`
/// objects' (the reader fills it in).
pub fn kind_in(mut v: Value, ids: &Ids) -> KdmResult<EntityKind> {
    if v.get("kind").and_then(Value::as_str) == Some("table")
        && let Some(cells) = v.get_mut("cells")
    {
        fn ordered(v: &Value) -> KdmResult<Vec<Value>> {
            let m = v.as_object().ok_or_else(|| kdm_err("table cells must be indexed objects"))?;
            let mut rows = std::collections::BTreeMap::new();
            for (k, v) in m {
                rows.insert(k.parse::<usize>().map_err(kdm_err)?, v.clone());
            }
            if rows.keys().copied().ne(0..rows.len()) {
                return Err(kdm_err("table cell indices must be consecutive"));
            }
            Ok(rows.into_values().collect())
        }
        let rows = ordered(cells)?;
        let mut grid = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut cols = ordered(row)?;
            // The register holds no text: the reader fills it from the cell's `TableCell`.
            for cell in &mut cols {
                if let Some(cell) = cell.as_object_mut() {
                    cell.insert("text".into(), Value::String(String::new()));
                }
            }
            grid.push(Value::Array(cols));
        }
        *cells = Value::Array(grid);
    }
    if v.get("kind").and_then(Value::as_str) == Some("dimension")
        && let Some(assoc) = v.get_mut("assoc").and_then(Value::as_array_mut)
    {
        assoc.retain_mut(|a| {
            let mut ok = true;
            let mut fix = |slot: &mut Value| match handle_in(slot, ids) {
                Some(h) => *slot = json!(h.0),
                None => ok = false,
            };
            if let Some(h) = a.get_mut("id") {
                fix(h);
            }
            if let Some(other) = a.get_mut("snap").and_then(|s| s.get_mut("other")) {
                fix(other);
            }
            ok
        });
    }
    serde_json::from_value(v).map_err(kdm_err)
}

/// Whether a written handle names an object the predicate says is gone (a `"#<hex>"` handle
/// names no object, so it never is).
fn gone_ref(v: &Value, gone: &dyn Fn(&ObjectId) -> bool) -> bool {
    matches!(v, Value::String(s) if !s.starts_with('#') && gone(&ObjectId::from_string(s.as_str())))
}

/// Drops a dimension's associations with entities that are gone from its `kind` register;
/// answers whether it dropped any.
pub(crate) fn drop_gone_assoc(v: &mut Value, gone: &dyn Fn(&ObjectId) -> bool) -> bool {
    if v.get("kind").and_then(Value::as_str) != Some("dimension") {
        return false;
    }
    let Some(assoc) = v.get_mut("assoc").and_then(Value::as_array_mut) else { return false };
    let before = assoc.len();
    assoc.retain(|a| {
        let other = a.get("snap").and_then(|s| s.get("other"));
        !a.get("id").is_some_and(|h| gone_ref(h, gone)) && !other.is_some_and(|h| gone_ref(h, gone))
    });
    assoc.len() != before
}

/// Drops the handles naming entities that are gone from a JSON array at `v`; answers whether
/// it dropped any.
pub(crate) fn drop_gone(v: &mut Value, gone: &dyn Fn(&ObjectId) -> bool) -> bool {
    let Some(items) = v.as_array_mut() else { return false };
    let before = items.len();
    items.retain(|item| !gone_ref(item, gone));
    items.len() != before
}

/// Whether any of a constraint's `refs` names an entity that is gone.
pub(crate) fn refs_gone(v: &Value, gone: &dyn Fn(&ObjectId) -> bool) -> bool {
    v.as_array().is_some_and(|items| items.iter().any(|r| r.get("id").is_some_and(|h| gone_ref(h, gone))))
}

/// Handles in a JSON array at `v` (group members, exceptions), written.
pub(crate) fn handles_out(v: &mut Value, ids: &Ids) {
    if let Some(items) = v.as_array_mut() {
        for item in items {
            if let Some(h) = item.as_u64() {
                *item = handle_out(Handle(h), ids);
            }
        }
    }
}

/// Handles in a JSON array at `v`, read back; those the reader does not hold are dropped.
pub(crate) fn handles_in(v: &mut Value, ids: &Ids) {
    if let Some(items) = v.as_array_mut() {
        items.retain_mut(|item| match handle_in(item, ids) {
            Some(h) => {
                *item = json!(h.0);
                true
            }
            None => false,
        });
    }
}

/// The parametric settings' exception lists, through `f`.
pub(crate) fn each_parametric_list(v: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    if let Some(settings) = v.get_mut("settings") {
        for key in ["barExceptions", "dimExceptions"] {
            if let Some(list) = settings.get_mut(key) {
                f(list);
            }
        }
    }
}

/// A constraint's `refs`, through `f` (each reference's `id`).
pub(crate) fn each_ref_handle(v: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    if let Some(items) = v.as_array_mut() {
        for item in items {
            if let Some(h) = item.get_mut("id") {
                f(h);
            }
        }
    }
}

fn num_out(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else {
        // "NaN", "inf", "-inf": what `f64::from_str` reads back.
        Value::String(format!("{x}"))
    }
}

fn num_in(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// A header variable's register.
pub(crate) fn hval_out(v: &HVal) -> Value {
    match v {
        HVal::Int(i) if i.unsigned_abs() <= SAFE => json!({ "kind": "integer", "value": i }),
        HVal::Int(i) => json!({ "kind": "integer", "value": i.to_string() }),
        HVal::Real(r) => json!({ "kind": "real", "value": num_out(*r) }),
        HVal::Str(s) => json!({ "kind": "string", "value": s }),
        HVal::Point(p) => json!({ "kind": "point", "value": { "x": num_out(p.x), "y": num_out(p.y), "z": num_out(p.z) } }),
    }
}

/// A header variable read back (an untagged value, from another writer, as the model reads it).
pub(crate) fn hval_in(v: Value) -> Option<HVal> {
    let value = v.get("value");
    match v.get("kind").and_then(Value::as_str) {
        Some("integer") => match value? {
            Value::String(s) => s.parse().ok().map(HVal::Int),
            other => other.as_i64().map(HVal::Int),
        },
        Some("real") => num_in(value?).map(HVal::Real),
        Some("string") => value?.as_str().map(|s| HVal::Str(s.to_owned())),
        Some("point") => {
            let p = value?.as_object()?;
            let c = |k: &str| p.get(k).and_then(num_in);
            Some(HVal::Point(Vec3::new(c("x")?, c("y")?, c("z")?)))
        }
        Some(_) => None,
        None => serde_json::from_value(v).ok(),
    }
}
