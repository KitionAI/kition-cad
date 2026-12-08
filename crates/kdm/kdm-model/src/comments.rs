//! Comment threads on a drawing (KitModel M23, KitCommon CM-C): the shared `CommentThread` and
//! `Comment` objects of `kition_kit::kdm::comment`, beside the drawing (nothing in the drawing
//! points at a thread). They live in the replica, so in a `.kcad` file too; a DXF has none.
//!
//! A CAD anchor is KitCommon's anchor (CM-C3) with two forms:
//! - on entities: `{ ids: [entity, ...], page, point?, label? }`; the entities are in one space,
//!   model space or a layout (`page`, filled in from them: `model` or the layout's object id), and
//!   `point` is relative to the first entity's extents (their lower-left corner, drawing units), so
//!   the thread follows the entity when it moves. Without `point` the pin sits at the extents'
//!   upper-right corner.
//! - in a space: `{ page, point, label? }`, `point` in drawing units of that space.
//!
//! An entity is named by its object id or by its handle; the anchor keeps the object id.
//!
//! Comments are not part of undo (owner, 2026-12-03): every write is one transaction whose origin
//! is a `system` one of the caller's principal ([`CadSession::write_comments`](crate::CadSession)),
//! never a step of anyone's undo history, so Undo takes back drawing changes only. A comment is
//! written as its caller ([`Caller`]); only its author changes its text.

use kition_cad_doc::{Drawing, Entity, Handle, Space};
use kition_kit::kdm::comment::{self, AnchorPoint, CommentAnchor, NewComment};
use kition_kit::kdm::{ObjectId, Replica, Tx};
use serde_json::{Value, json};

use crate::CadModel;

/// The comment commands that write (kit.json `collaboration.comments.commands`).
pub const WRITES: [&str; 6] = ["comment.add", "comment.reply", "comment.edit", "comment.resolve", "comment.move", "comment.delete"];
/// The longest comment, in characters.
pub const MAX_BODY: usize = 10_000;
/// The longest anchor label and display name, in characters.
pub const MAX_LABEL: usize = 200;
/// The most entities one anchor names.
pub const MAX_ANCHOR_IDS: usize = 100;
/// The anchor `page` of model space.
pub const MODEL: &str = "model";

type Result<T> = std::result::Result<T, String>;

fn invalid(message: impl std::fmt::Display) -> String {
    format!("invalid-params: {message}")
}

fn not_found(message: impl std::fmt::Display) -> String {
    format!("not-found: {message}")
}

/// Who runs a comment command and when.
pub struct Caller<'a> {
    /// The caller's principal: a comment is written as them.
    pub principal: &'a str,
    /// The page's own person, whose principal the host knows and passes as `author`.
    pub local: bool,
    /// Now, ISO 8601 UTC, for a comment written without `created`.
    pub now: &'a str,
}

