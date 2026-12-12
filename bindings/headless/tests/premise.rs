//! The CAD kit's call context, receipts, ids and the guard end to end:
//! the headless `kition-cad` executable under the kits' MCP server's tools (`kition-kits`, the
//! library `kition mcp` serves, at the pinned kition-sdk revision), on a `.dxf` in a
//! workspace, called by two agents.
//!
//! A run names where each step acts (`target`, `at.part`: a space by `{"layout": name}`) and what
//! on (`on`: handles); receipts (`changes`), `others` and `conflicts` name entities by their
//! handles and layers and layouts by `layer:<name>` and `layout:<name>`, the ids inspect lists and
//! commands take; nothing an agent's run navigates to is saved into the file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const ME: &str = "agent-me";
const OTHER: &str = "agent-other";
const FILE: &str = "Plan.dxf";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

fn handle(answer: &Value) -> String {
    answer["id"].as_str().or_else(|| answer["ids"][0].as_str()).unwrap_or_else(|| panic!("no handle in {answer}")).to_owned()
}

/// Model space: rectangle `R` (a closed polyline, 0,0 to 100,50), lines `A` and `B`, an insert of
/// block `Door` (a line), layer `Walls`. Layout1: line `P`. Saved with the person in Model space.
struct Drawing {
    bytes: Vec<u8>,
    r: String,
    a: String,
    b: String,
    door_line: String,
    insert: String,
    p: String,
}

fn drawing() -> Drawing {
    let bytes = CadDocument::create(FILE, 420, 297).unwrap().save(Some(FILE)).unwrap();
    let mut doc = CadDocument::open(FILE, &bytes).unwrap();
    let r = handle(&doc.execute("rectangle.add", json!({ "p1": [0, 0], "p2": [100, 50] })).unwrap());
    let a = handle(&doc.execute("line.add", json!({ "points": [[0, 80], [100, 80]] })).unwrap());
    let b = handle(&doc.execute("line.add", json!({ "points": [[0, 90], [100, 90]] })).unwrap());
    let door_line = handle(&doc.execute("line.add", json!({ "points": [[300, 0], [300, 20]] })).unwrap());
    doc.execute("block.addDialog", json!({ "name": "Door", "base": [300, 0], "ids": [door_line] })).unwrap();
    let insert = handle(&doc.execute("block.insert", json!({ "name": "Door", "at": [150, 0] })).unwrap());
    doc.execute("layer.add", json!({ "name": "Walls" })).unwrap();
    let p = handle(&doc.execute("line.add", json!({ "points": [[10, 10], [60, 10]], "layout": "Layout1" })).unwrap());
    let bytes = doc.save(Some(FILE)).unwrap();
    // The block's line: its handle inside the definition, as the file has it.
    let reopened = kition_cad_io::read(&bytes, FILE).unwrap();
    let door_line = reopened.blocks.get("Door").and_then(|b| b.entities.iter().next().map(|e| e.handle.hex())).unwrap_or(door_line);
    // As an agent names them: `entity:<handle>`.
    let typed = |h: String| format!("entity:{h}");
    Drawing { bytes, r: typed(r), a: typed(a), b: typed(b), door_line: typed(door_line), insert: typed(insert), p: typed(p) }
}

struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
    d: Drawing,
}

