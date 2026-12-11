//! The drawing's comment commands (`kdm_model::comments`, KitCommon CM-C): `comment.list` and the
//! six that write threads. They run on the replica, beside the drawing: a write is a transaction of
//! the caller's principal that is no undo step (comments are not part of undo, owner 2026-12-03),
//! so Undo and Redo never take a comment back and the drawing's undo is as it was. A `.kcad` keeps
//! the threads (they are in its content); a DXF has none.

use kition_kit::{KitCommand, Premise, Under};
use serde_json::{Value, json};

use crate::CadDocument;

/// The principal of an agent's comment when the host names none.
const AGENT: &str = "agent";

/// An anchor as an agent writes and reads it: entities by their typed ids, a space by its
/// layout id, a point as `[x, y]`.
const AGENT_ANCHOR: &str = r#"{"ids": ["entity:…"], "label"?} on entities (pinned at their upper-right corner; "point": [x, y] from their lower-left corner), or {"page": "layout:model" or a layout's id, "point": [x, y], "label"?} in a space"#;

/// The anchor parameter's schema for an agent.
fn agent_anchor_schema() -> Value {
    json!({
        "type": "object",
        "x-khp-type": "kdm.CommentAnchor",
        "additionalProperties": false,
        "description": format!("where the thread is: {AGENT_ANCHOR}"),
        "properties": {
            "ids": { "type": "array", "items": { "type": "string" }, "description": "the entities it is about: `entity:…` ids, as object.query reads them, all in one space" },
            "page": { "type": "string", "description": "its space: \"layout:model\" or a layout's `layout:…` id, as cad_inspect reads it" },
            "point": { "type": "array", "items": { "type": "number" }, "description": "[x, y] in drawing units: in the space, or from the entities' lower-left corner" },
            "label": { "type": "string", "description": "a short name of the place" }
        }
    })
}

/// The comment commands, as the kit offers them.
pub fn commands() -> Vec<KitCommand> {
    let mut commands = editor_commands();
    if crate::agent_face::agent_face() {
        // The headless kit serves agents: the anchor in the agent's one form.
        for command in &mut commands {
            if let Some(properties) = command.schema.as_mut().and_then(|s| s.get_mut("properties")).and_then(Value::as_object_mut)
                && properties.contains_key("anchor")
            {
                properties.insert("anchor".into(), agent_anchor_schema());
                command.params = command.params.as_ref().map(|p| p.replace("anchor: json", "anchor: kdm.CommentAnchor"));
            }
            if command.id == "comment.list"
                && let Some(space) = command.schema.as_mut().and_then(|s| s.pointer_mut("/properties/space"))
            {
                space["description"] = json!("only the threads shown in this space: \"layout:model\" or a layout's `layout:…` id");
            }
        }
    }
    commands
}

/// The comment commands as the person's editor takes them.
fn editor_commands() -> Vec<KitCommand> {
    let anchor = "anchor: json";
    let who = "author?: string, name?: string, created?: string";
    [
        ("comment.list", "List Comments", "{resolved?: boolean, author?: string, space?: string}".to_owned(), false),
        ("comment.add", "Add Comment", format!("{{{anchor}, body: string, {who}}}"), true),
        ("comment.reply", "Reply to Comment", format!("{{id: string, body: string, {who}}}"), true),
        ("comment.edit", "Edit Comment", "{id: string, comment: string, body: string, author?: string}".to_owned(), true),
        ("comment.resolve", "Resolve Comment", "{id: string, resolved?: boolean}".to_owned(), true),
        ("comment.move", "Move Comment", format!("{{id: string, {anchor}}}"), true),
        ("comment.delete", "Delete Comment", "{id: string, comment?: string}".to_owned(), true),
    ]
    .into_iter()
    .map(|(id, title, params, mutates)| {
        KitCommand { id: id.into(), title: title.into(), params: Some(params), mutates, enabled: true, ..Default::default() }.with_kit_schema()
    })
    .collect()
}

/// The name of a space as the drawing's comments keep it: `model` or the layout's name.
fn space_name(space: &kition_cad_doc::Space) -> String {
    match space {
        kition_cad_doc::Space::Model => kdm_model::comments::MODEL.to_owned(),
        kition_cad_doc::Space::Paper(name) => name.clone(),
    }
}

