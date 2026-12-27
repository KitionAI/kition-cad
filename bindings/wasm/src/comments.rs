//! The drawing's comment commands: kition-sdk's (`kition_kit::comments`, KitCommon CM-C), with the
//! drawing's anchor (`kdm_model::comments::DrawingAnchors`): `comment.list` and the six that
//! write threads, with the SDK's ids (`thread:…`, `comment:…`), answers, author and time. They run
//! on the KDM state, beside the drawing: a write is a transaction of the caller's principal that is
//! no undo step (comments are not part of undo, owner 2026-12-03), so Undo and Redo never take a
//! comment back and the drawing's undo is as it was. A `.kcad` keeps the threads (they are in its
//! content); a DXF has none.

use kition_kit::comments::{Anchors, Caller};
use kition_kit::{KitCommand, Premise, Under};
use serde_json::{Value, json};

use crate::CadDocument;

/// The principal of an agent's comment when the host names none.
const AGENT: &str = "agent";

/// An anchor as an agent writes and reads it: entities by their typed ids, a space by its
/// layout id, a point as `{x, y}` (the shared anchor's point).
const AGENT_ANCHOR: &str = r#"{"ids": ["entity:…"], "quote"?, "label"?} on entities (pinned at their upper-right corner; "point": {"x": …, "y": …} from their lower-left corner), or {"page": "layout:model" or a layout's id, "point": {"x": 20, "y": 30}, "label"?} in a space"#;

/// The anchor as the agent's face lists it (the drawing's own anchor checks it, once the bindings
/// put the agent's ids into the drawing's).
struct AgentAnchors;

impl Anchors for AgentAnchors {
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "x-khp-type": "kdm.CommentAnchor",
            "additionalProperties": false,
            "description": format!("where the thread is: {AGENT_ANCHOR}"),
            "properties": {
                "ids": { "type": "array", "items": { "type": "string" }, "description": "the entities it is about: `entity:…` ids, as object.query reads them, all in one space" },
                "page": { "type": "string", "description": "its space: \"layout:model\" or a layout's `layout:…` id, as cad_inspect reads it" },
                "point": {
                    "type": "object",
                    "properties": { "x": { "type": "number", "required": true }, "y": { "type": "number", "required": true } },
                    "description": "{x, y} in drawing units: in the space, or from the entities' lower-left corner",
                    "examples": [{ "x": 20, "y": 30 }]
                },
                "quote": { "type": "string", "description": "the words of the first entity's text the thread is about, as they were when it was made (with `ids` only)" },
                "label": { "type": "string", "description": "a short name of the place" }
            }
        })
    }

    fn notation(&self) -> String {
        "kdm.CommentAnchor".to_owned()
    }

    fn check(&self, tx: &kition_kit::kdm::Tx<'_>, value: &Value) -> kition_kit::session::Result<kition_kit::kdm::comment::CommentAnchor> {
        kdm_model::comments::DrawingAnchors::default().check(tx, value)
    }
}

