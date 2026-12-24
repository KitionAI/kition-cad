//! A host's steps through the tools (`origin: "system"`) are in the form `cad_commands` lists, as an
//! agent's are, on a closed drawing and on an open one (agent-interface R16), and the drawing is
//! summed up by what is in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::testing::check_host_steps;
use serde_json::{Value, json};

fn drawing() -> CadDocument {
    CadDocument::create("Plan.dxf", 420, 297).unwrap()
}

fn step(doc: &mut CadDocument, step: &Value, origin: &Origin) -> Result<Value, String> {
    doc.execute_as(step["command"].as_str().unwrap(), step["params"].clone(), origin)
}

/// The steps of the guide's `cad_run`.
fn guide() -> Value {
    let guide = include_str!("../../../agent/guide.md");
    let run = guide.split("cad_run ").nth(1).unwrap();
    serde_json::Deserializer::from_str(run).into_iter::<Value>().next().unwrap().unwrap()["steps"].clone()
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_steps_run_as_an_agents_do() {
    let doc = check_host_steps(&guide(), drawing, step).unwrap();
    assert_eq!(doc.summary(), "4 entities, 3 layers");
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_comment_names_entities_as_an_agents_does() {
    let steps = json!([
        { "command": "circle.add", "as": "hole", "params": { "center": { "x": 20, "y": 15 }, "radius": 3 } },
        { "command": "comment.add", "as": "asked", "params": { "anchor": { "ids": ["$hole"] }, "body": "Drill or punch?" } },
        { "command": "comment.reply", "params": { "id": "$asked", "body": "Drill." } },
        { "command": "comment.list", "params": {} },
    ]);
    check_host_steps(&steps, drawing, step).unwrap();
}

// regressions/issue-summary-is-a-size
#[test]
fn a_drawing_is_summed_up_by_what_is_in_it() {
    let mut doc = drawing();
    assert_eq!(doc.summary(), "empty");
    let circle = json!({ "center": { "x": 20, "y": 15 }, "radius": 3 });
    doc.execute_as("circle.add", circle.clone(), &Origin::agent("a1")).unwrap();
    assert_eq!(doc.summary(), "1 entity, 2 layers");
    doc.execute_as("layer.add", json!({ "name": "Walls" }), &Origin::agent("a1")).unwrap();
    doc.execute_as("circle.add", circle, &Origin::agent("a1")).unwrap();
    assert_eq!(doc.summary(), "2 entities, 3 layers");
}