/// Runs comment command `id` (one of [`WRITES`]) in the transaction.
pub fn write(model: &CadModel, tx: &mut Tx<'_>, id: &str, params: &Value, caller: &Caller<'_>) -> Result<Value> {
    if !params.is_object() {
        return Err(invalid("params must be an object"));
    }
    let kdm = |error: kition_kit::kdm::KdmError| invalid(error);
    match id {
        "comment.add" => {
            let anchor = anchor(model, params.get("anchor"))?;
            let comment = new_comment(params, caller)?;
            let (thread, first) = comment::add_thread(tx, &anchor, &comment).map_err(kdm)?;
            Ok(json!({ "thread": thread.as_str(), "comment": first.as_str() }))
        }
        "comment.reply" => {
            let thread = thread(tx, params)?;
            let comment = new_comment(params, caller)?;
            let id = comment::reply(tx, &thread, &comment).map_err(kdm)?;
            Ok(json!({ "thread": thread.as_str(), "comment": id.as_str() }))
        }
        "comment.edit" => {
            let thread = thread(tx, params)?;
            let comment = own_comment(tx, &thread, params)?;
            let body = body(params)?;
            let who = author(params, caller)?;
            let written = tx.get(&comment, "author").ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
            if written != who {
                return Err(invalid(format!("the comment is {written:?}'s; only its author changes it")));
            }
            let length = tx.text_len(&comment, "body").map_err(kdm)?;
            if length > 0 {
                tx.text_delete(&comment, "body", 0, length).map_err(kdm)?;
            }
            tx.text_insert(&comment, "body", 0, &body).map_err(kdm)?;
            Ok(json!({ "thread": thread.as_str(), "comment": comment.as_str() }))
        }
        "comment.resolve" => {
            let thread = thread(tx, params)?;
            let resolved = match params.get("resolved") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(flag)) => *flag,
                Some(_) => return Err(invalid("`resolved` must be true or false")),
            };
            comment::set_resolved(tx, &thread, resolved).map_err(kdm)?;
            Ok(json!({ "thread": thread.as_str(), "resolved": resolved }))
        }
        "comment.move" => {
            let thread = thread(tx, params)?;
            let anchor = anchor(model, params.get("anchor"))?;
            tx.set(&thread, "anchor", serde_json::to_value(&anchor).map_err(invalid)?).map_err(kdm)?;
            Ok(json!({ "thread": thread.as_str() }))
        }
        "comment.delete" => {
            let thread = thread(tx, params)?;
            match params.get("comment") {
                None | Some(Value::Null) => comment::delete_thread(tx, &thread).map_err(kdm)?,
                Some(_) => {
                    let comment = own_comment(tx, &thread, params)?;
                    comment::delete_comment(tx, &thread, &comment).map_err(kdm)?;
                }
            }
            Ok(json!({ "thread": thread.as_str() }))
        }
        other => Err(invalid(format!("{other} is not a comment command"))),
    }
}

/// The thread `id` names: a `CommentThread` of the drawing.
fn thread(tx: &Tx<'_>, params: &Value) -> Result<ObjectId> {
    let id = ObjectId::from_string(params.get("id").and_then(Value::as_str).ok_or_else(|| invalid("`id` must be a comment thread's id"))?);
    if !tx.exists(&id) || tx.object_type(&id).ok().as_deref() != Some(comment::COMMENT_THREAD_TYPE) {
        return Err(not_found(format!("no comment thread {}", id.as_str())));
    }
    Ok(id)
}

/// The comment `comment` names, one of `thread`'s.
fn own_comment(tx: &Tx<'_>, thread: &ObjectId, params: &Value) -> Result<ObjectId> {
    let id = ObjectId::from_string(params.get("comment").and_then(Value::as_str).ok_or_else(|| invalid("`comment` must be a comment's id"))?);
    if !tx.exists(&id) || !tx.list_items(thread, "comments").map_err(invalid)?.contains(&id) {
        return Err(not_found(format!("no comment {} in thread {}", id.as_str(), thread.as_str())));
    }
    Ok(id)
}

/// A comment's text: not blank, at most [`MAX_BODY`] characters.
fn body(params: &Value) -> Result<String> {
    let body = params.get("body").and_then(Value::as_str).ok_or_else(|| invalid("`body` must be the comment's text"))?;
    if body.trim().is_empty() {
        return Err(invalid("`body` is empty"));
    }
    if body.chars().count() > MAX_BODY {
        return Err(invalid(format!("`body` is longer than {MAX_BODY} characters")));
    }
    Ok(body.to_owned())
}

fn opt_string<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(invalid(format!("`{key}` must be a string"))),
    }
}

/// Whom a comment is written as: the caller. The page's own person names themselves (`author`,
/// the principal the host knows them by); any other caller has a principal of its own and cannot
/// write as someone else.
fn author(params: &Value, caller: &Caller<'_>) -> Result<String> {
    match opt_string(params, "author")? {
        Some(author) if caller.local || author == caller.principal => Ok(author.to_owned()),
        Some(author) => Err(invalid(format!("author {author:?} is not the caller ({}); a comment is written as its caller", caller.principal))),
        None => Ok(caller.principal.to_owned()),
    }
}

