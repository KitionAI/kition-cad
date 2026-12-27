//! Comment threads on a drawing (KitModel M23, KitCommon CM-C): the shared `CommentThread` and
//! `Comment` objects of `kition_kit::kdm::comment`, beside the drawing (nothing in the drawing
//! points at a thread). They live in the KDM state, so in a `.kcad` file too; a DXF has none.
//!
//! A CAD anchor is KitCommon's anchor (CM-C3) with two forms:
//! - on entities: `{ ids: [entity, ...], page, point?, quote?, label? }`; the entities are in one
//!   space, model space or a layout (`page`, filled in from them: `model` or the layout's object
//!   id), and `point` is relative to the first entity's extents (their lower-left corner, drawing
//!   units), so the thread follows the entity when it moves. Without `point` the pin sits at the
//!   extents' upper-right corner. `quote` is the words of the first entity's text (a text, a
//!   paragraph text) that were selected when the thread was made: the thread is on the entity and
//!   carries them; a drawing anchors no thread to a range of an entity's text.
//! - in a space: `{ page, point, label? }`, `point` in drawing units of that space.
//!
//! An entity is named by its object id or by its handle; the anchor keeps the object id.
//!
//! The seven commands are kition-sdk's (`kition_kit::comments`): their ids (`thread:…`,
//! `comment:…`), parameters, answers (`{id}` for a new thread or comment, `{}` for the other
//! writes), author and time are the SDK's, the same in every kit; the drawing gives only its anchor
//! ([`DrawingAnchors`]) and, in `comment.list`, where each thread shows ([`list`]).
//!
//! Comments are not part of undo (owner, 2026-12-03): every write is one transaction whose origin
//! is a `system` one of the caller's principal ([`CadSession::write_comments`](crate::CadSession)),
//! never a step of anyone's undo history, so Undo takes back drawing changes only. A comment is
//! written as its caller ([`Caller`]); only its author changes its text.

use std::collections::HashMap;

use kition_cad_doc::{Drawing, Entity, Handle, Space};
use kition_kit::comments::Anchors;
use kition_kit::kdm::comment::{self, AnchorPoint, CommentAnchor};
use kition_kit::kdm::{KdmState, ObjectId, Tx};
use kition_kit::session::KitError;
use serde_json::{Value, json};

use crate::CadModel;

pub use kition_kit::comments::{Caller, WRITES};

/// The longest anchor label, in characters.
pub const MAX_LABEL: usize = 200;
/// The most entities one anchor names.
pub const MAX_ANCHOR_IDS: usize = 100;
/// The longest quote, in characters.
pub const MAX_QUOTE: usize = 2000;
/// The anchor `page` of model space.
pub const MODEL: &str = "model";

type Result<T> = std::result::Result<T, String>;

fn invalid(message: impl std::fmt::Display) -> String {
    format!("invalid-params: {message}")
}

fn not_found(message: impl std::fmt::Display) -> String {
    format!("not-found: {message}")
}

/// The anchor as the drawing's editor writes it, which [`anchor`] reads.
pub const NOTATION: &str = "{ ids?: string[], page?: string, point?: { x, y }, quote?: string, label?: string }";

/// Where a thread may sit on a drawing (see the module): what the comment commands take as their
/// `anchor`. `model` is the drawing the anchor is checked against; the catalogue's has none.
#[derive(Clone, Copy, Default)]
pub struct DrawingAnchors<'a> {
    pub model: Option<&'a CadModel>,
}

impl Anchors for DrawingAnchors<'_> {
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "x-khp-type": "kdm.CommentAnchor",
            "additionalProperties": false,
            "description": "Where the thread is: entities of one space (`ids`, pinned at their extents' upper-right corner, or at `point` from their lower-left corner), or a point of a space (`page` and `point`)",
            "properties": {
                "ids": { "type": "array", "items": { "type": "string" }, "description": "the entities it is about, all in one space" },
                "page": { "type": "string", "description": "its space: `model` or a layout" },
                "point": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": { "x": { "type": "number", "required": true }, "y": { "type": "number", "required": true } },
                    "description": "{ x, y } in drawing units: in the space, or from the entities' lower-left corner"
                },
                "quote": { "type": "string", "description": "the words of the first entity's text the thread is about, as they were when it was made (with `ids` only)" },
                "label": { "type": "string", "description": "a short name of the place" }
            }
        })
    }

    fn notation(&self) -> String {
        NOTATION.to_owned()
    }

    fn check(&self, _tx: &Tx<'_>, value: &Value) -> kition_kit::session::Result<CommentAnchor> {
        let model = self.model.ok_or_else(|| KitError::new("invalid-params: no drawing to anchor the thread on"))?;
        anchor(model, Some(value).filter(|value| !value.is_null())).map_err(KitError::new)
    }
}

