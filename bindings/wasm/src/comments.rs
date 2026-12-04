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

/// The comment commands, as the kit offers them.
pub fn commands() -> Vec<KitCommand> {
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

/// Whether `command` is one of the comment commands.
pub fn is_comment(command: &str) -> bool {
    command == "comment.list" || kdm_model::comments::WRITES.contains(&command)
}

impl CadDocument {
    /// Runs comment command `command` (see [`is_comment`]).
    pub(crate) fn comment_command(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        if command == "comment.list" {
            let Some(kdm) = self.session.kdm() else { return Ok(json!({ "threads": [] })) };
            return kdm_model::comments::list(kdm.model(), kdm.replica(), params);
        }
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

    /// The handle of the entity `text` names: its handle, or its object id.
    fn entity_handle(&self, text: &str) -> Option<String> {
        if let Some(h) = kition_cad_doc::Handle::parse_hex(text)
            && self.session.doc().ok()?.entity(h).is_some()
        {
            return Some(h.hex());
        }
        let kdm = self.session.kdm()?;
        kdm.model().ids().entities.local(&kition_kit::kdm::ObjectId::from_string(text)).map(kition_cad_doc::Handle::hex)
    }
}