impl Fixture {
    fn new() -> Self {
        let d = drawing();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(FILE), &d.bytes).unwrap();
        Self { kits: Self::server(workspace.path()), workspace, d }
    }

    /// A new server on `workspace` (a `kition mcp` process is one of these).
    fn server(workspace: &Path) -> KitManager {
        KitManager::new(Some(workspace.to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))])
    }

    fn file(&self) -> Vec<u8> {
        std::fs::read(self.workspace.path().join(FILE)).unwrap()
    }

    async fn call_as(&self, agent: &str, action: &str, mut input: Value) -> Result<Value, Value> {
        input["path"] = json!(FILE);
        // The object model's batch is the environment's (an independent writer's), not an agent's.
        let called = if action == "batch" {
            tools::call_as_environment(&self.kits, &format!("cad_{action}"), &input, CallOptions::default(), agent).await
        } else {
            tools::call_as(&self.kits, &format!("cad_{action}"), &input, CallOptions::default(), agent).await
        };
        match called {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("cad_{action} is no tool"),
        }
    }

    async fn ok(&self, action: &str, input: Value) -> Value {
        self.by(ME, action, input).await
    }

    async fn by(&self, agent: &str, action: &str, input: Value) -> Value {
        self.call_as(agent, action, input).await.unwrap_or_else(|error| panic!("{agent} cad_{action}: {error}"))
    }

    async fn refused(&self, action: &str, input: Value) -> Value {
        match self.call_as(ME, action, input).await {
            Err(error) => error,
            Ok(answer) => panic!("cad_{action} was expected to be refused: {answer}"),
        }
    }

    /// The ids of a space's entities, as `object.query {layout}` lists them (`layout` by name).
    async fn space(&self, layout: &str) -> Vec<String> {
        let layout = if layout == "Model" { "layout:model".to_owned() } else { format!("layout:{layout}") };
        let ran = self.ok("run", json!({ "save": false, "steps": [{ "command": "object.query", "params": { "layout": layout } }] })).await;
        ran["completed"][0]["result"]["entities"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect()
    }

    async fn revision(&self) -> String {
        revision(&self.ok("inspect", json!({})).await)
    }

    async fn shutdown(self) {
        self.kits.shutdown().await;
    }
}

fn revision(answer: &Value) -> String {
    answer["revision"].as_str().unwrap_or_else(|| panic!("a revision: {answer}")).to_owned()
}

/// The receipt entry for `id` in `list` (`changes.changed`, `deleted`, …).
fn entry(list: &Value, id: &str) -> Value {
    list.as_array().and_then(|items| items.iter().find(|item| item["id"] == id)).cloned().unwrap_or_else(|| panic!("no {id} in {list}"))
}

fn edit(changed: &Value, field: &str) -> Value {
    changed["edits"]
        .as_array()
        .and_then(|edits| edits.iter().find(|edit| edit["field"] == field))
        .cloned()
        .unwrap_or_else(|| panic!("no edit of {field}: {changed}"))
}