/// Runs comment write `command` (one of [`WRITES`]) in the transaction, as `caller`: kition-sdk's
/// comment commands with the drawing's anchor.
pub fn write(model: &CadModel, tx: &mut Tx<'_>, command: &str, params: &Value, caller: &Caller) -> Result<Value> {
    kition_kit::comments::write(tx, command, params, caller, &DrawingAnchors { model: Some(model) }).map_err(|error| error.to_string())
}

/// The entity `text` names: an entity's object id, or its handle.
fn entity_of(model: &CadModel, text: &str) -> Option<(ObjectId, Handle)> {
    let object = ObjectId::from_string(text);
    if let Some(handle) = model.ids().entities.local(&object) {
        return Some((object, handle));
    }
    let handle = Handle::parse_hex(text)?;
    Some((model.ids().entity(handle)?.clone(), handle))
}

/// The anchor `page` of a space, and back.
fn page_of(model: &CadModel, space: &Space) -> Option<String> {
    match space {
        Space::Model => Some(MODEL.to_owned()),
        Space::Paper(name) => model.ids().layout(name).map(|id| id.as_str().to_owned()),
    }
}

/// The space an anchor `page` names: `model`, a layout's object id, or (as given) a layout's name.
fn space_of(model: &CadModel, page: &str) -> Option<Space> {
    if page.eq_ignore_ascii_case(MODEL) {
        return Some(Space::Model);
    }
    let d = &model.drawing;
    d.layouts
        .iter()
        .find(|l| model.ids().layout(&l.name).is_some_and(|id| id.as_str() == page))
        .or_else(|| d.layouts.iter().find(|l| l.name.eq_ignore_ascii_case(page)))
        .map(|l| Space::Paper(l.name.clone()))
}

/// A host can return a layout's tool id. Its record id survives a rename and can itself
/// contain a colon, as in `layout:dxf:1111`.
fn stored_space(model: &CadModel, page: &str) -> Option<Space> {
    let Some(key) = page.strip_prefix("layout:") else { return space_of(model, page) };
    if key == MODEL {
        return Some(Space::Model);
    }
    let d = &model.drawing;
    d.layouts.iter().find(|l| d.record_id("layout", &l.name, 0).unwrap_or(&l.name) == key).map(|l| Space::Paper(l.name.clone()))
}

/// A DXF has handles and layout records. A fresh import gives both new object ids.
/// Resolve each reference separately so a thread can still follow its first surviving
/// entity. Never turn a missing entity into a point on its page.
pub(crate) fn local_anchor(model: &CadModel, anchor: &mut Value, missing: &mut HashMap<String, String>) {
    let Some(fields) = anchor.as_object_mut() else { return };
    let dxf = fields.remove("dxf").unwrap_or_default();
    let fallback = |id: &str| dxf.get(id)?.as_str().filter(|_| ObjectId::is_minted_form(id));
    let page = fields.get("page").and_then(Value::as_str).map(str::to_owned);
    let layout = page.as_deref().and_then(fallback).filter(|s| s.starts_with("layout:"));
    let space = if let Some(ids) = fields.get_mut("ids").and_then(Value::as_array_mut).filter(|ids| !ids.is_empty()) {
        let resolve = |text: &str| {
            let (object, handle) = entity_of(model, text.strip_prefix("entity:").unwrap_or(text))?;
            Some((object, model.drawing.space_of(handle)?))
        };
        let mut first = None;
        for item in ids {
            let Some(id) = item.as_str() else { continue };
            let tool = fallback(id).filter(|s| s.starts_with("entity:"));
            if let Some((object, space)) = resolve(id).or_else(|| tool.and_then(resolve)) {
                first.get_or_insert(space);
                *item = json!(object.as_str());
            } else if let Some(tool) = tool {
                missing.insert(id.to_owned(), tool.to_owned());
            }
        }
        first
    } else {
        page.as_deref().into_iter().chain(layout).find_map(|id| stored_space(model, id))
    };
    if let Some(page) = space.and_then(|space| page_of(model, &space)) {
        fields.insert("page".into(), Value::String(page));
    } else if let (Some(page), Some(tool)) = (page, layout) {
        missing.insert(page, tool.to_owned());
    }
}

