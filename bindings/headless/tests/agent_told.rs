//! What an agent is told is so, through the kits' MCP server's tools on the `kition-cad`
//! executable:
//!
//! - `object.query` counts the entities its answer holds, never cut behind its back, and says
//!   where the next page starts while more match.
//! - A refused command names what the agent runs instead, in words that read after "use", and only
//!   commands it is offered.
//! - A parameter a command requires is not described as one that can be left out.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

struct Workspace {
    kits: KitManager,
    _dir: tempfile::TempDir,
}

impl Workspace {
    /// A folder with `Plan.dxf`, a drawing of `circles` circles.
    fn new(circles: usize) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = CadDocument::create("Plan.dxf", 420, 297).unwrap();
        for n in 0..circles {
            doc.execute("circle.add", json!({ "center": [n * 20, 10], "radius": 5 })).unwrap();
        }
        std::fs::write(dir.path().join("Plan.dxf"), doc.save(Some("Plan.dxf")).unwrap()).unwrap();
        let kit = KitDefinition::from_manifest_text(MANIFEST).unwrap();
        let kits = KitManager::new(Some(dir.path().into()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);
        Self { kits, _dir: dir }
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), "agent-told").await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.unwrap_or_else(|error| panic!("{tool} {input}: {error:?}")).output
    }

    /// The step an `object.query` with `params` ran: its result, and what the tool cut of it.
    async fn query(&self, params: Value) -> Value {
        let ran = self.ok("cad_run", json!({ "path": "Plan.dxf", "steps": [{ "command": "object.query", "params": params }] })).await;
        let step = &ran["completed"][0];
        assert!(step.get("truncated").is_none(), "the answer is not cut behind the kit's back: {}", step["truncated"]);
        let result = step["result"].clone();
        assert_eq!(result["returned"].as_u64().unwrap() as usize, result["entities"].as_array().unwrap().len(), "`returned` counts the entities");
        result
    }

    /// Every command the tools list, in detail.
    async fn commands(&self) -> Vec<Value> {
        let listed = self.ok("cad_commands", json!({ "path": "Plan.dxf" })).await;
        let mut commands = Vec::new();
        for id in listed["commands"].as_array().unwrap().iter().map(|command| command["id"].as_str().unwrap()) {
            let found = self.ok("cad_commands", json!({ "path": "Plan.dxf", "query": id, "detail": true })).await;
            commands.push(found["commands"].as_array().unwrap().iter().find(|command| command["id"] == id).unwrap_or_else(|| panic!("{id}")).clone());
        }
        commands
    }

    async fn stop(self) {
        self.kits.shutdown().await;
    }
}

/// The command ids a text names (`layer.add`, not `layer:3` or a sentence's end).
fn named(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '*'))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| word.split_once('.').is_some_and(|(space, name)| space.starts_with(|c: char| c.is_ascii_lowercase()) && !name.is_empty()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_query_counts_what_it_answers_and_says_where_the_next_page_starts() {
    const CIRCLES: usize = 70;
    let ws = Workspace::new(CIRCLES);
    // More than one answer holds: page after page by `nextOffset`, each entity once.
    let (mut ids, mut offset, mut pages) = (BTreeSet::new(), json!(0), 0);
    loop {
        let page = ws.query(json!({ "kind": "circle", "offset": offset })).await;
        assert_eq!((&page["count"], &page["offset"]), (&json!(CIRCLES), &offset));
        ids.extend(page["entities"].as_array().unwrap().iter().map(|entity| entity["id"].as_str().unwrap().to_owned()));
        pages += 1;
        match page.get("nextOffset") {
            Some(next) => {
                assert_eq!(next.as_u64().unwrap() as usize, ids.len(), "the next page starts after what was answered");
                offset = next.clone();
            }
            None => break,
        }
    }
    assert_eq!(ids.len(), CIRCLES);
    assert!(pages > 1, "seventy circles do not fit in one answer");
    // A page the caller limits, and an answer that holds all that match.
    let limited = ws.query(json!({ "limit": 3 })).await;
    assert_eq!((&limited["returned"], &limited["nextOffset"]), (&json!(3), &json!(3)));
    let last = ws.query(json!({ "offset": CIRCLES - 2 })).await;
    assert_eq!((&last["returned"], last.get("nextOffset")), (&json!(2), None));
    ws.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_names_what_an_agent_runs_in_words_that_read_after_use() {
    let ws = Workspace::new(1);
    let offered: BTreeSet<String> = ws.commands().await.iter().map(|command| command["id"].as_str().unwrap().to_owned()).collect();
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let closed = manifest["agent"]["editorOnly"].as_object().unwrap();
    let mut wrong = Vec::new();
    for (key, text) in closed.iter().filter_map(|(key, text)| Some((key, text.as_str()?))) {
        // "use {text}": a thing to use, or "nothing: <why>"; never a sentence of its own.
        let first = text.split([' ', ':']).next().unwrap();
        if ["give", "leave", "name", "write", "an"].contains(&first) || (first == "nothing" && !text.starts_with("nothing: ")) {
            wrong.push(format!("{key}: \"use {text}\" is no phrase"));
        }
        for command in named(text).into_iter().filter(|command| !offered.contains(*command)) {
            wrong.push(format!("{key}: names {command}, which an agent is not offered"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // What an agent does by another command is named.
    for (key, instead) in
        [("edit.find", "object.query"), ("edit.replace", "object.set"), ("grip.move", "object.move"), ("file.recover", "file.audit {fix: true}")]
    {
        let refused = ws.call("cad_run", &json!({ "path": "Plan.dxf", "steps": [{ "command": key }] })).await.unwrap_err();
        assert!(refused.message.contains(instead), "{key}: {}", refused.message);
    }
    ws.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_required_parameter_is_not_described_as_left_out() {
    let ws = Workspace::new(1);
    let mut wrong = Vec::new();
    for command in ws.commands().await {
        for name in command["params"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let description = command["params"]["properties"][name]["description"].as_str().unwrap_or_default();
            if description.contains("left out:") {
                wrong.push(format!("{} requires `{name}`: {description}", command["id"]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    ws.stop().await;
}
