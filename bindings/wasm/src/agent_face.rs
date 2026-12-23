//! Whether this process serves the drawing to agents (the headless kit, `kition-cad`), and the ids
//! as the agent's tools see them there.
//!
//! The drawing's schema names an entity `entity:<handle>` and the named records by their command
//! words (`textStyle:…`, `dimStyle:…`); the premises the kit declares ([`crate::place`]) name an
//! entity by its bare handle and a record by the drawing's lower-case key word. Where the process
//! serves agents, every premise answer the guard reads goes through [`typed`] (and every id the
//! guard hands back through [`untyped`]), so a write by id holds exactly the objects the guard
//! sees change.

use std::sync::atomic::{AtomicBool, Ordering};

use kition_cad_doc::{Drawing, Handle};
use serde_json::{Value, json};

static AGENT_FACE: AtomicBool = AtomicBool::new(false);

/// Says this process serves its documents to agents through the kits' tools (`kition-cad`): a
/// document then lists, runs and reads the agent's face of the drawing
/// ([`kition_cad_engine::agent`]). The person's editor (the page) never turns it on.
pub fn serve_agents() {
    AGENT_FACE.store(true, Ordering::SeqCst);
}

thread_local! {
    /// Set for the length of one call that serves the agent in a process that serves the person
    /// ([`as_agent`]): the page's engine answering the guard of an agent's write.
    static CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this process serves the agent's face ([`serve_agents`]), or this call does ([`as_agent`]).
pub fn agent_face() -> bool {
    AGENT_FACE.load(Ordering::SeqCst) || CALL.with(std::cell::Cell::get)
}

/// Runs `call` in the agent's face, whatever the process serves (`KitDocument::as_agent`).
pub fn as_agent<T>(call: impl FnOnce() -> T) -> T {
    let before = CALL.with(|flag| flag.replace(true));
    let answer = call();
    CALL.with(|flag| flag.set(before));
    answer
}

/// The refusal of a command the agent is not offered, run by an agent in the person's editor:
/// it names the agent's way (`kit.json` `agent.editorOnly`), as the headless kit's gate does.
pub fn closed(command: &str) -> String {
    static WAYS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let ways = WAYS.get_or_init(|| {
        serde_json::from_str::<Value>(include_str!("../../../kit.json")).map(|kit| kit["agent"]["editorOnly"].clone()).unwrap_or(Value::Null)
    });
    match ways[command].as_str() {
        Some(way) => format!("unknown-command: `{command}` is a command of the person's editor; an agent's way: {way}"),
        None => format!("unknown-command: `{command}` is a command of the person's editor; cad_commands lists the commands an agent runs"),
    }
}

/// The record prefixes the kit's declarations write, and the schema's.
const PREFIXES: &[(&str, &str)] = &[
    ("textstyle:", "textStyle:"),
    ("dimstyle:", "dimStyle:"),
    ("mleaderstyle:", "multileaderStyle:"),
    ("tablestyle:", "tableStyle:"),
    ("layerstate:", "layerState:"),
    ("plotstyletable:", "plotStyleTable:"),
];

fn is_entity(d: &Drawing, text: &str) -> Option<Handle> {
    let h = Handle::parse_hex(text).filter(|_| text.chars().all(|c| c.is_ascii_hexdigit()))?;
    (d.entity(h).is_some() || d.blocks.values().any(|b| b.entities.get(h).is_some())).then_some(h)
}

/// An id the kit's declarations wrote, as the schema names it.
pub fn typed_id(d: &Drawing, v: &mut Value) {
    let Some(text) = v.as_str() else { return };
    if let Some(h) = is_entity(d, text) {
        *v = json!(format!("entity:{}", h.hex()));
        return;
    }
    for (from, to) in PREFIXES {
        if let Some(rest) = text.strip_prefix(from) {
            *v = json!(format!("{to}{rest}"));
            return;
        }
    }
}

/// An id as the schema names it, as the kit's declarations take it.
pub fn untyped_id(v: &mut Value) {
    let Some(text) = v.as_str() else { return };
    if let Some(rest) = text.strip_prefix("entity:") {
        *v = json!(rest);
        return;
    }
    for (to, from) in PREFIXES {
        if let Some(rest) = text.strip_prefix(from) {
            *v = json!(format!("{to}{rest}"));
            return;
        }
    }
}

/// Every id of `under` as the schema names it.
pub fn typed(d: &Drawing, mut under: kition_kit::Under) -> kition_kit::Under {
    under.objects.iter_mut().for_each(|v| typed_id(d, v));
    for w in &mut under.within {
        typed_id(d, &mut w.parent);
    }
    for o in &mut under.orders {
        typed_id(d, &mut o.parent);
        o.objects.iter_mut().for_each(|v| typed_id(d, v));
    }
    for p in &mut under.premises {
        typed_id(d, &mut p.id);
    }
    for c in &mut under.content {
        typed_id(d, &mut c.id);
    }
    under
}

/// [`typed`] for a covered answer.
pub fn typed_covered(d: &Drawing, mut at: kition_kit::CoveredAt) -> kition_kit::CoveredAt {
    at.under.iter_mut().for_each(|v| typed_id(d, v));
    for c in &mut at.covered {
        typed_id(d, &mut c.id);
    }
    at
}

/// A finding as an agent reads it: its object by its typed id, its fix in the offered command's
/// one form (a fix no offered command makes is left out).
pub fn diagnostic(d: &Drawing, mut found: kition_kit::diagnostics::Diagnostic) -> kition_kit::diagnostics::Diagnostic {
    use kition_cad_engine::agent::ids::{self, Record};
    if let Some(id) = found.target.object_id.as_ref().and_then(|id| id.as_str()).map(str::to_owned) {
        let mut v = json!(id);
        typed_id(d, &mut v);
        found.target.object_id = v.as_str().map(|t| kition_kit::diagnostics::ObjectRef::Text(t.to_owned()));
    }
    if let Some(path) = found.target.path.clone() {
        if let Some(name) = path.strip_prefix("layer:") {
            found.target.path = Some(ids::record(d, Record::Layer, name));
        } else {
            let mut v = json!(path);
            typed_id(d, &mut v);
            found.target.path = v.as_str().map(str::to_owned);
        }
    }
    let typed_list = |v: &Value| -> Value {
        let mut list = v.clone();
        if let Some(items) = list.as_array_mut() {
            items.iter_mut().for_each(|item| typed_id(d, item));
        }
        list
    };
    found.fix = found.fix.take().and_then(|fix: kition_kit::diagnostics::Fix| {
        let params = fix.params.clone().unwrap_or_else(|| json!({}));
        let (command, params) = match fix.command.as_str() {
            "object.delete" => ("edit.delete", json!({ "ids": typed_list(&params["ids"]) })),
            "object.setProperties" => {
                let mut p = params.clone();
                p["ids"] = typed_list(&params["ids"]);
                ("object.set", p)
            }
            "layer.set" => {
                let mut p = params.clone();
                let name = p.as_object_mut().and_then(|o| o.remove("name")).and_then(|n| n.as_str().map(str::to_owned)).unwrap_or_default();
                p["id"] = json!(ids::record(d, Record::Layer, &name));
                ("layer.set", p)
            }
            "file.audit" => ("file.audit", params),
            _ => return None,
        };
        Some(kition_kit::diagnostics::Fix { command: command.to_owned(), params: Some(params) })
    });
    found
}

/// The commands as an agent is offered them ([`kition_cad_engine::agent::catalog`]): each
/// offered command in its one form, with nothing read from the editor's state; the others stay
/// listed for the host, and `kit.json`'s `agent.editorOnly` keeps them from an agent.
pub fn commands(commands: &mut Vec<kition_kit::KitCommand>) {
    use kition_cad_engine::agent::catalog;
    for kept in catalog::kept() {
        let notation = format!(
            "{{{}}}",
            kept.schema
                .as_object()
                .map(|m| m.iter().map(|(k, v)| if v["required"] == true { k.clone() } else { format!("{k}?") }).collect::<Vec<_>>().join(", "))
                .unwrap_or_default()
        );
        // The entities it acts on, for the premise guard: `ids` or `id` when they take `entity:` ids.
        let names_entities = |key: &str| {
            let node = &kept.schema[key];
            node.is_object()
                && (node["items"]["description"].as_str().is_some_and(|d| d.contains("`entity:"))
                    || node["description"].as_str().is_some_and(|d| d.starts_with("the ") && d.contains("an `entity:")))
        };
        let targets = if names_entities("ids") {
            Some("ids")
        } else if names_entities("id") {
            Some("id")
        } else {
            None
        };
        let command = kition_kit::KitCommand {
            id: kept.id.to_owned(),
            title: kept.title.to_owned(),
            description: kept.description,
            params: Some(notation),
            schema: Some(kept.schema),
            mutates: kept.mutates,
            enabled: true,
            targets,
            ..Default::default()
        };
        match commands.iter().position(|c| c.id == kept.id) {
            Some(at) => commands[at] = command,
            None => commands.push(command),
        }
    }
}

/// [`untyped_id`] of a copy.
pub fn untyped(id: &Value) -> Value {
    let mut v = id.clone();
    untyped_id(&mut v);
    v
}