fn point(value: &Value) -> Result<AnchorPoint> {
    if let Some(key) = value.as_object().and_then(|members| members.keys().find(|key| !matches!(key.as_str(), "x" | "y"))) {
        return Err(invalid(format!("`anchor.point.{key}` is not part of a point (x, y)")));
    }
    let member = |name: &str| value.get(name).and_then(Value::as_f64);
    match (member("x"), member("y")) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok(AnchorPoint { x, y }),
        _ => Err(invalid("`anchor.point` must be { x, y } in drawing units")),
    }
}

/// A CAD anchor (see the module): entities of one space, or a space and a point.
pub fn anchor(model: &CadModel, value: Option<&Value>) -> Result<CommentAnchor> {
    let Some(Value::Object(fields)) = value else {
        return Err(invalid("`anchor` must be { ids, page?, point?, quote?, label? } or { page, point, label? }"));
    };
    for key in fields.keys() {
        if !matches!(key.as_str(), "ids" | "page" | "point" | "quote" | "label") {
            return Err(invalid(format!("`anchor.{key}` is not part of a drawing anchor (ids, page, point, quote, label)")));
        }
    }
    let mut ids: Vec<ObjectId> = Vec::new();
    let mut space: Option<Space> = None;
    match fields.get("ids") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            if items.len() > MAX_ANCHOR_IDS {
                return Err(invalid(format!("`anchor.ids` names more than {MAX_ANCHOR_IDS} entities")));
            }
            for item in items {
                let text = item.as_str().ok_or_else(|| invalid("`anchor.ids` must hold entity ids or handles (strings)"))?;
                let (id, handle) = entity_of(model, text).ok_or_else(|| not_found(format!("no entity {text}")))?;
                let here = model.drawing.space_of(handle).ok_or_else(|| invalid(format!("{text} is not in model space or a layout")))?;
                if space.as_ref().is_some_and(|first| *first != here) {
                    return Err(invalid("`anchor.ids` are not all in one space"));
                }
                space = Some(here);
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        Some(_) => return Err(invalid("`anchor.ids` must be a list of entity ids or handles")),
    }
    let named = match fields.get("page") {
        None | Some(Value::Null) => None,
        Some(Value::String(page)) => Some(space_of(model, page).ok_or_else(|| not_found(format!("no space {page}")))?),
        Some(_) => return Err(invalid("`anchor.page` must be `model`, a layout's id or a layout's name")),
    };
    let space = match (space, named) {
        (Some(space), Some(named)) if space != named => return Err(invalid("`anchor.page` is not the space of `anchor.ids`")),
        (Some(space), _) => space,
        (None, Some(named)) => named,
        (None, None) => return Err(invalid("`anchor` names no entity and no space")),
    };
    let point = match fields.get("point") {
        None | Some(Value::Null) if ids.is_empty() => return Err(invalid("`anchor.point` is required for a point in a space")),
        None | Some(Value::Null) => None,
        Some(value) => Some(point(value)?),
    };
    let label = match fields.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(label)) if label.chars().count() > MAX_LABEL => {
            return Err(invalid(format!("`anchor.label` is longer than {MAX_LABEL} characters")));
        }
        Some(Value::String(label)) => Some(label.clone()).filter(|label| !label.trim().is_empty()),
        Some(_) => return Err(invalid("`anchor.label` must be a string")),
    };
    let quote = match fields.get("quote") {
        None | Some(Value::Null) => None,
        Some(Value::String(_)) if ids.is_empty() => {
            return Err(invalid("`anchor.quote` is the words of an entity's text: it needs `anchor.ids`"));
        }
        Some(Value::String(quote)) if quote.chars().count() > MAX_QUOTE => {
            return Err(invalid(format!("`anchor.quote` is longer than {MAX_QUOTE} characters")));
        }
        Some(Value::String(quote)) => Some(quote.clone()).filter(|quote| !quote.trim().is_empty()),
        Some(_) => return Err(invalid("`anchor.quote` must be a string")),
    };
    Ok(CommentAnchor {
        ids: ids.iter().map(|id| id.as_str().to_owned()).collect(),
        point,
        page: page_of(model, &space),
        quote,
        label,
        ..CommentAnchor::default()
    })
}

