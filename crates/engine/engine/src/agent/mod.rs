//! The drawing as an agent sees it: one way per thing (the agent interface standard, kition-sdk
//! `docs/standards/agent-interface.md`). A small set of commands that name objects by typed ids
//! ([`ids`]: `entity:<handle>`, `layer:…`, `textStyle:…`, `dimStyle:…`, `linetype:…`, `block:…`,
//! `layout:…`, `layout:model`) and take their values in one form (points `{x, y}`, degrees,
//! `delta`, `kdm.Color`, one "by layer"), listed in [`catalog`] and run by [`run`]; a read in the
//! same names ([`read`]). The person's editor keeps every command as it is: the kit's headless
//! executable serves this face, and `kit.json`'s `agent.editorOnly` keeps every other command from
//! an agent.
//!
//! A call runs as the hidden engine command [`CALL`], so it is one undo step that a failure takes
//! back whole, and it leaves the person's space, selection and current layer and styles as they were.

pub mod catalog;
pub mod ids;
pub mod read;
mod run;

pub use run::Step;
use serde_json::{Value, json};

use crate::cmd::CommandSpec;
use crate::{Result, Session};

/// The engine command an agent's call runs as: `{command, params}`.
pub const CALL: &str = "agent.call";

/// [`CALL`]'s spec: found by id, never listed.
pub static SPEC: CommandSpec = CommandSpec::new(CALL, "Agent", call_spec);

fn call_spec(s: &mut Session, p: &Value) -> Result<Value> {
    let command = p.get("command").and_then(Value::as_str).unwrap_or_default().to_owned();
    let params = p.get("params").cloned().unwrap_or_else(|| json!({}));
    call(s, &command, &params)
}

/// The params of an agent's call of `command` for [`CALL`].
pub fn wrap(command: &str, params: Value) -> Value {
    json!({ "command": command, "params": params })
}

/// Runs the offered command `command`, leaving the editor's state (space, selection, views) and
/// the layer new objects go on as they were.
pub fn call(s: &mut Session, command: &str, params: &Value) -> Result<Value> {
    if !catalog::is_kept(command) {
        return Err(ids::bad(command, "is not a command an agent runs"));
    }
    let kept = s.editor_state();
    let layer = s.layer_override.clone();
    let result = run::run(s, command, params);
    s.layer_override = layer;
    if let Some(kept) = kept {
        // Fails only when the drawing is gone, which leaves nothing to put back.
        let _ = s.restore_editor_state(&kept);
    }
    result
}

/// The engine's own form of an offered call, for the premises a write rests on: the engine command
/// it runs and its parameters (handles in hexadecimal, records by name), and where a create draws.
/// `Err` when the call is refused before it runs.
pub fn engine_form(d: &kition_cad_doc::Drawing, command: &str, params: &Value) -> Result<Step> {
    run::premise_step(d, command, params)
}
