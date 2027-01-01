//! One way per thing: what an agent is offered is exactly what the kit takes, through the kits'
//! tools on the `kition-cad` executable, as an agent calls them.
//!
//! - The guide's start section stays within 3,500 characters, and every example in the guide runs
//!   as written.
//! - Written forms: each command offered lists exactly the members it takes; each listed member
//!   is taken, an unlisted one is refused naming it; a second spelling of a value (a point as
//!   `{x, y}` or a string, a bare number or a name for an object, a colour by name) is refused
//!   naming the one form; object.set refuses a member the kind of an entity lacks, naming what
//!   that kind takes, with an example that runs as written.
//! - Each command `kit.json` keeps for a person (`agent.editorOnly`) is refused, naming the kept
//!   way, and is not listed; every command the kit has is offered, passed through or kept for a
//!   person (an allow-list: nothing else reaches an agent).
//! - Read and write use one name: each entity object.query reads, written back through object.set,
//!   reads the same; an attribute definition's flag (`invisible`) and its visibility (`hidden`)
//!   each read and write in their own name.
//!   `cad_query` reads the members the schema names for an agent (a dimension's points, the
//!   attribute definition's flag) in those names, and every kind written back reads the same in it.
//! - On the kit's DXF corpus (`conformance/`, `examples/`): a run of two steps with `basis` and `as`
//!   is not refused, and a drawing another program made saves unchanged.
//! - The premise guard holds every kept write: another writer's change of what the write reads
//!   refuses it as a conflict naming the object by its typed id; an unrelated change merges.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");
const MANIFEST: &str = include_str!("../../../kit.json");
const AGENT: &str = "agent-one-way";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(MANIFEST).unwrap()
}

/// `agent.editorOnly`: each key with what an agent uses instead.
fn closed() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["agent"]["editorOnly"].as_object().unwrap().iter().map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned())).collect()
}

/// The commands an agent is offered.
fn offered() -> BTreeSet<String> {
    kition_cad_kit::engine::agent::catalog::kept().into_iter().map(|k| k.id.to_owned()).collect()
}

struct Workspace {
    kits: KitManager,
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let kits = KitManager::new(Some(dir.path().into()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);
        Self { kits, dir }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.dir.path().join(name), bytes).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(name)).unwrap()
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), AGENT).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.unwrap_or_else(|e| panic!("{tool} {input}: {e:?}")).output
    }

    async fn refused(&self, tool: &str, input: Value) -> Value {
        match self.call(tool, &input).await {
            Err(error) => error.structured(),
            Ok(answer) => panic!("{tool} {input} was expected to be refused: {}", answer.output),
        }
    }

    /// A new, empty drawing named `name`, through the tools.
    async fn new_drawing(&self, name: &str) {
        self.ok("cad_create", json!({ "path": name })).await;
    }

    async fn run(&self, path: &str, steps: Value) -> Value {
        self.ok("cad_run", json!({ "path": path, "steps": steps })).await
    }

    async fn basis(&self, path: &str) -> Value {
        self.ok("cad_inspect", json!({ "path": path })).await["revision"].clone()
    }

    async fn stop(self) {
        self.kits.shutdown().await;
    }
}

/// The answer of a run's step `n`.
fn result(run: &Value, n: usize) -> Value {
    run["completed"][n]["result"].clone()
}

fn message(error: &Value) -> String {
    error.to_string()
}

/// The entities object.query reads in model space.
async fn entities(w: &Workspace, path: &str) -> Vec<Value> {
    every_page(w, path, json!({})).await
}

/// Every entity object.query reads with `params`, page by page (`limit`, `offset`), so that no
/// answer is cut to fit.
async fn every_page(w: &Workspace, path: &str, params: Value) -> Vec<Value> {
    let mut all: Vec<Value> = Vec::new();
    loop {
        let mut page = params.clone();
        page["limit"] = json!(8);
        page["offset"] = json!(all.len());
        let run = w.run(path, json!([{ "command": "object.query", "params": page }])).await;
        assert!(run["completed"][0].get("truncated").is_none(), "a page of 8 fits: {run}");
        let read = result(&run, 0);
        all.extend(read["entities"].as_array().cloned().unwrap_or_default());
        if read["returned"] == json!(0) || all.len() >= read["count"].as_u64().unwrap() as usize {
            return all;
        }
    }
}

/// Every kind of thing an agent makes, in one run from a new drawing: layers, lines, a closed
/// polyline, a circle and an arc, text, a linear dimension, a hatch, a block and two references,
/// a layout with a viewport; each create answers `{id}`, and `as` names it for a later step.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_drawing_takes_every_kind_of_thing_in_one_way() {
    let w = Workspace::new();
    w.new_drawing("Plan.dxf").await;
    let run = w
        .run(
            "Plan.dxf",
            json!([
                { "command": "layer.add", "params": { "name": "Walls", "color": { "index": 1 } }, "as": "walls" },
                { "command": "line.add", "params": { "start": { "x": 0, "y": 0 }, "end": { "x": 100, "y": 0 }, "layer": "$walls" }, "as": "base" },
                { "command": "polyline.add", "params": { "vertices": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }, { "x": 100, "y": 60 }, { "x": 0, "y": 60 }], "closed": true, "layer": "$walls" }, "as": "outline" },
                { "command": "circle.add", "params": { "center": { "x": 50, "y": 30 }, "radius": 10 }, "as": "hole" },
                { "command": "arc.add", "params": { "center": { "x": 0, "y": 0 }, "radius": 20, "startAngle": 0, "endAngle": 90, "color": { "rgb": "#FF8000" } } },
                { "command": "text.add", "params": { "at": { "x": 10, "y": 70 }, "text": "Plan", "height": 5 } },
                { "command": "dimension.add", "params": { "type": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 100, "y": 0 }, "at": { "x": 50, "y": -15 } } },
                { "command": "hatch.add", "params": { "boundary": ["$outline"], "pattern": "ANSI31" } },
                { "command": "block.add", "params": { "name": "Mark", "base": { "x": 0, "y": 0 }, "ids": ["$hole"], "keep": "delete" }, "as": "mark" },
                { "command": "block.insert", "params": { "block": "$mark", "at": { "x": 20, "y": 20 } } },
                { "command": "block.insert", "params": { "block": "$mark", "at": { "x": 80, "y": 40 }, "rotation": 45 } },
                { "command": "layout.add", "params": { "name": "Sheet" }, "as": "sheet" },
                { "command": "viewport.add", "params": { "layout": "$sheet", "p1": { "x": 10, "y": 10 }, "p2": { "x": 200, "y": 150 } }, "as": "vp" },
                { "command": "viewport.set", "params": { "id": "$vp", "scale": 1 } },
            ]),
        )
        .await;
    assert_eq!(result(&run, 0)["id"], "layer:Walls", "{run}");
    for n in [1, 2, 3, 4, 5, 6, 7, 9, 10, 12] {
        assert!(result(&run, n)["id"].as_str().is_some_and(|id| id.starts_with("entity:")), "step {n}: {run}");
    }
    assert_eq!(result(&run, 8)["id"], "block:Mark", "{run}");
    assert_eq!(result(&run, 11)["id"], "layout:Sheet", "{run}");
    let all = entities(&w, "Plan.dxf").await;
    let kinds: BTreeSet<&str> = all.iter().filter_map(|e| e["kind"].as_str()).collect();
    for kind in ["line", "lwPolyline", "arc", "text", "dimension", "hatch", "insert"] {
        assert!(kinds.contains(kind), "{kind} in {kinds:?}");
    }
    let line = all.iter().find(|e| e["kind"] == "line").unwrap();
    assert_eq!(
        (line["start"].clone(), line["end"].clone(), line["layer"].clone()),
        (json!({ "x": 0.0, "y": 0.0, "z": 0.0 }), json!({ "x": 100.0, "y": 0.0, "z": 0.0 }), json!("layer:Walls")),
        "{line}"
    );
    assert_eq!(line["color"], json!({ "byLayer": true }), "a create's colour left out is by layer: {line}");
    w.stop().await;
}

// ---- the guide ----

/// The text between the guide's start markers.
fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    &GUIDE[from..to]
}

/// The calls of a ```json block of the guide: `tool {input}`, each optionally followed by
/// `→ {answer}` (what the call answers, compared member by member).
fn calls(block: &str) -> Vec<(String, Value, Option<Value>)> {
    let mut out: Vec<(String, Value, Option<Value>)> = Vec::new();
    let mut rest = block.trim();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('→') {
            let (value, tail) = json_prefix(after.trim_start());
            out.last_mut().unwrap().2 = Some(value);
            rest = tail.trim_start();
            continue;
        }
        let space = rest.find(' ').unwrap();
        let tool = rest[..space].to_owned();
        let (value, tail) = json_prefix(rest[space..].trim_start());
        out.push((tool, value, None));
        rest = tail.trim_start();
    }
    out
}

/// The JSON value at the start of `text`, and what follows it.
fn json_prefix(text: &str) -> (Value, &str) {
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    let value = stream.next().unwrap().unwrap();
    let used = stream.byte_offset();
    (value, &text[used..])
}

/// Every ```json block of `text`.
fn blocks(text: &str) -> Vec<&str> {
    text.split("```json").skip(1).map(|part| &part[..part.find("```").unwrap()]).collect()
}