/// The name of a space as the editor shows it: `Model` or the layout's name.
fn space_name(space: &Space) -> String {
    match space {
        Space::Model => "Model".to_owned(),
        Space::Paper(name) => name.clone(),
    }
}

fn entity_and_space<'a>(d: &'a Drawing, model: &CadModel, id: &str) -> Option<(&'a Entity, Space)> {
    let handle = model.ids().entities.local(&ObjectId::from_string(id))?;
    Some((d.entity(handle)?, d.space_of(handle)?))
}

/// Where a thread shows now: the space (its name) and the point in drawing units. On entities: the
/// first that is still in the drawing, at `point` from its extents' lower-left corner (their
/// upper-right corner without one). In a space: the space, when it is still there, at `point`.
/// `None` when its place is gone (the thread is orphaned).
pub fn placed(model: &CadModel, anchor: &CommentAnchor) -> Option<(String, [f64; 2])> {
    let d = &model.drawing;
    if !anchor.ids.is_empty() {
        let (entity, space) = anchor.ids.iter().find_map(|id| entity_and_space(d, model, id))?;
        let bounds = kition_cad_doc::entity_bounds(d, entity, 0);
        let (min, max) = if bounds.is_empty() { (Default::default(), Default::default()) } else { (bounds.min, bounds.max) };
        let at = match anchor.point {
            Some(p) => [min.x + p.x, min.y + p.y],
            None => [max.x, max.y],
        };
        return Some((space_name(&space), at));
    }
    let space = space_of(model, anchor.page.as_deref()?)?;
    let p = anchor.point?;
    Some((space_name(&space), [p.x, p.y]))
}

/// `comment.list { resolved?, author?, space? }` → `{ threads }`: kition-sdk's list (each thread's
/// `thread:…` id, its anchor as written, its comments in order with their `comment:…` ids), each
/// thread with where it shows now (`space`, `at`), or `orphaned` when its entities or its space are
/// gone; `space` keeps only the threads shown in that space.
pub fn list(model: &CadModel, kdm_state: &KdmState, params: &Value) -> Result<Value> {
    let mut params = params.clone();
    let space = match params.as_object_mut().and_then(|fields| fields.remove("space")) {
        None | Some(Value::Null) => None,
        Some(Value::String(space)) => Some(space),
        Some(_) => return Err(invalid("`space` must be a string")),
    };
    let mut listed = kition_kit::comments::list(kdm_state, &params).map_err(|error| error.to_string())?;
    if let Some(threads) = listed.get_mut("threads").and_then(Value::as_array_mut) {
        threads.retain_mut(|thread| {
            let anchor = serde_json::from_value::<CommentAnchor>(thread["anchor"].clone()).ok().filter(CommentAnchor::names_a_place);
            let shown = anchor.and_then(|anchor| placed(model, &anchor));
            if space.as_deref().is_some_and(|space| shown.as_ref().is_none_or(|(name, _)| !name.eq_ignore_ascii_case(space))) {
                return false;
            }
            if let Some(fields) = thread.as_object_mut() {
                match &shown {
                    Some((space, at)) => {
                        fields.insert("space".into(), json!(space));
                        fields.insert("at".into(), json!(at));
                    }
                    None => {
                        fields.insert("orphaned".into(), json!(true));
                    }
                }
            }
            true
        });
    }
    Ok(listed)
}

/// Whether every object of `changed` is a comment thread or a comment (a comment transaction,
/// which the drawing's repair has nothing to do with).
pub(crate) fn only_comments(tx: &Tx<'_>, changed: &std::collections::BTreeSet<ObjectId>) -> bool {
    changed.iter().all(|object| tx.object_type(object).is_ok_and(|ty| comment::is_comment_type(&ty)))
}