/// The comment commands, as the kit offers them: kition-sdk's, with the drawing's anchor (in the
/// agent's form on the agent's face), and `comment.list` taking `space` and saying where each
/// thread shows (`space`, `at`) or that it is `orphaned`.
pub fn commands() -> Vec<KitCommand> {
    let agent = crate::agent_face::agent_face();
    let mut commands = if agent {
        kition_kit::comments::commands(&AgentAnchors)
    } else {
        kition_kit::comments::commands(&kdm_model::comments::DrawingAnchors::default())
    };
    let space = if agent {
        "only the threads shown in this space: \"layout:model\" or a layout's `layout:…` id"
    } else {
        "only the threads shown in this space: `Model` or a layout's name"
    };
    for command in commands.iter_mut().filter(|command| command.id == "comment.list") {
        if let Some(schema) = command.schema.as_mut().and_then(Value::as_object_mut) {
            schema.insert("space".into(), json!({ "type": "string", "description": space }));
        }
        command.params = Some("{ resolved?: boolean, author?: string, space?: string }".to_owned());
        if let Some(members) = command
            .output_schema
            .as_mut()
            .and_then(|schema| schema.pointer_mut("/properties/threads/items/properties"))
            .and_then(Value::as_object_mut)
        {
            members.insert("space".into(), json!({ "type": "string", "description": "the space it shows in; absent when orphaned" }));
            members.insert(
                "at".into(),
                json!({
                    "type": "object",
                    "properties": { "x": { "type": "number" }, "y": { "type": "number" } },
                    "additionalProperties": false,
                    "description": "{x, y} where it shows, in drawing units"
                }),
            );
            members.insert("orphaned".into(), json!({ "type": "boolean", "description": "true when its entities or its space are gone" }));
        }
        command.description.push_str(" Each thread says the space it shows in (`space`) and where (`at`); a thread whose entities or space are gone is `orphaned`. `space` lists only the threads shown there.");
    }
    commands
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
        // An agent names entities and spaces by their typed ids, a point as {x, y}; the stored
        // anchor keeps the drawing's own references, read back in the agent's form.
        // So does a host's step through the tools, on a closed drawing and on an open one.
        let agent_form = self.listed(command);
        if command == "comment.list" {
            let Some(kdm) = self.session.threads_kdm() else { return Ok(json!({ "threads": [] })) };
            let mut params = params.clone();
            if agent_form && let Some(space) = params.get("space").filter(|v| !v.is_null()).cloned() {
                let d = self.session.doc().map_err(crate::engine_error)?;
                let space = kition_cad_engine::agent::ids::parse_space(d, command, "space", &space).map_err(crate::engine_error)?;
                params["space"] = json!(space_name(&space));
            }
            let mut listed = kdm_model::comments::list(kdm.model(), kdm.kdm_state(), &params)?;
            if agent_form || self.comments_beside_file() {
                self.thread_places(&mut listed, agent_form);
            }
            return Ok(listed);
        }
        let mut converted;
        let params = if let Some(anchor) = params.get("anchor")
            && (agent_form || (anchor.get("dxf").is_some() && self.comments_beside_file()))
        {
            converted = params.clone();
            if agent_form {
                converted["anchor"] = self.agent_anchor(command, anchor)?;
            } else if let Some(fields) = converted["anchor"].as_object_mut() {
                // An editor can pass a listed anchor back. A write checks its live object ids.
                fields.remove("dxf");
            }
            &converted
        } else {
            params
        };
        // An agent run by a host that names no origin of its own writes as `agent`; it never
        // writes as the page's person. An agent's own name (the host's label of its origin) is
        // the comment's `name`.
        let origin = self.session.origin();
        let person = origin == kition_cad_engine::kdm_bridge::local_person();
        let agent = self.is_agent();
        let caller = if origin.kind == kition_kit::kdm::OriginKind::Agent {
            // An agent writes as itself; a step the editor runs for the page's person
            // (`editor.commands.run`, an `ai/run` origin) carries the person's name.
            Caller::serving(&origin, self.comment_role, self.comment_name.as_deref())
        } else {
            let mut caller = Caller::of(&origin).with_role(self.comment_role);
            caller.person = person && !agent;
            if agent && person {
                caller.principal = AGENT.to_owned();
            }
            caller.with_person_name(self.comment_name.as_deref())
        };
        let principal = caller.principal.clone();
        self.threads_were_saved(self.session.threads());
        let written = self.session.write_comments(&principal, |model, tx| kdm_model::comments::write(model, tx, command, params, &caller))?;
        // Something to save now, in every format: a `.kcad` keeps the threads in the file, and a
        // DXF's go into the comments part beside it, which a host writes with the save.
        self.comments_unsaved = true;
        Ok(written)
    }

    /// What a comment command holds for an agent's write with `basis`, by the typed ids the
    /// comment commands take (`thread:…`, `comment:…`, the schema's tool ids): the anchor's
    /// entities are there; an edit the thread's list and the comment's author and text, a delete of
    /// one comment the list and the comment whole, a delete of the thread the thread whole. No
    /// position is read. A reply, a resolve and a move hold what they hold in every kit, the
    /// thread's `resolved` and `anchor`: Kition adds its own premise of a shared comment write
    /// (`kition_kit::comments::premise`) where the kit states none on the same object.
    pub(crate) fn comment_under(&self, command: &str, params: &Value) -> Option<Under> {
        use kition_kit::comments::{COMMENT, THREAD};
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
        let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
        let (thread, comment) = if id.starts_with(THREAD) {
            (Some(id.to_owned()), None)
        } else if let Some(identity) = id.strip_prefix(COMMENT) {
            (self.thread_of(identity), Some(id))
        } else {
            (None, None)
        };
        match (command, thread, comment) {
            ("comment.edit", Some(thread), Some(comment)) => {
                premises.push(on(&thread).fields(["comments"]));
                premises.push(on(comment).fields(["author", "body"]));
            }
            ("comment.delete", Some(thread), Some(comment)) => {
                premises.push(on(&thread).fields(["comments"]));
                premises.push(on(comment));
            }
            ("comment.delete", Some(thread), None) => premises.push(on(&thread)),
            _ => {}
        }
        Some(Under { premises, ..Under::default() })
    }

    /// The `thread:…` id of the thread holding the comment whose object id is `identity`.
    fn thread_of(&self, identity: &str) -> Option<String> {
        let kdm = self.session.threads_kdm()?;
        let threads = kition_kit::kdm::comment::threads(kdm.kdm_state()).ok()?;
        let thread = threads.iter().find(|thread| thread.comments.iter().any(|comment| comment.id.as_str() == identity))?;
        Some(kition_kit::comments::thread_id(&thread.id))
    }

    /// An agent's anchor in the form the drawing stores: each `entity:…` id as its handle, the
    /// space's layout id as the space, the point `{x, y}`; any other form is refused with the one.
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
                "point" => ids::point_json(ids::point2(command, "anchor.point", value).map_err(|e| refuse(e.to_string()))?),
                "quote" | "label" => value.clone(),
                other => return Err(refuse(format!("`anchor.{other}` is no part of a drawing's anchor"))),
            };
            out.insert(key.clone(), stored);
        }
        Ok(Value::Object(out))
    }

    fn comments_beside_file(&self) -> bool {
        // A shared drawing may open with a name and a snapshot alone.
        let name = self.session.state().ok().and_then(|state| state.path.as_deref());
        !(self.kcad || self.native.is_some() || name.is_some_and(crate::native_name))
    }

    /// An agent reads tool ids. The editor keeps object ids and, for a DXF, the corresponding
    /// tool ids in an optional anchor member that survives a save without the KDM state.
    fn thread_places(&self, listed: &mut Value, agent: bool) {
        use kition_cad_engine::agent::ids::{self, Record};
        let (Ok(d), Some(kdm)) = (self.session.doc(), self.session.threads_kdm()) else { return };
        let model = kdm.model();
        // Headless translates object ids in replies even for a user. The web host
        // takes the editor's answer directly for the comments part.
        let headless = crate::agent_face::agent_face();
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
                let mut dxf = serde_json::Map::new();
                let mut show = |item: &mut Value, live: Option<String>| {
                    let Some(id) = item.as_str() else { return };
                    if !agent && headless && live.is_some() {
                        return;
                    }
                    let Some(tool) = live.or_else(|| kdm.missing_comment_tool_id(id).map(str::to_owned)) else { return };
                    if agent || headless {
                        *item = Value::String(tool);
                    } else if id != kdm_model::comments::MODEL {
                        dxf.insert(id.to_owned(), Value::String(tool));
                    }
                };
                if let Some(list) = anchor.get_mut("ids").and_then(Value::as_array_mut) {
                    for item in list.iter_mut() {
                        let handle = item.as_str().and_then(|id| model.ids().entities.local(&kition_kit::kdm::ObjectId::from_string(id)));
                        show(item, handle.map(ids::entity));
                    }
                }
                if let Some(item) = anchor.get_mut("page") {
                    show(item, item.as_str().and_then(layout_of_page));
                }
                if !dxf.is_empty() {
                    anchor.insert("dxf".into(), Value::Object(dxf));
                }
            }
            if !agent {
                continue;
            }
            if let Some([x, y]) = thread.get("at").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])) {
                thread["at"] = ids::point_json(kition_cad_geom::Vec2::new(x, y));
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

#[cfg(test)]
mod tests {
    /// A comment's time is kition-sdk's (`kition_kit::comments::iso`): UTC to the second.
    #[test]
    fn writes_utc_to_the_second() {
        assert_eq!(kition_kit::comments::iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(kition_kit::comments::iso(1_764_720_000_000), "2025-12-03T00:00:00Z");
        assert_eq!(kition_kit::comments::iso(951_782_400_000 + 3_723_000), "2000-02-29T01:02:03Z");
    }
}