/// `answer` holds every member `expected` names, with the same value.
fn holds(answer: &Value, expected: &Value) -> bool {
    match (answer, expected) {
        (Value::Object(a), Value::Object(e)) => e.iter().all(|(k, v)| a.get(k).is_some_and(|got| holds(got, v))),
        _ => answer == expected,
    }
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let n = start().chars().count();
    assert!(n <= 3500, "the start section is {n} characters");
    assert!(!start().contains("cad_batch") && !start().contains("\"on\""), "the start section names a second way");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_example_in_the_guide_runs_as_written() {
    let examples = blocks(GUIDE);
    assert!(!examples.is_empty());
    for block in examples {
        let w = Workspace::new();
        for (tool, input, expected) in calls(block) {
            let answer = w.ok(&tool, input.clone()).await;
            if let Some(expected) = expected {
                assert!(holds(&answer, &expected), "{tool} {input}: answered {answer}, the guide says {expected}");
            }
        }
        w.stop().await;
    }
}

// ---- written forms ----

/// A drawing with one entity of each kind the commands below act on: their ids by role.
async fn fixture(w: &Workspace, path: &str) -> Value {
    w.new_drawing(path).await;
    let roles = [
        "layer",
        "line",
        "circle",
        "arc",
        "polyline",
        "text",
        "dimension",
        "table",
        "hatch",
        "block",
        "insert",
        "layout",
        "viewport",
        "line2",
        "line3",
        "t1",
        "t2",
        "t3",
        "t4",
        "attdef",
    ];
    let run = w
        .run(
            path,
            json!([
                { "command": "layer.add", "params": { "name": "Walls" } },
                { "command": "line.add", "params": { "start": { "x": 0, "y": 0 }, "end": { "x": 100, "y": 0 } } },
                { "command": "circle.add", "params": { "center": { "x": 50, "y": 50 }, "radius": 10 } },
                { "command": "arc.add", "params": { "center": { "x": 0, "y": 0 }, "radius": 30, "startAngle": 0, "endAngle": 90 } },
                { "command": "polyline.add", "params": { "vertices": [{ "x": 200, "y": 0 }, { "x": 300, "y": 0 }, { "x": 300, "y": 100 }, { "x": 200, "y": 100 }], "closed": true }, "as": "outline" },
                { "command": "text.add", "params": { "at": { "x": 0, "y": 120 }, "text": "Note", "height": 5 } },
                { "command": "dimension.add", "params": { "type": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 100, "y": 0 }, "at": { "x": 50, "y": -20 } } },
                { "command": "table.add", "params": { "at": { "x": 400, "y": 0 }, "rows": 2, "cols": 2 } },
                { "command": "hatch.add", "params": { "boundary": ["$outline"] } },
                { "command": "block.add", "params": { "name": "Mark", "base": { "x": 0, "y": 0 }, "ids": ["$outline"], "keep": "retain" } },
                { "command": "block.insert", "params": { "block": "block:Mark", "at": { "x": 500, "y": 500 } } },
                { "command": "layout.add", "params": { "name": "Sheet" } },
                { "command": "viewport.add", "params": { "layout": "layout:Sheet", "p1": { "x": 10, "y": 10 }, "p2": { "x": 200, "y": 150 } } },
                { "command": "line.add", "params": { "start": { "x": 100, "y": 0 }, "end": { "x": 100, "y": 50 } } },
                { "command": "line.add", "params": { "start": { "x": 100, "y": 50 }, "end": { "x": 0, "y": 50 } } },
                { "command": "line.add", "params": { "start": { "x": 500, "y": -100 }, "end": { "x": 600, "y": -100 } } },
                { "command": "line.add", "params": { "start": { "x": 550, "y": -150 }, "end": { "x": 550, "y": -50 } } },
                { "command": "line.add", "params": { "start": { "x": 700, "y": -100 }, "end": { "x": 800, "y": -100 } } },
                { "command": "line.add", "params": { "start": { "x": 650, "y": -150 }, "end": { "x": 650, "y": -50 } } },
                { "command": "attribute.define", "params": { "tag": "ROOM", "at": { "x": 900, "y": 0 } } },
            ]),
        )
        .await;
    let mut out = json!({});
    for (n, role) in roles.iter().enumerate() {
        out[*role] = result(&run, n)["id"].clone();
    }
    out
}