/// Whether `command` is one of the comment commands.
pub fn is_comment(command: &str) -> bool {
    command == "comment.list" || kdm_model::comments::WRITES.contains(&command)
}

impl CadDocument {
    /// Runs comment command `command` (see [`is_comment`]).
    pub(crate) fn comment_command(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        // An agent names entities and spaces by their typed ids, a point as [x, y]; the stored
        // anchor keeps the drawing's own references, read back in the agent's form.
        let agent_form = crate::agent_face::agent_face() && self.is_agent();
        if command == "comment.list" {
            let Some(kdm) = self.session.kdm() else { return Ok(json!({ "threads": [] })) };
            if !agent_form {
                return kdm_model::comments::list(kdm.model(), kdm.replica(), params);
            }
            let mut params = params.clone();
            if let Some(space) = params.get("space").filter(|v| !v.is_null()).cloned() {
                let d = self.session.doc().map_err(crate::engine_error)?;
                let space = kition_cad_engine::agent::ids::parse_space(d, command, "space", &space).map_err(crate::engine_error)?;
                params["space"] = json!(space_name(&space));
            }
            let mut listed = kdm_model::comments::list(kdm.model(), kdm.replica(), &params)?;
            self.agent_threads(&mut listed);
            return Ok(listed);
        }
        let converted;
        let params = match params.get("anchor") {
            Some(anchor) if agent_form => {
                let mut p = params.clone();
                p["anchor"] = self.agent_anchor(command, anchor)?;
                converted = p;
                &converted
            }
            _ => params,
        };
        let now = crate::clock::now();
        // An agent run by a host that names no origin of its own writes as `agent`; it never
        // writes as the page's person.
        let origin = self.session.origin();
        let person = origin == kition_cad_engine::kdm_bridge::local_person();
        let agent = self.is_agent();
        let principal = if agent && person { AGENT.to_owned() } else { origin.principal };
        let caller = kdm_model::comments::Caller { principal: &principal, local: person && !agent, now: &now };
        let written = self.session.write_comments(&principal, |model, tx| kdm_model::comments::write(model, tx, command, params, &caller))?;
        // A `.kcad` keeps the threads: it has something to save now.
        if self.kcad || self.native.is_some() {
            self.comments_unsaved = true;
        }
        Ok(written)
    }

    /// What a comment command holds for an agent's write with `basis`: the anchor's entities are
    /// there; a reply the thread being there, a resolve its `resolved`, a move its `anchor`, an
    /// edit the thread's list and the comment's author and text, a delete of one comment the list
    /// and the comment whole, a delete of the thread the thread whole. No position is read.
    pub(crate) fn comment_under(&self, command: &str, params: &Value) -> Option<Under> {
        if command == "comment.list" || !is_comment(command) {
            return None;
        }
        let none = Vec::<String>::new;
        let on = |id: &str| Premise::on(json!(id)).positions(none());
        let mut premises = Vec::new();
        if let Some(Value::Array(ids)) = params.get("anchor").and_then(|anchor| anchor.get("ids")) {
            for text in ids.iter().filter_map(Value::as_str) {
                if let Some(handle) = self.entity_handle(text) {
                    premises.push(on(&handle).fields(none()));
                }
            }
        }
        let thread = params.get("id").and_then(Value::as_str);
        let comment = params.get("comment").and_then(Value::as_str);
        if let Some(thread) = thread {
            match (command, comment) {
                ("comment.reply", _) => premises.push(on(thread).fields(none())),
                ("comment.resolve", _) => premises.push(on(thread).fields(["resolved"])),
                ("comment.move", _) => premises.push(on(thread).fields(["anchor"])),
                ("comment.edit", Some(comment)) => {
                    premises.push(on(thread).fields(["comments"]));
                    premises.push(on(comment).fields(["author", "body"]));
                }
                ("comment.delete", Some(comment)) => {
                    premises.push(on(thread).fields(["comments"]));
                    premises.push(on(comment));
                }
                ("comment.delete", None) => premises.push(on(thread)),
                _ => {}
            }
        }
        Some(Under { premises, ..Under::default() })
    }