fn ids(list: &Value) -> Vec<String> {
    let mut out: Vec<String> =
        list.as_array().map(|items| items.iter().filter_map(|item| item["id"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
    out.sort();
    out
}

fn assert_conflict(refused: &Value, id: &str, reason: &str) {
    assert_eq!(refused["error"]["code"], "conflict", "{refused}");
    let found = refused["conflicts"].as_array().and_then(|conflicts| conflicts.iter().find(|conflict| conflict["id"] == id));
    let found = found.unwrap_or_else(|| panic!("no conflict on {id}: {refused}"));
    assert_eq!(found["reason"], reason, "{refused}");
}

// ---- Receipts name what a call changed by handle ----

#[tokio::test(flavor = "multi_thread")]
async fn receipts_name_entities_by_id_with_before_and_after_and_an_agents_grip_stretch_is_refused() {
    let f = Fixture::new();
    let d = &f.d;
    // A move: the entity's geometry (`kind`), before and after.
    let ran = f.ok("run", json!({ "steps": [{ "command": "object.move", "params": { "ids": [d.a], "delta": { "x": 0, "y": 5 } } }] })).await;
    assert_eq!(ids(&ran["changes"]["changed"]), vec![d.a.clone()], "{ran}");
    assert_eq!(entry(&ran["changes"]["changed"], &d.a)["fields"], json!(["kind.a.y", "kind.b.y"]));
    let moved = entry(&ran["changes"]["changed"], &d.a);
    assert_eq!(edit(&moved, "kind.a.y"), json!({"field":"kind.a.y","before":80,"after":85}));
    assert_eq!(edit(&moved, "kind.b.y"), json!({"field":"kind.b.y","before":80,"after":85}));
    // A property change: its `common`.
    let ran = f.ok("run", json!({ "steps": [{ "command": "object.set", "params": { "ids": [d.b], "color": {"index": 1} } }] })).await;
    let common = entry(&ran["changes"]["changed"], &d.b);
    assert_eq!(edit(&common, "common.color.byLayer"), json!({"field":"common.color.byLayer","before":true,"after":null}));
    assert_eq!(edit(&common, "common.color.index"), json!({"field":"common.color.index","before":null,"after":1}));
    // A vertex edit: the polyline itself, its `kind` holding the vertices.
    let refused =
        f.refused("run", json!({ "steps": [{ "command": "grip.stretch", "params": { "id": d.r, "index": 2, "to": { "x": 120, "y": 60 } } }] })).await;
    assert!(refused.to_string().contains("is the editor's, not an agent's command"), "{refused}");
    // The raw common replacement (its colour index 0 is no colour) leaves this child unreadable
    // to the native view. The SDK refreshes indirect guard facts for references and their block privately;
    // public changes contain only stored edits and proven public bounds.
    let ran = f
        .ok(
            "batch",
            json!({ "ops": [{ "op": "set", "target": d.door_line, "field": "common", "value": { "layer": "0", "color": { "index": 0 } } }] }),
        )
        .await;
    let mut changed = vec![d.door_line.clone(), "drawing".into()];
    changed.sort();
    assert_eq!(ids(&ran["changes"]["changed"]), changed, "{ran}");
    assert_eq!(entry(&ran["changes"]["changed"], "drawing")["fields"], json!(["~modelBounds"]), "{ran}");
    // Private outline/pick facts still protect guards, but have no public receipt entry.
    assert!(!ids(&ran["changes"]["changed"]).contains(&d.insert));
    assert!(!ids(&ran["changes"]["changed"]).contains(&"block:Door".to_owned()));
    // An erase: deleted, by handle.
    let ran = f.ok("run", json!({ "steps": [{ "command": "edit.delete", "params": { "ids": [d.b] } }] })).await;
    assert_eq!(ids(&ran["changes"]["deleted"]), vec![d.b.clone()], "{ran}");
    f.shutdown().await;
}

// ---- Nothing carries over between calls ----

#[tokio::test(flavor = "multi_thread")]
async fn a_run_acts_in_two_layouts_and_an_agents_navigation_is_refused() {
    let f = Fixture::new();
    let ran = f
        .ok(
            "run",
            json!({ "steps": [
                // In one layout, by the command's own `layout`.
                { "command": "circle.add", "params": { "center": { "x": 50, "y": 50 }, "radius": 5, "layout": "layout:Layout1" } },
                // In another.
                { "command": "circle.add", "params": { "center": { "x": 20, "y": 20 }, "radius": 5, "layout": "layout:Layout2" } },
                // An entity of Model space, by its id.
                { "command": "object.move", "params": { "ids": [f.d.a], "delta": { "x": 1, "y": 0 } } },
                // An explicit layer and layout on a drawing command.
                { "command": "line.add", "params": { "start": { "x": 0, "y": 0 }, "end": { "x": 5, "y": 5 }, "layer": "layer:Walls", "layout": "layout:model" } },
            ] }),
        )
        .await;
    assert_eq!(ran["changes"]["created"].as_array().map(Vec::len), Some(3), "{ran}");
    assert_eq!((f.space("Layout1").await.len(), f.space("Layout2").await.len(), f.space("Model").await.len()), (2, 1, 6));
    let opened = CadDocument::open(FILE, &f.file()).unwrap().inspect().unwrap();
    assert_eq!((opened["space"].clone(), opened["currentLayer"].clone()), (json!("Model"), json!("0")), "the file keeps the person's");
    // Navigating is the person's: an agent's run of it is refused and changes nothing.
    let before = f.file();
    let refused = f
        .refused(
            "run",
            json!({ "steps": [
                { "command": "layout.set", "params": { "name": "Layout1" } },
                { "command": "view.zoomRealtime", "params": { "mode": "extents" } },
                { "command": "select.set", "params": { "window": [[0, 0], [100, 100]] } },
            ] }),
        )
        .await;
    assert!(refused.to_string().contains("is the editor's, not an agent's command"), "{refused}");
    assert_eq!(f.file(), before, "the saved drawing is the person's");
    // The next call starts where the person is: a circle without a part goes in Model space.
    f.ok("run", json!({ "steps": [{ "command": "circle.add", "params": { "center": { "x": 0, "y": 0 }, "radius": 1 } }] })).await;
    assert_eq!(f.space("Model").await.len(), 7);
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_later_step_changes_nothing() {
    let f = Fixture::new();
    let before = f.file();
    let refused = f
        .refused(
            "run",
            json!({ "target": { "layout": "Layout1" }, "steps": [
                { "command": "object.move", "on": [f.d.p], "params": { "delta": [5, 5] } },
                { "command": "object.setProperties", "params": { "ids": [f.d.p], "layer": "Fresh", "dimStyle": "Nope" } },
            ] }),
        )
        .await;
    assert_eq!(refused["error"]["index"], 1, "{refused}");
    assert_eq!(f.file(), before, "nothing changed in the file");
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn inspect_lists_every_space_and_previews_a_layout_by_name() {
    let f = Fixture::new();
    let seen = f.ok("inspect", json!({})).await;
    let layouts = seen["details"]["layouts"].clone();
    assert_eq!(layouts[0]["id"], json!("layout:model"), "{seen}");
    assert_eq!((layouts[1]["id"].clone(), layouts[1]["entities"].clone()), (json!("layout:Layout1"), json!(1)), "{seen}");
    assert!(seen["details"].get("space").is_none() && seen["details"].get("selection").is_none(), "editor state is not what an agent reads");
    // A layout's preview by name, through the render command, without going there.
    let seen = f.ok("inspect", json!({ "target": { "layout": "layout:Layout1" }, "preview": true })).await;
    assert_eq!(seen["preview"]["layout"], "Layout1", "{}", seen["preview"]);
    // A window of Model space.
    let seen = f.ok("inspect", json!({ "target": { "window": [{ "x": -5, "y": -5 }, { "x": 105, "y": 55 }] }, "preview": true })).await;
    assert_eq!(seen["preview"]["window"], json!([{ "x": -5.0, "y": -5.0 }, { "x": 105.0, "y": 55.0 }]), "{}", seen["preview"]);
    // The inspection did not move the person: a circle without a part goes in Model space.
    f.ok("run", json!({ "steps": [{ "command": "circle.add", "params": { "center": { "x": 0, "y": 0 }, "radius": 1 } }] })).await;
    assert_eq!(f.space("Model").await.len(), 6);
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn handles_from_an_earlier_call_name_the_same_entities_after_a_new_server_opens_the_saved_file() {
    let f = Fixture::new();
    let made = handle(
        &f.ok("run", json!({ "steps": [{ "command": "circle.add", "params": { "center": { "x": 5, "y": 5 }, "radius": 2 } }] })).await["completed"]
            [0]["result"],
    );
    f.kits.shutdown().await;
    let again = Fixture { kits: Fixture::server(f.workspace.path()), workspace: f.workspace, d: f.d };
    assert!(again.space("Model").await.contains(&made), "the circle made in the earlier call keeps its handle");
    let ran = again.ok("run", json!({ "steps": [{ "command": "object.move", "params": { "ids": [made], "delta": { "x": 1, "y": 1 } } }] })).await;
    assert_eq!(ids(&ran["changes"]["changed"]), vec![made.clone()]);
    // The object model takes and answers the same ids.
    let read = again.ok("query", json!({ "objects": [made], "fields": ["id", "kind"] })).await;
    assert_eq!(read["objects"][0]["fields"]["kind"]["center"], json!({"x":6,"y":6,"z":0}));
    // The object's id is the typed id; its stored `id` field is the handle the file keeps.
    assert_eq!(
        (read["objects"][0]["id"].clone(), read["objects"][0]["fields"]["id"].clone()),
        (json!(made), json!(made.trim_start_matches("entity:"))),
        "{read}"
    );
    let read = again.ok("query", json!({ "objects": ["layer:Walls", "layout:Layout1"], "fields": ["name"] })).await;
    assert_eq!(ids(&read["objects"]), ["layer:Walls", "layout:Layout1"], "{read}");
    again.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn entities_measure_through_the_run_tool_and_an_agents_overlap_scan_is_refused() {
    let f = Fixture::new();
    let ran = f
        .ok(
            "run",
            json!({ "save": false, "steps": [
                { "command": "object.measure", "params": { "extents": [f.d.r] } },
                { "command": "object.measure", "params": { "distance": [f.d.a, f.d.b] } },
            ] }),
        )
        .await;
    // The overlap scan is the person's (object.measure offers extents, distance, intersections).
    let refused = f.refused("run", json!({ "save": false, "steps": [{ "command": "object.measure", "params": { "overlaps": {} } }] })).await;
    assert!(refused.to_string().contains("has no parameter `overlaps`"), "{refused}");
    let extents = &ran["completed"][0]["result"]["extents"][0];
    let max =
        [extents["x"].as_f64().unwrap() + extents["width"].as_f64().unwrap(), extents["y"].as_f64().unwrap() + extents["height"].as_f64().unwrap()];
    assert_eq!(json!(max), json!([100.0, 50.0]), "{ran}");
    assert_eq!(ran["completed"][1]["result"]["distance"], json!(10.0), "{ran}");
    assert!(ran.get("changes").is_none_or(|changes| ids(&changes["changed"]).is_empty()), "measuring changed nothing: {ran}");
    f.shutdown().await;
}

// ---- The guard between two agents on one server ----

#[tokio::test(flavor = "multi_thread")]
async fn another_agents_edit_of_an_unrelated_entity_is_reported_and_my_write_applies() {
    let f = Fixture::new();
    let basis = f.revision().await;
    f.by(OTHER, "run", json!({ "steps": [{ "command": "object.move", "params": { "ids": [f.d.b], "delta": { "x": 0, "y": 1 } } }] })).await;
    let ran = f
        .ok("run", json!({ "basis": basis, "steps": [{ "command": "object.move", "params": { "ids": [f.d.a], "delta": { "x": 0, "y": 2 } } }] }))
        .await;
    assert_eq!(ids(&ran["others"]["changed"]), vec!["drawing".to_owned(), f.d.b.clone()], "{ran}");
    assert_eq!(entry(&ran["others"]["changed"], "drawing")["fields"], json!(["~modelBounds"]), "{ran}");
    assert_eq!(ran["others"]["by"], json!([OTHER]), "{ran}");
    assert_eq!(ids(&ran["changes"]["changed"]), vec![f.d.a.clone()], "{ran}");
    assert_eq!(entry(&ran["changes"]["changed"], &f.d.a)["fields"], json!(["kind.a.y", "kind.b.y"]));
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_agents_edit_or_erase_of_my_target_refuses_my_write() {
    let f = Fixture::new();
    let mine = |h: &str| json!([{ "command": "object.move", "params": { "ids": [h], "delta": { "x": 3, "y": 0 } } }]);
    // Geometry edited by the other agent: changed. A color edit alone permits the move
    // (outside.rs covers that unrelated-field case).
    let basis = f.revision().await;
    f.by(OTHER, "run", json!({ "steps": [{ "command": "object.move", "params": { "ids": [f.d.a], "delta": { "x": 0, "y": 5 } } }] })).await;
    let before = f.file();
    let refused = f.refused("run", json!({ "basis": basis, "steps": mine(&f.d.a) })).await;
    assert_conflict(&refused, &f.d.a, "changed");
    assert_eq!(f.file(), before, "nothing changed in the file");
    // Erased by the other agent: deleted.
    let basis = revision(&refused);
    f.by(OTHER, "run", json!({ "steps": [{ "command": "edit.delete", "params": { "ids": [f.d.b] } }] })).await;
    let gone = f.file();
    let refused = f.refused("run", json!({ "basis": basis, "steps": mine(&f.d.b) })).await;
    assert_conflict(&refused, &f.d.b, "deleted");
    assert_eq!(f.file(), gone, "nothing changed in the file");
    f.shutdown().await;
}