/// One call per offered command that it takes, on [`fixture`]'s ids.
fn written_calls(f: &Value) -> Vec<(&'static str, Value)> {
    vec![
        (
            "line.add",
            json!({ "start": { "x": 0, "y": 0 }, "end": { "x": 1, "y": 1 }, "layout": "layout:model", "layer": f["layer"], "color": { "index": 3 }, "linetype": { "byBlock": true }, "lineweight": { "width": 25 }, "ltscale": 2, "opacity": { "amount": 0.5 } }),
        ),
        ("polyline.add", json!({ "vertices": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }, { "x": 1, "y": 1 }], "closed": true, "width": 0.5 })),
        ("polyline.add3d", json!({ "vertices": [{ "x": 0, "y": 0, "z": 0 }, { "x": 1, "y": 0, "z": 1 }], "closed": false })),
        ("circle.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1 })),
        ("arc.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "startAngle": 10, "endAngle": 80 })),
        ("ellipse.add", json!({ "center": { "x": 0, "y": 0 }, "major": { "x": 10, "y": 0 }, "ratio": 0.5, "startAngle": 0, "endAngle": 180 })),
        ("spline.add", json!({ "fit": [{ "x": 0, "y": 0 }, { "x": 5, "y": 5 }, { "x": 10, "y": 0 }], "closed": false })),
        ("point.add", json!({ "at": { "x": 3, "y": 3 } })),
        ("ray.add", json!({ "base": { "x": 0, "y": 0 }, "direction": { "x": 1, "y": 1 } })),
        ("constructionLine.add", json!({ "base": { "x": 0, "y": 0 }, "direction": { "x": 0, "y": 1 } })),
        (
            "text.add",
            json!({ "at": { "x": 0, "y": 0 }, "text": "A", "height": 2, "rotation": 15, "align": "center", "verticalAlign": "middle", "style": "textStyle:Standard" }),
        ),
        (
            "multilineText.add",
            json!({ "at": { "x": 0, "y": 0 }, "text": "A\nB", "height": 2, "width": 30, "attach": "topLeft", "rotation": 0, "style": "textStyle:Standard" }),
        ),
        ("dimension.add", json!({ "type": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 10, "y": 0 }, "at": { "x": 5, "y": -5 }, "rotation": 0 })),
        (
            "dimension.add",
            json!({ "type": "aligned", "p1": { "x": 0, "y": 0 }, "p2": { "x": 10, "y": 10 }, "at": { "x": 0, "y": 10 }, "text": "X", "style": "dimStyle:Standard" }),
        ),
        ("dimension.add", json!({ "type": "radius", "id": f["circle"], "at": { "x": 70, "y": 70 } })),
        ("dimension.add", json!({ "type": "diameter", "id": f["circle"] })),
        ("dimension.add", json!({ "type": "arcLength", "id": f["arc"], "at": { "x": 40, "y": 40 } })),
        (
            "dimension.add",
            json!({ "type": "angular", "vertex": { "x": 0, "y": 0 }, "p1": { "x": 10, "y": 0 }, "p2": { "x": 0, "y": 10 }, "at": { "x": 5, "y": 5 } }),
        ),
        ("dimension.add", json!({ "type": "ordinate", "feature": { "x": 10, "y": 10 }, "leader": { "x": 20, "y": 30 }, "axis": "x" })),
        ("leader.add", json!({ "points": [{ "x": 0, "y": 0 }, { "x": 10, "y": 10 }], "text": "L" })),
        ("multileader.add", json!({ "points": [{ "x": 0, "y": 0 }, { "x": 10, "y": 10 }], "text": "M" })),
        ("hatch.add", json!({ "boundary": [f["circle"]], "pattern": "SOLID", "patternScale": 1, "patternAngle": 0 })),
        ("block.insert", json!({ "block": "block:Mark", "at": { "x": 0, "y": 0 }, "scale": { "x": 2, "y": 2 }, "rotation": 30, "attribs": {} })),
        ("attribute.define", json!({ "tag": "T", "at": { "x": 0, "y": 0 }, "prompt": "P", "default": "D", "height": 2, "invisible": false })),
        (
            "table.add",
            json!({ "at": { "x": 0, "y": 0 }, "rows": 1, "cols": 2, "rowHeight": 10, "colWidth": 20, "textHeight": 2, "cells": [["a", "b"]], "title": "T", "header": ["h1", "h2"] }),
        ),
        ("wipeout.add", json!({ "vertices": [{ "x": 0, "y": 0 }, { "x": 5, "y": 0 }, { "x": 5, "y": 5 }] })),
        (
            "object.fillet",
            json!({ "id1": f["t1"], "p1": { "x": 580, "y": -100 }, "id2": f["t2"], "p2": { "x": 550, "y": -60 }, "radius": 5, "trim": true }),
        ),
        (
            "object.chamfer",
            json!({ "id1": f["t3"], "p1": { "x": 700, "y": -100 }, "id2": f["t2"], "p2": { "x": 550, "y": -70 }, "d1": 2, "d2": 3, "trim": false }),
        ),
        ("object.extend", json!({ "id": f["t3"], "pick": { "x": 705, "y": -100 }, "edges": [f["t2"]], "edgeMode": "extend" })),
        ("object.trim", json!({ "id": f["t3"], "pick": { "x": 700, "y": -100 }, "edges": [f["t4"]], "edgeMode": "none" })),
        ("object.join", json!({ "ids": [f["line2"], f["line3"]] })),
        (
            "object.set",
            json!({ "ids": [f["line"]], "layer": f["layer"], "color": { "byLayer": true }, "linetype": { "byLayer": true }, "lineweight": { "default": true }, "ltscale": 1, "opacity": { "byLayer": true }, "hidden": false, "start": { "x": 0, "y": 1 }, "end": { "x": 100, "y": 1 } }),
        ),
        ("object.set", json!({ "ids": [f["arc"]], "center": { "x": 1, "y": 1 }, "radius": 31, "startAngle": 5, "endAngle": 95 })),
        (
            "object.set",
            json!({ "ids": [f["text"]], "at": { "x": 0, "y": 121 }, "text": "Changed", "height": 6, "rotation": 5, "widthFactor": 0.9, "style": "textStyle:Standard" }),
        ),
        ("object.set", json!({ "ids": [f["polyline"]], "closed": false, "width": 1 })),
        ("object.set", json!({ "ids": [f["hatch"]], "pattern": "ANSI37", "patternScale": 2, "patternAngle": 45 })),
        ("object.set", json!({ "ids": [f["dimension"]], "textOverride": "", "style": "dimStyle:Standard" })),
        ("object.set", json!({ "ids": [f["attdef"]], "invisible": true, "hidden": false })),
        ("table.set", json!({ "id": f["table"], "row": 0, "col": 0, "text": "x" })),
        ("table.insertRow", json!({ "id": f["table"], "row": 0, "height": 8 })),
        ("table.insertColumn", json!({ "id": f["table"], "col": 0, "width": 8 })),
        ("table.merge", json!({ "id": f["table"], "row": 0, "col": 0, "rows": 1, "cols": 2 })),
        ("table.unmerge", json!({ "id": f["table"], "row": 0, "col": 0 })),
        ("table.deleteRow", json!({ "id": f["table"], "row": 0 })),
        ("table.deleteColumn", json!({ "id": f["table"], "col": 0 })),
        ("attribute.edit", json!({ "id": f["insert"], "values": {} })),
        ("object.move", json!({ "ids": [f["line"]], "delta": { "x": 1, "y": 0 } })),
        ("object.rotate", json!({ "ids": [f["line"]], "base": { "x": 0, "y": 0 }, "angle": 10 })),
        ("object.scale", json!({ "ids": [f["line"]], "base": { "x": 0, "y": 0 }, "factor": 2 })),
        ("object.mirror", json!({ "ids": [f["line"]], "p1": { "x": 0, "y": 0 }, "p2": { "x": 0, "y": 1 }, "erase": false })),
        ("edit.duplicate", json!({ "ids": [f["circle"]], "delta": { "x": 100, "y": 0 } })),
        ("object.offset", json!({ "id": f["circle"], "distance": 2, "side": { "x": 0, "y": 0 } })),
        ("object.break", json!({ "id": f["polyline"], "p1": { "x": 250, "y": 0 }, "p2": { "x": 260, "y": 0 } })),
        ("object.explode", json!({ "ids": [f["insert"]] })),
        ("object.array", json!({ "ids": [f["circle"]], "kind": "rectangular", "rows": 2, "cols": 2, "rowSpacing": 30, "colSpacing": 30 })),
        ("object.array", json!({ "ids": [f["circle"]], "kind": "polar", "center": { "x": 0, "y": 0 }, "count": 3, "angle": 360, "rotate": true })),
        ("object.changeSpace", json!({ "ids": [f["circle"]], "layout": f["layout"] })),
        ("arrange.bringToFront", json!({ "ids": [f["line"]] })),
        ("arrange.sendToBack", json!({ "ids": [f["line"]] })),
        ("arrange.group", json!({ "ids": [f["line"], f["arc"]], "name": "Pair" })),
        ("edit.delete", json!({ "ids": [f["text"]] })),
        (
            "layer.add",
            json!({ "name": "New", "color": { "index": 2 }, "linetype": "linetype:Continuous", "lineweight": { "width": 30 }, "on": true, "frozen": false, "locked": false, "plot": true, "description": "d" }),
        ),
        (
            "layer.set",
            json!({ "id": f["layer"], "name": "Walls2", "color": { "rgb": "#102030" }, "linetype": "linetype:Continuous", "lineweight": { "default": true }, "opacity": 0.5, "on": true, "frozen": false, "locked": false, "plot": true, "description": "x" }),
        ),
        ("linetype.add", json!({ "name": "DASHED" })),
        ("textStyle.add", json!({ "name": "Notes", "fontFamily": "romans.shx", "height": 0, "widthFactor": 0.8, "oblique": 10 })),
        ("textStyle.set", json!({ "id": "textStyle:Notes", "name": "Notes2", "fontFamily": "txt", "height": 0, "widthFactor": 1, "oblique": 0 })),
        (
            "dimensionStyle.add",
            json!({ "name": "Plans", "from": "dimStyle:Standard", "textHeight": 3, "arrowSize": 2, "decimals": 1, "scale": 50, "textStyle": "textStyle:Standard" }),
        ),
        (
            "dimensionStyle.set",
            json!({ "id": "dimStyle:Plans", "name": "Plans2", "textHeight": 2.5, "arrowSize": 2, "decimals": 2, "scale": 1, "textStyle": "textStyle:Standard" }),
        ),
        ("block.add", json!({ "name": "Ring", "base": { "x": 0, "y": 0 }, "ids": [f["circle"]], "keep": "convert" })),
        ("layout.add", json!({ "name": "Sheet2" })),
        ("layout.rename", json!({ "id": f["layout"], "name": "Sheet A" })),
        ("layout.duplicate", json!({ "id": f["layout"], "name": "Sheet B" })),
        (
            "plot.pageSetup",
            json!({ "layout": f["layout"], "paper": "A3", "width": 420, "height": 297, "landscape": true, "margins": { "left": 10, "top": 10, "right": 10, "bottom": 10 }, "scale": 1, "scaleToFit": false, "plotStyleTable": "monochrome.ctb", "lineweights": true }),
        ),
        ("viewport.add", json!({ "layout": f["layout"], "p1": { "x": 210, "y": 10 }, "p2": { "x": 300, "y": 100 } })),
        (
            "viewport.set",
            json!({ "id": f["viewport"], "viewCenter": { "x": 50, "y": 50 }, "viewHeight": 100, "locked": false, "frozenLayers": [f["layer"]] }),
        ),
        ("viewport.set", json!({ "id": f["viewport"], "scale": 0.5, "frozenLayers": [] })),
        (
            "file.setUnits",
            json!({ "lengthFormat": "decimal", "lengthPrecision": 2, "angleFormat": "decimalDegrees", "anglePrecision": 0, "insertUnits": "millimeters" }),
        ),
        ("file.setLimits", json!({ "min": { "x": 0, "y": 0 }, "max": { "x": 420, "y": 297 } })),
        ("file.properties", json!({ "set": { "linetypeScale": 2, "dimensionScale": 1, "pointMode": 3, "pointSize": 1 } })),
        ("file.audit", json!({ "fix": true })),
        (
            "object.query",
            json!({ "layout": "layout:model", "kind": "line", "layer": "layer:0", "window": [{ "x": -10, "y": -10 }, { "x": 500, "y": 500 }], "limit": 5, "offset": 0 }),
        ),
        ("object.measure", json!({ "distance": [f["line"], { "x": 0, "y": 50 }] })),
        ("object.measure", json!({ "extents": [f["line"]] })),
        ("object.measure", json!({ "intersections": [f["line"], f["arc"]] })),
        ("layer.merge", json!({ "ids": ["layer:Walls"], "into": "layer:0" })),
        ("arrange.ungroup", json!({ "ids": ["group:Pair"] })),
        ("dimensionStyle.delete", json!({ "id": "dimStyle:Plans" })),
        ("textStyle.delete", json!({ "id": "textStyle:Notes" })),
        ("layer.delete", json!({ "id": "layer:New" })),
        ("layout.delete", json!({ "id": "layout:Sheet2" })),
        ("file.purge", json!({ "kind": "all" })),
    ]
}

