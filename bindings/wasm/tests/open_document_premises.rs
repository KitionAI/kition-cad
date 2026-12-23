//! What the page answers the guard of an agent's write (`ai/premise`) while a person has the
//! drawing open: the ids the headless kit answers, not the drawing's own keys.
//!
//! A process turns the agent's face on for good, so the two readings are one test in a file of
//! its own: first as the page, then as the headless kit.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_kit::{CadDocument, agent_face};
use kition_kit::KitDocument;
use serde_json::{Value, json};

fn under(document: &CadDocument, command: &str, params: &Value) -> Value {
    kition_kit::premise::read(document, "under", &json!({ "command": command, "params": params }))
        .unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// Every id an answer of `under` names: its objects', its reads', its writes' and its shift's.
fn ids(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(text) if key == "id" => found.push(text.clone()),
                    Value::Array(list) if matches!(key.as_str(), "ids" | "objects") => {
                        found.extend(list.iter().filter_map(Value::as_str).map(str::to_owned));
                        list.iter().for_each(|value| ids(value, found));
                    }
                    _ => ids(value, found),
                }
            }
        }
        Value::Array(list) => list.iter().for_each(|value| ids(value, found)),
        _ => {}
    }
}

#[test]
fn the_page_answers_the_guard_by_the_ids_the_headless_kit_answers() {
    let mut document = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let line = document.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap()["ids"][0].clone();
    let wall = format!("entity:{}", line.as_str().unwrap());
    let steps = [
        ("text.add", json!({ "at": { "x": 10, "y": 10 }, "text": "Note" }), "textStyle:Standard"),
        ("multilineText.add", json!({ "at": { "x": 10, "y": 10 }, "text": "Note" }), "textStyle:Standard"),
        (
            "dimension.add",
            json!({ "type": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 100, "y": 0 }, "at": { "x": 50, "y": 20 } }),
            "dimStyle:Standard",
        ),
        ("object.move", json!({ "ids": [wall], "delta": { "x": 5, "y": 0 } }), wall.as_str()),
    ];
    assert!(!agent_face::agent_face(), "this process serves the page");
    let page: Vec<Value> = steps.iter().map(|(command, params, _)| under(&document, command, params)).collect();
    assert!(!agent_face::agent_face(), "one answer to the guard does not change what the page serves");
    for ((command, _, expected), answer) in steps.iter().zip(&page) {
        let mut found = Vec::new();
        ids(answer, &mut found);
        assert!(found.iter().any(|id| id == expected), "{command}: {expected} is not among {found:?} in {answer}");
        for id in &found {
            let bare = id.chars().all(|c| c.is_ascii_hexdigit()) || id.starts_with("textstyle:") || id.starts_with("dimstyle:");
            assert!(!bare, "{command}: `{id}` is the drawing's own key, not an id the tools answer: {answer}");
        }
    }
    agent_face::serve_agents();
    for ((command, params, _), answer) in steps.iter().zip(&page) {
        assert_eq!(answer, &under(&document, command, params), "{command}: the page answers what the headless kit answers");
    }
}