fn new_comment(params: &Value, caller: &Caller<'_>) -> Result<NewComment> {
    let body = body(params)?;
    let author = author(params, caller)?;
    let name = match opt_string(params, "name")? {
        Some(name) if name.chars().count() > MAX_LABEL => return Err(invalid(format!("`name` is longer than {MAX_LABEL} characters"))),
        Some(name) if !name.trim().is_empty() => Some(name.to_owned()),
        _ => None,
    };
    let created = opt_string(params, "created")?.unwrap_or(caller.now).to_owned();
    Ok(NewComment { author, name, body, created: Some(created) })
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

fn point(value: &Value) -> Result<AnchorPoint> {
    let (x, y) = match value {
        Value::Array(items) if items.len() == 2 => (items[0].as_f64(), items[1].as_f64()),
        Value::Object(fields) => (fields.get("x").and_then(Value::as_f64), fields.get("y").and_then(Value::as_f64)),
        _ => (None, None),
    };
    match (x, y) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok(AnchorPoint { x, y }),
        _ => Err(invalid("`anchor.point` must be [x, y] or {x, y} in drawing units")),
    }
}

/// A CAD anchor (see the module): entities of one space, or a space and a point.
pub fn anchor(model: &CadModel, value: Option<&Value>) -> Result<CommentAnchor> {
    let Some(Value::Object(fields)) = value else {
        return Err(invalid("`anchor` must be { ids, page?, point?, label? } or { page, point, label? }"));
    };
    for key in fields.keys() {
        if !matches!(key.as_str(), "ids" | "page" | "point" | "label") {
            return Err(invalid(format!("`anchor.{key}` is not part of a drawing anchor (ids, page, point, label)")));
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
    Ok(CommentAnchor {
        ids: ids.iter().map(|id| id.as_str().to_owned()).collect(),
        point,
        page: page_of(model, &space),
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

/// `comment.list { resolved?, author?, space? }` → `{ threads }`: each thread with its anchor as
/// written, its comments in order, and where it shows now (`space`, `at`), or `orphaned` when its
/// entities or its space are gone.
pub fn list(model: &CadModel, replica: &Replica, params: &Value) -> Result<Value> {
    let resolved = match params.get("resolved") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(flag)) => Some(*flag),
        Some(_) => return Err(invalid("`resolved` must be true or false")),
    };
    let (author, space) = (opt_string(params, "author")?, opt_string(params, "space")?);
    let threads = comment::threads(replica).map_err(invalid)?;
    let listed: Vec<Value> = threads
        .iter()
        .filter(|thread| resolved.is_none_or(|wanted| thread.resolved == wanted))
        .filter(|thread| author.is_none_or(|author| thread.comments.iter().any(|comment| comment.author == author)))
        .filter_map(|thread| {
            let shown = thread.anchor().and_then(|anchor| placed(model, &anchor));
            if space.is_some_and(|space| shown.as_ref().is_none_or(|(name, _)| !name.eq_ignore_ascii_case(space))) {
                return None;
            }
            let comments: Vec<Value> = thread
                .comments
                .iter()
                .map(|comment| {
                    let mut out = json!({ "id": comment.id.as_str(), "author": comment.author, "body": comment.body });
                    if let Some(fields) = out.as_object_mut() {
                        if let Some(name) = &comment.name {
                            fields.insert("name".into(), json!(name));
                        }
                        if let Some(created) = &comment.created {
                            fields.insert("created".into(), json!(created));
                        }
                    }
                    out
                })
                .collect();
            let mut out = json!({ "id": thread.id.as_str(), "anchor": thread.anchor, "resolved": thread.resolved, "comments": comments });
            if let Some(fields) = out.as_object_mut() {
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
            Some(out)
        })
        .collect();
    Ok(json!({ "threads": listed }))
}

/// Whether every object of `changed` is a comment thread or a comment (a comment transaction,
/// which the drawing's repair has nothing to do with).
pub(crate) fn only_comments(tx: &Tx<'_>, changed: &std::collections::BTreeSet<ObjectId>) -> bool {
    changed.iter().all(|object| tx.object_type(object).is_ok_and(|ty| comment::is_comment_type(&ty)))
}