/// The members the published parameters list.
fn members(params: &Value) -> BTreeSet<String> {
    params["properties"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_command_offered_lists_exactly_the_members_it_takes() {
    let w = Workspace::new();
    w.new_drawing("Forms.dxf").await;
    for kept in kition_cad_kit::engine::agent::catalog::kept() {
        let listed = w.ok("cad_commands", json!({ "path": "Forms.dxf", "query": kept.id })).await;
        let command = listed["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == kept.id)
            .unwrap_or_else(|| panic!("{} is not listed: {listed}", kept.id))
            .clone();
        let mine: BTreeSet<String> = kept.schema.as_object().unwrap().keys().cloned().collect();
        assert_eq!(members(&command["params"]), mine, "{}", kept.id);
        // A member it does not list is refused, naming it.
        let error = w.refused("cad_run", json!({ "path": "Forms.dxf", "steps": [{ "command": kept.id, "params": { "unlisted": 1 } }] })).await;
        assert!(message(&error).contains("unlisted"), "{}: {error}", kept.id);
    }
    // Each listed member is taken: every call below succeeds, one run each, on a drawing that has
    // what they act on.
    let mut written: BTreeSet<(String, String)> = BTreeSet::new();
    let f = fixture(&w, "Calls.dxf").await;
    for (command, params) in written_calls(&f) {
        let answer = w.call("cad_run", &json!({ "path": "Calls.dxf", "steps": [{ "command": command, "params": params }] })).await;
        assert!(answer.is_ok(), "{command} {params}: {:?}", answer.err().map(|e| e.structured()));
        for key in params.as_object().unwrap().keys() {
            written.insert((command.to_owned(), key.clone()));
        }
    }
    let look = ["layout", "layer", "color", "linetype", "lineweight", "ltscale", "opacity"];
    for kept in kition_cad_kit::engine::agent::catalog::kept() {
        for key in kept.schema.as_object().unwrap().keys() {
            // A create's look is the same block in every create; line.add writes all of it.
            let shared = kept.description.contains("Answers {id}.") && look.contains(&key.as_str());
            assert!(
                written.contains(&(kept.id.to_owned(), key.clone())) || shared && written.contains(&("line.add".to_owned(), key.clone())),
                "{}#{key} is never written",
                kept.id
            );
        }
    }
    w.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_spelling_of_a_value_is_refused_naming_the_one_form() {
    let w = Workspace::new();
    let f = fixture(&w, "Spell.dxf").await;
    let line = f["line"].as_str().unwrap().to_owned();
    let handle = line.trim_start_matches("entity:").to_owned();
    let cases = [
        ("circle.add", json!({ "center": [0, 0], "radius": 1 }), "{x, y}"),
        // The type's refusal quotes the parameter's form and its example (as the message's JSON escapes it).
        ("circle.add", json!({ "center": [0, 0], "radius": 1 }), r#"its centre: {x, y} (z left out or 0)), for example {\"x\":10,\"y\":20}"#),
        ("circle.add", json!({ "center": "0,0", "radius": 1 }), "{x, y}"),
        ("circle.add", json!({ "center": { "x": 0, "y": 0, "z": 5 }, "radius": 1 }), "z is 0 or left out"),
        ("circle.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "color": "red" }), "kdm.Color"),
        ("circle.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "layer": "Walls" }), "layer:"),
        ("circle.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "lineweight": { "kind": "byLayer" } }), "byLayer"),
        ("circle.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "linetype": "ByLayer" }), "linetype:"),
        ("circle.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "layout": "Model" }), "layout:model"),
        ("object.move", json!({ "ids": [handle], "delta": { "x": 1, "y": 0 } }), "entity:"),
        ("object.move", json!({ "ids": [u64::from_str_radix(&handle, 16).unwrap()], "delta": { "x": 1, "y": 0 } }), "entity:"),
        ("object.move", json!({ "ids": [line], "from": { "x": 0, "y": 0 }, "to": { "x": 1, "y": 0 } }), "from"),
        ("object.move", json!({ "ids": [line], "delta": [1, 0] }), "{x, y}"),
        ("object.move", json!({ "ids": [line], "delta": { "dx": 1, "dy": 0 } }), "{x, y}"),
        ("arc.add", json!({ "center": { "x": 0, "y": 0 }, "radius": 1, "start": 0, "end": 90 }), "start"),
        ("layer.set", json!({ "name": "Walls", "color": { "index": 1 } }), "id"),
        ("plot.pageSetup", json!({ "layout": f["layout"], "margins": [10, 10, 10, 10] }), "{left, top, right, bottom}"),
        ("file.setUnits", json!({ "lunits": 2 }), "lunits"),
        (
            "dimension.add",
            json!({ "type": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 1, "y": 0 }, "at": { "x": 0, "y": 1 }, "vertex": { "x": 0, "y": 0 } }),
            "rotation?}",
        ),
    ];
    let before = w.read("Spell.dxf");
    for (command, params, says) in cases {
        let error = w.refused("cad_run", json!({ "path": "Spell.dxf", "steps": [{ "command": command, "params": params }] })).await;
        assert!(message(&error).contains(says), "{command} {params}: {error}");
    }
    // A step's `on` and a run's `target` name nothing: the command's own `ids` do.
    let error = w.refused("cad_run", json!({ "path": "Spell.dxf", "steps": [{ "command": "edit.delete", "on": [line] }] })).await;
    assert!(message(&error).contains("on"), "{error}");
    let error = w.refused("cad_run", json!({ "path": "Spell.dxf", "target": { "layout": "Sheet" }, "steps": [{ "command": "object.query" }] })).await;
    assert!(message(&error).contains("target"), "{error}");
    // A preview's window is two corners, as object.query's: four numbers are refused naming that form.
    let error = w.refused("cad_inspect", json!({ "path": "Spell.dxf", "preview": true, "target": { "window": [0, 0, 100, 50] } })).await;
    assert!(message(&error).contains("{x, y}"), "{error}");
    let drawn = w
        .ok("cad_inspect", json!({ "path": "Spell.dxf", "preview": true, "target": { "window": [{ "x": 0, "y": 0 }, { "x": 100, "y": 50 }] } }))
        .await;
    assert_eq!(drawn["preview"]["window"][1]["y"], json!(50.0), "{drawn}");
    assert_eq!(w.read("Spell.dxf"), before, "a refused call changes nothing");
    w.stop().await;
}

/// object.set takes, of each entity in `ids`, only the members its kind has (besides the look every
/// kind has): any other is refused, naming the member, the entity and its kind, what that kind
/// takes, and an example to copy, which runs as written. Nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_an_entitys_kind_lacks_is_refused_naming_what_the_kind_takes() {
    let w = Workspace::new();
    let f = fixture(&w, "Kinds.dxf").await;
    let cases = [
        (json!({ "ids": [f["line"]], "text": "x" }), "line", "start, end"),
        (json!({ "ids": [f["circle"]], "start": { "x": 0, "y": 0 } }), "circle", "center, radius"),
        (json!({ "ids": [f["hatch"]], "text": "x" }), "hatch", "pattern, patternScale, patternAngle"),
        (json!({ "ids": [f["text"]], "radius": 3 }), "text", "at, text, height, rotation, widthFactor, style"),
        (json!({ "ids": [f["polyline"]], "invisible": true }), "lwPolyline", "closed, width"),
        (json!({ "ids": [f["table"]], "at": { "x": 0, "y": 0 } }), "table", "only the look"),
        (json!({ "ids": [f["circle"], f["line"]], "radius": 3 }), "line", "start, end"),
    ];
    for (params, kind, takes) in cases {
        let before = w.read("Kinds.dxf");
        let error = w.refused("cad_run", json!({ "path": "Kinds.dxf", "steps": [{ "command": "object.set", "params": params }] })).await;
        assert_eq!(w.read("Kinds.dxf"), before, "{params}: a refused call changes nothing");
        let said = error["error"]["message"].as_str().unwrap_or_else(|| panic!("no message: {error}")).to_owned();
        let member = params.as_object().unwrap().keys().find(|k| *k != "ids").unwrap().clone();
        assert!(said.contains(&format!("`{member}` does not apply")), "{params}: {said}");
        assert!(said.contains(&format!("a `{kind}`")) && said.contains(takes), "{params}: {said}");
        assert!(said.contains("layer, color, linetype, lineweight, ltscale, opacity, hidden"), "the look is named: {said}");
        // The example is copyable: it runs as written.
        let example = said.split("for example ").nth(1).unwrap_or_else(|| panic!("no example: {said}"));
        let (example, _) = json_prefix(example);
        assert!(example["ids"].is_array(), "{said}");
        let ran = w.call("cad_run", &json!({ "path": "Kinds.dxf", "steps": [{ "command": "object.set", "params": example }] })).await;
        assert!(ran.is_ok(), "{example}: {:?}", ran.err().map(|e| e.structured()));
    }
    w.stop().await;
}

/// An attribute definition's flag "not drawn in references" reads and writes as `invisible`, and
/// its visibility as `hidden`, as every entity's: each is read as written and written as read, and
/// changing one leaves the other.
#[tokio::test(flavor = "multi_thread")]
async fn an_attribute_definitions_flag_and_its_visibility_have_one_name_each() {
    let w = Workspace::new();
    w.new_drawing("Flags.dxf").await;
    let run = w
        .run(
            "Flags.dxf",
            json!([
                { "command": "attribute.define", "params": { "tag": "ROOM", "at": { "x": 0, "y": 0 }, "invisible": true }, "as": "room" },
                { "command": "object.set", "params": { "ids": ["$room"], "hidden": true } },
                { "command": "object.query", "params": { "kind": "attDef" } },
            ]),
        )
        .await;
    let read = result(&run, 2)["entities"][0].clone();
    assert_eq!((read["invisible"].clone(), read["hidden"].clone()), (json!(true), json!(true)), "{read}");
    let id = read["id"].clone();
    let run = w
        .run(
            "Flags.dxf",
            json!([
                { "command": "object.set", "params": { "ids": [id], "invisible": false } },
                { "command": "object.query", "params": { "kind": "attDef" } },
            ]),
        )
        .await;
    let read = result(&run, 1)["entities"][0].clone();
    assert_eq!((read["invisible"].clone(), read["hidden"].clone()), (json!(false), json!(true)), "the flag changed, not the visibility: {read}");
    let run = w
        .run(
            "Flags.dxf",
            json!([
                { "command": "object.set", "params": { "ids": [id], "hidden": false } },
                { "command": "object.query", "params": { "kind": "attDef" } },
            ]),
        )
        .await;
    let read = result(&run, 1)["entities"][0].clone();
    assert_eq!((read["invisible"].clone(), read["hidden"].clone()), (json!(false), json!(false)), "the visibility changed, not the flag: {read}");
    w.stop().await;
}

// ---- closed commands ----

#[tokio::test(flavor = "multi_thread")]
async fn each_command_kept_for_a_person_is_refused_naming_the_kept_way() {
    let w = Workspace::new();
    w.new_drawing("Closed.dxf").await;
    let mut listed = String::new();
    let mut cursor: Option<Value> = None;
    loop {
        let mut input = json!({ "path": "Closed.dxf", "limit": 100 });
        if let Some(c) = &cursor {
            input["cursor"] = c.clone();
        }
        let page = w.ok("cad_commands", input).await;
        listed.push_str(&page.to_string());
        match page.get("next").filter(|n| !n.is_null()) {
            Some(next) => cursor = Some(next.clone()),
            None => break,
        }
    }
    let before = w.read("Closed.dxf");
    for (command, instead) in closed() {
        let error = w.refused("cad_run", json!({ "path": "Closed.dxf", "steps": [{ "command": command, "params": {} }] })).await;
        let text = error["error"]["message"].as_str().unwrap_or_default().to_owned();
        assert!(text.contains(&instead), "{command}: {error}");
        assert!(!listed.contains(&format!("\"{command}\"")), "{command} is listed to an agent");
    }
    assert_eq!(w.read("Closed.dxf"), before);
    w.stop().await;
}

/// The kit's own gate is an allow-list: every command the kit has is offered, passed through
/// (undo, redo, comments, the reads the tools make) or kept for a person; a new engine command is
/// a person's until it is given to agents.
#[test]
fn every_command_is_offered_passed_through_or_kept_for_a_person() {
    let editor_only: BTreeSet<String> = closed().into_iter().map(|(k, _)| k).collect();
    let offered = offered();
    let passed: BTreeSet<String> = kition_cad_kit::engine::agent::catalog::PASSTHROUGH.iter().map(|id| (*id).to_owned()).collect();
    let doc = CadDocument::create("All.dxf", 420, 297).unwrap();
    let mut all: BTreeSet<String> = doc.commands().into_iter().map(|c| c.id).collect();
    all.extend(kition_cad_kit::engine::command_specs().iter().map(|s| s.id.to_owned()));
    let mut nowhere = Vec::new();
    for id in &all {
        let places = [offered.contains(id), passed.contains(id), editor_only.contains(id)];
        assert!(places.iter().filter(|p| **p).count() <= 1, "{id}: offered {}, passed through {}, a person's {}", places[0], places[1], places[2]);
        if !places.iter().any(|p| *p) {
            nowhere.push(id.clone());
        }
    }
    assert!(nowhere.is_empty(), "neither offered, passed through nor kept for a person: {nowhere:?}");
    for id in &editor_only {
        assert!(all.contains(id), "{id} is kept for a person but the kit has no such command");
    }
}

// ---- read and write in one name ----

#[tokio::test(flavor = "multi_thread")]
async fn each_entity_read_written_back_reads_the_same() {
    let w = Workspace::new();
    fixture(&w, "Same.dxf").await;
    let writable: &[(&str, &[&str])] = &[
        ("line", &["start", "end"]),
        ("circle", &["center", "radius"]),
        ("arc", &["center", "radius", "startAngle", "endAngle"]),
        ("text", &["at", "text", "height", "rotation", "widthFactor", "style"]),
        ("lwPolyline", &["closed", "width"]),
        ("hatch", &["pattern", "patternScale", "patternAngle"]),
        ("dimension", &["style"]),
    ];
    let look = ["layer", "color", "linetype", "lineweight", "ltscale", "opacity", "hidden"];
    let before = entities(&w, "Same.dxf").await;
    let mut steps = Vec::new();
    let mut seen = BTreeSet::new();
    for e in &before {
        let Some((_, own)) = writable.iter().find(|(kind, _)| e["kind"] == *kind) else { continue };
        if !seen.insert(e["kind"].to_string()) {
            continue;
        }
        let mut params = json!({ "ids": [e["id"]] });
        for key in look.iter().chain(own.iter()) {
            assert!(e.get(*key).is_some(), "{} reads no `{key}`: {e}", e["kind"]);
            params[*key] = e[*key].clone();
        }
        steps.push(json!({ "command": "object.set", "params": params }));
    }
    assert_eq!(steps.len(), writable.len(), "the fixture has one of each kind");
    w.run("Same.dxf", Value::Array(steps)).await;
    let after = entities(&w, "Same.dxf").await;
    assert_eq!(before, after);
    w.stop().await;
}

/// A comment's anchor names entities by their typed ids and a space by its layout id; comment.list
/// reads it back in the same form, so the anchor read is the anchor written. Any other form is
/// refused naming the one.
#[tokio::test(flavor = "multi_thread")]
async fn a_comment_anchor_is_written_and_read_by_typed_ids() {
    let w = Workspace::new();
    let f = fixture(&w, "Notes.kcad").await;
    let on_entity = json!({ "ids": [f["line"]], "label": "Wall" });
    let in_space = json!({ "page": f["layout"], "point": { "x": 20, "y": 30 } });
    let run = w
        .run(
            "Notes.kcad",
            json!([
                { "command": "comment.add", "params": { "anchor": on_entity, "body": "Thicker?" } },
                { "command": "comment.add", "params": { "anchor": in_space, "body": "Title block here" } },
                { "command": "comment.list", "params": { "space": f["layout"] } },
            ]),
        )
        .await;
    let threads = result(&run, 2)["threads"].as_array().cloned().unwrap();
    assert_eq!(threads.len(), 1, "only the thread in the layout: {threads:?}");
    assert_eq!(threads[0]["anchor"], in_space);
    assert_eq!(threads[0]["space"], f["layout"]);
    let all = w.run("Notes.kcad", json!([{ "command": "comment.list", "params": {} }])).await;
    let threads = result(&all, 0)["threads"].as_array().cloned().unwrap();
    let mine = threads.iter().find(|t| t["comments"][0]["body"] == "Thicker?").unwrap();
    // The anchor on entities reads with the space they are in, as the anchor in a space names it.
    let mut read = on_entity.clone();
    read["page"] = json!("layout:model");
    assert_eq!(mine["anchor"], read);
    assert_eq!(mine["space"], json!("layout:model"));
    // Written as read, an anchor reads the same.
    let again = w
        .run(
            "Notes.kcad",
            json!([
                { "command": "comment.add", "params": { "anchor": mine["anchor"], "body": "Again" } },
                { "command": "comment.list", "params": {} },
            ]),
        )
        .await;
    let threads = result(&again, 1)["threads"].as_array().cloned().unwrap();
    let copy = threads.iter().find(|t| t["comments"][0]["body"] == "Again").unwrap();
    assert_eq!(copy["anchor"], mine["anchor"]);
    let before = w.read("Notes.kcad");
    let handle = f["line"].as_str().unwrap().trim_start_matches("entity:").to_owned();
    for (anchor, says) in [
        (json!({ "ids": [handle] }), "entity:"),
        (json!({ "page": "Model", "point": { "x": 0, "y": 0 } }), "layout:model"),
        (json!({ "page": "layout:model", "point": [0, 0] }), "`anchor.point`"),
        (json!({ "space": "layout:model" }), "anchor.space"),
    ] {
        let error = w
            .refused("cad_run", json!({ "path": "Notes.kcad", "steps": [{ "command": "comment.add", "params": { "anchor": anchor, "body": "x" } }] }))
            .await;
        assert!(message(&error).contains(says), "{anchor}: {error}");
    }
    assert_eq!(w.read("Notes.kcad"), before, "a refused call changes nothing");
    w.stop().await;
}

/// The comment commands are kition-sdk's shared ones: comment.add answers the thread's
/// `{id: "thread:…"}`, comment.reply the comment's `{id: "comment:…"}`; an agent's comment carries
/// the agent's own name (`name`, kit.json `command.agentLabel`); comment.edit takes the comment's
/// id alone (`{id, body}`) and a second id (`comment`) is refused; resolving answers `{}`.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_comment_carries_its_name_and_follows_the_shared_contract() {
    let w = Workspace::new();
    let f = fixture(&w, "Shared.kcad").await;
    let run = w
        .run(
            "Shared.kcad",
            json!([
                { "command": "comment.add", "params": { "anchor": { "ids": [f["line"]] }, "body": "Thicker?" }, "as": "t" },
                { "command": "comment.reply", "params": { "id": "$t", "body": "Yes, 200." } },
            ]),
        )
        .await;
    let (added, replied) = (result(&run, 0), result(&run, 1));
    assert_eq!(added.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["id".to_owned()]), "{added}");
    assert_eq!(replied.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["id".to_owned()]), "{replied}");
    let thread = added["id"].as_str().unwrap().to_owned();
    let reply = replied["id"].as_str().unwrap().to_owned();
    assert!(thread.starts_with("thread:") && reply.starts_with("comment:"), "{thread} {reply}");
    let listed = result(&w.run("Shared.kcad", json!([{ "command": "comment.list", "params": {} }])).await, 0);
    let comments = listed["threads"][0]["comments"].as_array().cloned().unwrap();
    assert_eq!(listed["threads"][0]["id"], json!(thread));
    assert_eq!(comments[1]["id"], json!(reply));
    assert!(comments.iter().all(|c| c["name"] == json!(AGENT)), "an agent's comments carry its name: {comments:?}");
    let run = w
        .run(
            "Shared.kcad",
            json!([
                { "command": "comment.edit", "params": { "id": reply, "body": "Yes, 250." } },
                { "command": "comment.resolve", "params": { "id": thread } },
                { "command": "comment.list", "params": {} },
            ]),
        )
        .await;
    assert_eq!((result(&run, 0), result(&run, 1)), (json!({}), json!({})));
    let listed = result(&run, 2);
    assert_eq!(listed["threads"][0]["comments"][1]["body"], "Yes, 250.");
    assert_eq!(listed["threads"][0]["resolved"], true);
    let before = w.read("Shared.kcad");
    let error = w
        .refused(
            "cad_run",
            json!({ "path": "Shared.kcad", "steps": [{ "command": "comment.edit", "params": { "id": thread, "comment": reply, "body": "x" } }] }),
        )
        .await;
    assert!(message(&error).contains("comment"), "{error}");
    assert_eq!(w.read("Shared.kcad"), before, "a refused call changes nothing");
    w.stop().await;
}

/// The members object.set writes, by the kind object.query reads (besides the look every kind has).
const SET_BY_KIND: &[(&str, &[&str])] = &[
    ("line", &["start", "end"]),
    ("circle", &["center", "radius"]),
    ("arc", &["center", "radius", "startAngle", "endAngle"]),
    ("ellipse", &["center"]),
    ("text", &["at", "text", "height", "rotation", "widthFactor", "style"]),
    ("mText", &["at", "text", "height", "rotation", "width", "style"]),
    ("attDef", &["at", "text", "height", "rotation", "widthFactor", "style", "invisible"]),
    ("insert", &["at", "rotation"]),
    ("point", &["at"]),
    ("lwPolyline", &["closed", "width"]),
    ("hatch", &["pattern", "patternScale", "patternAngle"]),
    ("dimension", &["style", "textOverride"]),
];

/// Everything an agent reads of the drawing: its records (cad_inspect), every entity of every
/// space (object.query), its settings, units and limits (file.properties), with no revision.
async fn everything(w: &Workspace, path: &str) -> Value {
    let mut records = w.ok("cad_inspect", json!({ "path": path })).await["details"].clone();
    let spaces: Vec<Value> = records["layouts"].as_array().unwrap().iter().map(|l| l["id"].clone()).collect();
    if let Some(o) = records.as_object_mut() {
        o.remove("entities");
    }
    let mut entities: Vec<Value> = Vec::new();
    for id in &spaces {
        entities.push(json!(every_page(w, path, json!({ "layout": id })).await));
    }
    let run = w.run(path, json!([{ "command": "file.properties", "params": {} }])).await;
    let mut drawing = result(&run, 0);
    if let Some(o) = drawing.as_object_mut() {
        o.remove("facts");
    }
    json!({ "records": records, "entities": entities, "drawing": drawing })
}

/// [`fixture`] with one entity of every other kind object.set writes and the records and settings
/// an agent writes, each set away from its default.
async fn every_kind(w: &Workspace, path: &str) -> Value {
    let f = fixture(w, path).await;
    w.run(
        path,
        json!([
            { "command": "multilineText.add", "params": { "at": { "x": 0, "y": 200 }, "text": "One\nTwo", "height": 3, "width": 40, "rotation": 10 } },
            { "command": "attribute.define", "params": { "tag": "ROOM", "at": { "x": 0, "y": 220 }, "prompt": "Room", "default": "Hall", "height": 2.5 } },
            { "command": "point.add", "params": { "at": { "x": 5, "y": 230 } } },
            { "command": "ellipse.add", "params": { "center": { "x": 60, "y": 230 }, "major": { "x": 10, "y": 0 }, "ratio": 0.5 } },
            { "command": "text.add", "params": { "at": { "x": 0, "y": 250 }, "text": "Centred", "height": 4, "align": "center", "verticalAlign": "middle", "rotation": 30 } },
            { "command": "spline.add", "params": { "fit": [{ "x": 0, "y": 300 }, { "x": 10, "y": 310 }, { "x": 20, "y": 300 }] } },
            { "command": "leader.add", "params": { "points": [{ "x": 0, "y": 320 }, { "x": 10, "y": 330 }], "text": "L" } },
            { "command": "polyline.add3d", "params": { "vertices": [{ "x": 0, "y": 340, "z": 0 }, { "x": 10, "y": 340, "z": 5 }] } },
            { "command": "ray.add", "params": { "base": { "x": 0, "y": 360 }, "direction": { "x": 1, "y": 1 } } },
            { "command": "textStyle.add", "params": { "name": "Notes", "fontFamily": "romans.shx", "height": 2, "widthFactor": 0.8, "oblique": 10 } },
            { "command": "dimensionStyle.add", "params": { "name": "Plans", "textHeight": 3, "arrowSize": 2, "decimals": 1, "scale": 50, "textStyle": "textStyle:Notes" } },
            { "command": "layer.set", "params": { "id": f["layer"], "color": { "rgb": "#102030" }, "lineweight": { "width": 30 }, "opacity": 0.5, "plot": false, "description": "outer" } },
            { "command": "plot.pageSetup", "params": { "layout": f["layout"], "paper": "A3", "landscape": true, "margins": { "left": 5, "top": 6, "right": 7, "bottom": 8 } } },
            { "command": "viewport.set", "params": { "id": f["viewport"], "frozenLayers": [f["layer"]], "viewCenter": { "x": 40, "y": 40 } } },
            { "command": "file.setUnits", "params": { "lengthFormat": "architectural", "lengthPrecision": 3, "insertUnits": "meters" } },
            { "command": "file.properties", "params": { "set": { "pointMode": 3, "pointSize": 2 } } },
            { "command": "object.set", "params": { "ids": [f["dimension"]], "textOverride": "<> typ." } },
        ]),
    )
    .await;
    f
}

/// Each entity of `entities` (object.query's, by space) written back with every member as read:
/// object.set with its look and the members of its kind, a table's cells (table.set) and a
/// viewport's view (viewport.set). The drawing has every kind object.set writes, a table and a
/// viewport.
fn written_back(entities: &Value) -> Vec<Value> {
    let look = ["layer", "color", "linetype", "lineweight", "ltscale", "opacity", "hidden"];
    let mut steps: Vec<Value> = Vec::new();
    let mut kinds = BTreeSet::new();
    for space in entities.as_array().unwrap() {
        for e in space.as_array().unwrap() {
            let kind = e["kind"].as_str().unwrap().to_owned();
            let own: &[&str] = SET_BY_KIND.iter().find(|(k, _)| *k == kind).map_or(&[], |(_, m)| *m);
            let mut params = json!({ "ids": [e["id"]] });
            for key in look.iter().chain(own.iter()) {
                assert!(e.get(*key).is_some(), "{kind} reads no `{key}` that object.set writes: {e}");
                params[*key] = e[*key].clone();
            }
            steps.push(json!({ "command": "object.set", "params": params }));
            match kind.as_str() {
                "table" => {
                    for (row, cells) in e["cells"].as_array().unwrap().iter().enumerate() {
                        for (col, cell) in cells.as_array().unwrap().iter().enumerate() {
                            let text = cell["text"].clone();
                            steps.push(json!({ "command": "table.set", "params": { "id": e["id"], "row": row, "col": col, "text": text } }));
                        }
                    }
                }
                "viewport" => {
                    let mut params = json!({ "id": e["id"] });
                    for key in ["scale", "viewCenter", "viewHeight", "locked", "frozenLayers"] {
                        assert!(e.get(key).is_some(), "a viewport reads no `{key}` that viewport.set writes: {e}");
                        params[key] = e[key].clone();
                    }
                    steps.push(json!({ "command": "viewport.set", "params": params }));
                }
                _ => {}
            }
            kinds.insert(kind);
        }
    }
    for kind in SET_BY_KIND.iter().map(|(k, _)| *k).chain(["table", "viewport"]) {
        assert!(kinds.contains(kind), "the drawing has a {kind}: {kinds:?}");
    }
    steps
}

/// Read equals write for every type an agent writes: each entity kind (object.set), a table's
/// cells (table.set), a viewport (viewport.set), a layer, text style and dimension style (their
/// `.set`), a layout's name and page (layout.rename, plot.pageSetup), and the drawing's settings,
/// units and limits (file.properties, file.setUnits, file.setLimits). Each is read, written back
/// with every member as read, and everything reads the same after.
#[tokio::test(flavor = "multi_thread")]
async fn every_type_an_agent_writes_reads_back_in_the_names_it_is_written() {
    let w = Workspace::new();
    every_kind(&w, "Every.dxf").await;
    let before = everything(&w, "Every.dxf").await;
    let mut steps = written_back(&before["entities"]);
    let records = &before["records"];
    let copy = |from: &Value, keys: &[&str], id_key: &str| {
        let mut params = json!({ id_key: from["id"] });
        for key in keys {
            assert!(from.get(*key).is_some(), "{} reads no `{key}`: {from}", from["id"]);
            params[*key] = from[*key].clone();
        }
        params
    };
    for layer in records["layers"].as_array().unwrap() {
        let keys = ["name", "color", "linetype", "lineweight", "opacity", "on", "frozen", "locked", "plot", "description"];
        steps.push(json!({ "command": "layer.set", "params": copy(layer, &keys, "id") }));
    }
    for style in records["textStyles"].as_array().unwrap() {
        let keys = ["name", "fontFamily", "height", "widthFactor", "oblique"];
        steps.push(json!({ "command": "textStyle.set", "params": copy(style, &keys, "id") }));
    }
    for style in records["dimStyles"].as_array().unwrap() {
        let keys = ["name", "textHeight", "arrowSize", "decimals", "scale", "textStyle"];
        steps.push(json!({ "command": "dimensionStyle.set", "params": copy(style, &keys, "id") }));
    }
    for layout in records["layouts"].as_array().unwrap().iter().skip(1) {
        steps.push(json!({ "command": "layout.rename", "params": { "id": layout["id"], "name": layout["name"] } }));
        let mut page = layout["page"].clone();
        page["layout"] = layout["id"].clone();
        steps.push(json!({ "command": "plot.pageSetup", "params": page }));
    }
    let drawing = &before["drawing"];
    steps.push(json!({ "command": "file.properties", "params": { "set": drawing["settings"] } }));
    steps.push(json!({ "command": "file.setUnits", "params": drawing["units"] }));
    steps.push(json!({ "command": "file.setLimits", "params": drawing["limits"] }));
    w.run("Every.dxf", Value::Array(steps)).await;
    let after = everything(&w, "Every.dxf").await;
    assert_eq!(before, after, "written back as read, everything reads the same");
    w.stop().await;
}

/// The stored members `cad_query` reads in the names the commands write them, by kind (the
/// schema's `agentNames` on `Entity` for the names no other kind stores, `agentNamesBy` for the
/// names of one kind): a line's ends, a point's, a paragraph's, a reference's and a table's `at`,
/// a dimension's points, a hatch's pattern scale and angle, a polyline's width, a 3D polyline's
/// vertices, a leader's points, a ray's direction, an attribute definition's flag and text members,
/// and an arc's and an ellipse's angles.
const DECLARED: &[(&str, &[(&str, &str)])] = &[
    ("line", &[("start", "a"), ("end", "b")]),
    ("point", &[("at", "p")]),
    ("mText", &[("at", "insert")]),
    ("insert", &[("at", "insert")]),
    ("table", &[("at", "insert")]),
    ("dimension", &[("definitionPoint", "defpt"), ("p1", "p13"), ("p2", "p14"), ("p3", "p15"), ("arcPoint", "p16"), ("textAt", "textMid")]),
    ("hatch", &[("patternScale", "scale"), ("patternAngle", "angle")]),
    ("lwPolyline", &[("width", "constWidth")]),
    ("polyline3d", &[("vertices", "points")]),
    ("leader", &[("points", "vertices")]),
    ("ray", &[("direction", "dir")]),
    (
        "attDef",
        &[
            ("invisible", "hidden"),
            ("height", "text.height"),
            ("rotation", "text.rotation"),
            ("widthFactor", "text.widthFactor"),
            ("oblique", "text.oblique"),
            ("align", "text.align"),
        ],
    ),
    ("arc", &[("startAngle", "start"), ("endAngle", "end")]),
    ("ellipse", &[("startAngle", "start"), ("endAngle", "end")]),
];

/// `a` and `b` are the same value, a number the same whether written `1` or `1.0`.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// Every entity `cad_query` reads, by id, with all its fields.
async fn stored(w: &Workspace, path: &str, ids: &[Value]) -> Vec<Value> {
    let read = w.ok("cad_query", json!({ "path": path, "objects": ids, "limit": 200 })).await;
    assert_eq!(read["total"], json!(ids.len()), "{read}");
    read["objects"].as_array().cloned().unwrap()
}

/// Read equals write through `cad_query`, for every entity kind: each kind reads the members the
/// schema names for an agent in those names and not in the stored ones, with the values
/// `object.query` reads under the same names; every entity written back
/// as read (object.set, table.set, viewport.set) reads the same through `cad_query`, object by
/// object; and a change of a named member is told in its name. What `cad_query` still reads in
/// the stored form is the guide's "Stored names" table.
#[tokio::test(flavor = "multi_thread")]
async fn cad_query_reads_every_kind_in_the_names_written_and_the_same_after_a_write_back() {
    let w = Workspace::new();
    every_kind(&w, "Query.dxf").await;
    let read = everything(&w, "Query.dxf").await;
    let ids: Vec<Value> =
        read["entities"].as_array().unwrap().iter().flat_map(|space| space.as_array().unwrap().iter().map(|e| e["id"].clone())).collect();
    let before = stored(&w, "Query.dxf", &ids).await;
    let queried: Vec<&Value> = read["entities"].as_array().unwrap().iter().flat_map(|space| space.as_array().unwrap()).collect();
    let mut kinds = BTreeSet::new();
    for object in &before {
        let kind = &object["fields"]["kind"];
        let name = kind["kind"].as_str().unwrap().to_owned();
        let agent_read = queried.iter().find(|e| e["id"] == object["id"]).unwrap();
        for (_, names) in DECLARED.iter().filter(|(k, _)| *k == name) {
            for (agent, stored) in *names {
                let stored_at = format!("/{}", stored.replace('.', "/"));
                assert!(kind.get(*agent).is_some() && kind.pointer(&stored_at).is_none(), "a {name} reads `{agent}`, not `{stored}`: {kind}");
                assert!(same(&kind[*agent], &agent_read[*agent]), "a {name}'s `{agent}` reads as object.query reads it: {kind} {agent_read}");
            }
        }
        kinds.insert(name);
    }
    for (kind, _) in DECLARED {
        assert!(kinds.contains(*kind), "cad_query reads a {kind}: {kinds:?}");
    }
    for kind in SET_BY_KIND.iter().map(|(k, _)| *k).chain(["table", "viewport", "spline"]) {
        assert!(kinds.contains(kind), "cad_query reads a {kind}: {kinds:?}");
    }
    w.run("Query.dxf", Value::Array(written_back(&read["entities"]))).await;
    let after = stored(&w, "Query.dxf", &ids).await;
    for (was, now) in before.iter().zip(&after) {
        assert_eq!(was, now, "written back as read, {} reads the same", was["id"]);
    }
    let attdef = before.iter().find(|o| o["fields"]["kind"]["kind"] == "attDef").unwrap()["id"].clone();
    let ran = w.run("Query.dxf", json!([{ "command": "object.set", "params": { "ids": [attdef], "invisible": true } }])).await;
    let changed: Vec<&Value> = ran["changes"]["changed"].as_array().unwrap().iter().filter(|c| c["id"] == attdef).collect();
    assert_eq!(changed[0]["fields"], json!(["kind.invisible"]), "{ran}");
    w.stop().await;
}

// ---- the corpus ----

/// The kit's DXF drawings: the conformance fixtures and the example.
fn corpus() -> Vec<(String, Vec<u8>)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in ["conformance", "examples"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "dxf") {
                out.push((path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    assert!(out.len() >= 20, "the corpus has {} drawings", out.len());
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_of_two_steps_with_basis_and_as_is_not_refused_on_the_corpus() {
    for (name, bytes) in corpus() {
        let w = Workspace::new();
        w.write(&name, &bytes);
        let basis = w.basis(&name).await;
        let answer = w
            .call(
                "cad_run",
                &json!({ "path": name, "basis": basis, "steps": [
                    { "command": "circle.add", "params": { "center": { "x": 1, "y": 1 }, "radius": 2 }, "as": "c" },
                    { "command": "object.move", "params": { "ids": ["$c"], "delta": { "x": 3, "y": 0 } } },
                ] }),
            )
            .await;
        assert!(answer.is_ok(), "{name}: {:?}", answer.err().map(|e| e.structured()));
        let run = w.run(&name, json!([{ "command": "object.query", "params": { "kind": "circle", "limit": 100000 } }])).await;
        let circles = result(&run, 0)["entities"].as_array().cloned().unwrap_or_default();
        assert!(circles.iter().any(|e| e["center"] == json!({ "x": 4.0, "y": 1.0, "z": 0.0 })), "{name}: the circle drawn and moved");
        w.stop().await;
    }
}

/// A small DXF as another program writes it: a header, a layer table and two entities, and none
/// of the kit's own records.
const FOREIGN: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\n0\n70\n0\n62\n7\n6\nCONTINUOUS\n0\nLAYER\n2\nWalls\n70\n0\n62\n1\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\n2A\n8\nWalls\n10\n0.0\n20\n0.0\n30\n0.0\n11\n100.0\n21\n0.0\n31\n0.0\n0\nCIRCLE\n5\n2B\n8\n0\n10\n50.0\n20\n50.0\n30\n0.0\n40\n10.0\n0\nENDSEC\n0\nEOF\n";

#[tokio::test(flavor = "multi_thread")]
async fn a_drawing_another_program_made_saves_unchanged_until_it_changes() {
    let w = Workspace::new();
    w.write("Other.dxf", FOREIGN.as_bytes());
    // Read and saved without a change: the same bytes, none of the kit's identity added.
    let all = entities(&w, "Other.dxf").await;
    let ids: BTreeSet<String> = all.iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect();
    assert_eq!(ids, BTreeSet::from(["entity:2A".to_owned(), "entity:2B".to_owned()]), "{all:?}");
    w.ok("cad_run", json!({ "path": "Other.dxf", "steps": [{ "command": "object.query", "params": {} }] })).await;
    assert_eq!(w.read("Other.dxf"), FOREIGN.as_bytes(), "an unchanged save writes the file as it was");
    // A change writes the kit's file, with no Kition identity in it (document-data D17), and keeps
    // every id.
    w.run("Other.dxf", json!([{ "command": "object.move", "params": { "ids": ["entity:2B"], "delta": { "x": 5, "y": 0 } } }])).await;
    let saved = String::from_utf8(w.read("Other.dxf")).unwrap();
    assert_ne!(saved.as_bytes(), FOREIGN.as_bytes(), "a changed drawing is written");
    assert!(!saved.contains("KITION_CAD_DOCUMENT"), "a changed drawing carries no Kition identity");
    let after: BTreeSet<String> = entities(&w, "Other.dxf").await.iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect();
    assert_eq!(after, ids);
    w.stop().await;
}

// ---- the premise guard holds every kept write ----

/// Another writer saves the file with `steps` run in the person's editor (handles bare, records
/// by name), its time set back so only the content tells the change.
fn colleague(w: &Workspace, path: &str, steps: &[(&str, Value)]) {
    let file = w.dir.path().join(path);
    let bytes = std::fs::read(&file).unwrap();
    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
    let mut d = CadDocument::open(path, &bytes).unwrap();
    for (command, p) in steps {
        d.execute(command, p.clone()).unwrap_or_else(|e| panic!("colleague {command} {p}: {e}"));
    }
    let after = d.save(Some(path)).unwrap();
    assert_ne!(bytes, after, "the other writer must change the file");
    std::fs::write(&file, after).unwrap();
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(modified - std::time::Duration::from_secs(3600)).unwrap();
}

fn bare(id: &Value) -> Value {
    json!(id.as_str().unwrap().trim_start_matches("entity:"))
}

/// One kept write per handler: what it writes, another writer's change of what it reads (the
/// write is refused, naming `held`), and another writer's change of something else (both stay).
struct Case {
    /// Another writer's change made outside the kit's commands, when no command of the person's
    /// makes it (a block's base point).
    outside: Option<fn(&mut kition_cad_doc::Drawing)>,
    write: (&'static str, Value),
    held: Value,
    necessary: Vec<(&'static str, Value)>,
    unrelated: Vec<(&'static str, Value)>,
}

fn cases(f: &Value) -> Vec<Case> {
    let other = |command: &'static str, p: Value| vec![(command, p)];
    let recolor = |id: &Value, index: u8| ("object.setProperties", json!({ "ids": [bare(id)], "color": { "index": index } }));
    vec![
        Case {
            outside: None,
            write: ("object.set", json!({ "ids": [f["line"]], "color": { "index": 1 } })),
            held: f["line"].clone(),
            necessary: vec![recolor(&f["line"], 5)],
            unrelated: vec![recolor(&f["circle"], 5)],
        },
        Case {
            outside: None,
            write: ("object.set", json!({ "ids": [f["circle"]], "radius": 20 })),
            held: f["circle"].clone(),
            necessary: other("object.setProperties", json!({ "ids": [bare(&f["circle"])], "radius": 30 })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("object.move", json!({ "ids": [f["line"]], "delta": { "x": 5, "y": 0 } })),
            held: f["line"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["line"])], "delta": [0, 5] })),
            unrelated: vec![recolor(&f["circle"], 5)],
        },
        Case {
            outside: None,
            write: ("object.rotate", json!({ "ids": [f["line"]], "base": { "x": 0, "y": 0 }, "angle": 90 })),
            held: f["line"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["line"])], "delta": [0, 5] })),
            unrelated: vec![recolor(&f["circle"], 5)],
        },
        Case {
            outside: None,
            write: ("edit.duplicate", json!({ "ids": [f["circle"]], "delta": { "x": 100, "y": 0 } })),
            held: f["circle"].clone(),
            necessary: vec![recolor(&f["circle"], 5)],
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("edit.delete", json!({ "ids": [f["circle"]] })),
            held: f["circle"].clone(),
            necessary: vec![recolor(&f["circle"], 5)],
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("object.offset", json!({ "id": f["circle"], "distance": 2, "side": { "x": 0, "y": 0 } })),
            held: f["circle"].clone(),
            necessary: other("object.setProperties", json!({ "ids": [bare(&f["circle"])], "radius": 30 })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("object.trim", json!({ "id": f["t1"], "pick": { "x": 520, "y": -100 }, "edges": [f["t2"]] })),
            held: f["t2"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["t2"])], "delta": [5, 0] })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("object.extend", json!({ "id": f["t3"], "pick": { "x": 705, "y": -100 }, "edges": [f["t2"]] })),
            held: f["t2"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["t2"])], "delta": [5, 0] })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: (
                "object.fillet",
                json!({ "id1": f["t1"], "p1": { "x": 580, "y": -100 }, "id2": f["t2"], "p2": { "x": 550, "y": -60 }, "radius": 5 }),
            ),
            held: f["t1"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["t1"])], "delta": [0, 5] })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: (
                "object.chamfer",
                json!({ "id1": f["t1"], "p1": { "x": 580, "y": -100 }, "id2": f["t2"], "p2": { "x": 550, "y": -60 }, "d1": 2 }),
            ),
            held: f["t2"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["t2"])], "delta": [5, 0] })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("dimension.add", json!({ "type": "radius", "id": f["circle"], "at": { "x": 80, "y": 80 } })),
            held: f["circle"].clone(),
            necessary: other("object.setProperties", json!({ "ids": [bare(&f["circle"])], "radius": 30 })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("hatch.add", json!({ "boundary": [f["polyline"]] })),
            held: f["polyline"].clone(),
            necessary: other("object.move", json!({ "ids": [bare(&f["polyline"])], "delta": [0, 5] })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("table.set", json!({ "id": f["table"], "row": 0, "col": 0, "text": "Mine" })),
            held: json!(format!("cell:{}-", bare(&f["table"]).as_str().unwrap())),
            necessary: other("table.set", json!({ "id": bare(&f["table"]), "row": 0, "col": 0, "text": "Theirs" })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("layer.set", json!({ "id": "layer:Walls", "color": { "index": 2 } })),
            held: json!("layer:Walls"),
            necessary: other("layer.set", json!({ "name": "Walls", "color": { "index": 6 } })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("textStyle.set", json!({ "id": "textStyle:Standard", "widthFactor": 0.8 })),
            held: json!("textStyle:Standard"),
            necessary: other("textStyle.open", json!({ "name": "Standard", "widthFactor": 0.6, "current": false })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: Some(|d| std::sync::Arc::make_mut(d.blocks.get_mut("Mark").unwrap()).base.x = 5.0),
            write: ("block.insert", json!({ "block": "block:Mark", "at": { "x": 600, "y": 600 } })),
            held: json!("block:Mark"),
            necessary: vec![],
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("viewport.set", json!({ "id": f["viewport"], "scale": 0.5 })),
            held: f["viewport"].clone(),
            necessary: other("viewport.set", json!({ "id": bare(&f["viewport"]), "scale": 0.25 })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
        Case {
            outside: None,
            write: ("plot.pageSetup", json!({ "layout": "layout:Sheet", "paper": "A3" })),
            held: json!("layout:Sheet"),
            necessary: other("plot.pageSetup", json!({ "layout": "Sheet", "paper": "A2" })),
            unrelated: vec![recolor(&f["line"], 5)],
        },
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_write_with_basis_holds_what_it_reads_by_its_typed_id() {
    let count = {
        let w = Workspace::new();
        let f = fixture(&w, "Count.dxf").await;
        w.stop().await;
        cases(&f).len()
    };
    for n in 0..count {
        for refuse in [true, false] {
            let w = Workspace::new();
            let f = fixture(&w, "Guard.dxf").await;
            let case = cases(&f).swap_remove(n);
            let basis = w.basis("Guard.dxf").await;
            match (refuse, case.outside) {
                (true, Some(edit)) => {
                    let file = w.dir.path().join("Guard.dxf");
                    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
                    let mut d = kition_cad_io::read(&std::fs::read(&file).unwrap(), "Guard.dxf").unwrap();
                    edit(&mut d);
                    std::fs::write(&file, kition_cad_io::write(&d, "Guard.dxf").unwrap()).unwrap();
                    std::fs::File::options().write(true).open(&file).unwrap().set_modified(modified - std::time::Duration::from_secs(3600)).unwrap();
                }
                _ => colleague(&w, "Guard.dxf", if refuse { &case.necessary } else { &case.unrelated }),
            }
            let theirs = w.read("Guard.dxf");
            let (command, params) = &case.write;
            let answer =
                w.call("cad_run", &json!({ "path": "Guard.dxf", "basis": basis, "steps": [{ "command": command, "params": params }] })).await;
            if refuse {
                let error = answer.err().unwrap_or_else(|| panic!("{command} {params}: another writer changed what it reads")).structured();
                assert_eq!(error["error"]["code"], "conflict", "{command}: {error}");
                assert!(error.to_string().contains(case.held.as_str().unwrap()), "{command}: the conflict names {}: {error}", case.held);
                assert_eq!(w.read("Guard.dxf"), theirs, "{command}: a refused write leaves the file as the other writer saved it");
            } else {
                answer.unwrap_or_else(|e| panic!("{command} {params}: an unrelated change must merge: {}", e.structured()));
                assert_ne!(w.read("Guard.dxf"), theirs, "{command}: the write applied");
                // The other writer's recolour stays on the entity it recoloured.
                let all = entities(&w, "Guard.dxf").await;
                let theirs_id = json!(format!("entity:{}", case.unrelated[0].1["ids"][0].as_str().unwrap()));
                let recoloured = all.iter().find(|e| e["id"] == theirs_id).unwrap_or_else(|| panic!("{command}: {theirs_id} is gone"));
                assert_eq!(recoloured["color"], json!({ "index": 5 }), "{command}: the other writer's change stays");
            }
            w.stop().await;
        }
    }
}

/// regressions/issue-create-takes-no-size: a drawing has no size of its own, so `cad_create` lists no
/// `size` and refuses one (`agent.createSize: false`); it took one and made the same file.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_drawing_takes_no_size() {
    let w = Workspace::new();
    let create = tools::offered(&w.kits).into_iter().find(|tool| tool.name == "cad_create").unwrap();
    assert!(create.input_schema["properties"].get("size").is_none(), "{}", create.input_schema);
    let refused = message(&w.refused("cad_create", json!({ "path": "Wide.dxf", "size": { "width": 1280, "height": 720 } })).await);
    assert!(refused.contains("no size of their own") && refused.contains("Nothing was created"), "{refused}");
    assert!(!w.dir.path().join("Wide.dxf").exists());
    w.new_drawing("Wide.dxf").await;
    w.stop().await;
}