    /// An agent's anchor in the form the drawing stores: each `entity:…` id as its handle, the
    /// space's layout id as the space, the point `[x, y]`; any other form is refused with the one.
    fn agent_anchor(&self, command: &str, anchor: &Value) -> Result<Value, String> {
        use kition_cad_engine::agent::ids;
        let d = self.session.doc().map_err(crate::engine_error)?;
        let refuse = |message: String| format!("invalid-params: `{command}`: {message}; write the anchor as {AGENT_ANCHOR}");
        let Value::Object(fields) = anchor else { return Err(refuse(format!("`anchor` is {anchor}"))) };
        let mut out = serde_json::Map::new();
        for (key, value) in fields {
            let stored = match key.as_str() {
                "ids" => {
                    let list = value.as_array().ok_or_else(|| refuse(format!("`anchor.ids` is {value}")))?;
                    let handles = list
                        .iter()
                        .map(|item| ids::parse_entity(d, command, "anchor.ids", item).map(|h| json!(h.hex())))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|e| refuse(e.to_string()))?;
                    json!(handles)
                }
                "page" => json!(space_name(&ids::parse_space(d, command, "anchor.page", value).map_err(|e| refuse(e.to_string()))?)),
                "point" => ids::p2(ids::point2(command, "anchor.point", value).map_err(|e| refuse(e.to_string()))?),
                "label" => value.clone(),
                other => return Err(refuse(format!("`anchor.{other}` is no part of a drawing's anchor"))),
            };
            out.insert(key.clone(), stored);
        }
        Ok(Value::Object(out))
    }

    /// `comment.list`'s threads as an agent reads them: the anchor's entities by their typed ids,
    /// its space by its layout id, its point `[x, y]`, the space it shows in by its layout id.
    fn agent_threads(&self, listed: &mut Value) {
        use kition_cad_engine::agent::ids::{self, Record};
        let (Ok(d), Some(kdm)) = (self.session.doc(), self.session.kdm()) else { return };
        let model = kdm.model();
        let layout_of_page = |page: &str| -> Option<String> {
            if page.eq_ignore_ascii_case(kdm_model::comments::MODEL) {
                return Some(ids::MODEL.to_owned());
            }
            d.layouts
                .iter()
                .find(|l| model.ids().layout(&l.name).is_some_and(|id| id.as_str() == page))
                .map(|l| ids::record(d, Record::Layout, &l.name))
        };
        for thread in listed["threads"].as_array_mut().into_iter().flatten() {
            if let Some(anchor) = thread.get_mut("anchor").and_then(Value::as_object_mut) {
                if let Some(list) = anchor.get_mut("ids").and_then(Value::as_array_mut) {
                    for item in list.iter_mut() {
                        let handle = item.as_str().and_then(|id| model.ids().entities.local(&kition_kit::kdm::ObjectId::from_string(id)));
                        if let Some(h) = handle {
                            *item = json!(ids::entity(h));
                        }
                    }
                }
                if let Some(page) = anchor.get("page").and_then(Value::as_str).and_then(layout_of_page) {
                    anchor.insert("page".into(), json!(page));
                }
                if let Some(point) = anchor.get("point").cloned()
                    && let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64())
                {
                    anchor.insert("point".into(), json!([x, y]));
                }
            }
            if let Some(name) = thread.get("space").and_then(Value::as_str).map(str::to_owned) {
                let id = if name.eq_ignore_ascii_case("Model") { ids::MODEL.to_owned() } else { ids::record(d, Record::Layout, &name) };
                thread["space"] = json!(id);
            }
        }
    }

    /// The handle of the entity `text` names: its typed id, its handle, or its object id.
    fn entity_handle(&self, text: &str) -> Option<String> {
        let text = text.strip_prefix("entity:").unwrap_or(text);
        if let Some(h) = kition_cad_doc::Handle::parse_hex(text)
            && self.session.doc().ok()?.entity(h).is_some()
        {
            return Some(h.hex());
        }
        let kdm = self.session.kdm()?;
        kdm.model().ids().entities.local(&kition_kit::kdm::ObjectId::from_string(text)).map(kition_cad_doc::Handle::hex)
    }
}
