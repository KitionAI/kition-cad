//! The comments of a `.dxf` live beside it (its `kit.json` names `.dxf` a comments `home`: the
//! format has no place for them). Through the real `kition-cad` process with a workspace, as
//! `kition mcp` runs it, a thread written in one session is kept in the workspace's document data
//! when the drawing is saved (`model.state`: no entry was stored yet), the save says nothing was
//! left unkept, and the thread is back in the next session's drawing (`model.reconcileComments`);
//! a save in that session keeps it. Before, neither member was served: the next save wrote the
//! drawing's empty comment list over the part, and the thread was lost.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::{Caller, KitDefinition, KitManager};
use serde_json::{Map, Value, json};

const FILE: &str = "Plan.dxf";

fn kits(dir: &Path) -> KitManager {
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    KitManager::new(Some(dir.to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))])
}

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The comments parts stored under `dir`.
fn parts(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(parts(&path));
        } else if path.file_name().is_some_and(|name| name == "comments.json") {
            found.push(path);
        }
    }
    found
}

async fn bodies(kits: &KitManager, view: &kition_kits::DocumentView) -> Vec<String> {
    let listed = kits.execute(Caller::User, view.kit_id, &view.document_id, "comment.list", Map::new()).await.unwrap().result.unwrap();
    listed["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|thread| thread["comments"].as_array().cloned().unwrap_or_default())
        .filter_map(|comment| comment["body"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_on_a_dxf_outlives_the_headless_session() {
    let workspace = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(workspace.path()).unwrap();
    std::fs::write(dir.join(FILE), CadDocument::create(FILE, 420, 297).unwrap().save(Some(FILE)).unwrap()).unwrap();

    let first = kits(&dir);
    let view = first.open(Caller::User, FILE).await.unwrap();
    let added = first
        .execute(Caller::User, view.kit_id, &view.document_id, "line.add", params(json!({"start": {"x": 0, "y": 0}, "end": {"x": 100, "y": 0}})))
        .await
        .unwrap()
        .result
        .unwrap();
    // The answer names it `entity:<handle>`; an anchor in this face takes the handle.
    let wall = added["id"].as_str().unwrap().trim_start_matches("entity:").to_owned();
    let thread = json!({"anchor": {"ids": [wall]}, "body": "Keep the wall straight."});
    first.execute(Caller::User, view.kit_id, &view.document_id, "comment.add", params(thread)).await.unwrap();
    let saved = first.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
    assert!(saved.warnings.is_empty(), "the comments are kept with the save: {:?}", saved.warnings);
    first.shutdown().await;
    assert!(!std::fs::read_to_string(dir.join(FILE)).unwrap().contains("Keep the wall straight."), "a DXF holds no comments");
    let stored = parts(&dir.join(".kition"));
    assert_eq!(stored.len(), 1, "the save keeps the comments part beside the drawing: {stored:?}");
    let part: Value = serde_json::from_slice(&std::fs::read(&stored[0]).unwrap()).unwrap();
    assert_eq!(part["role"], "home", "{part}");

    let second = kits(&dir);
    let view = second.open(Caller::User, FILE).await.unwrap();
    assert_eq!(bodies(&second, &view).await, ["Keep the wall straight."], "the next session's drawing has the thread back");
    second
        .execute(Caller::User, view.kit_id, &view.document_id, "line.add", params(json!({"start": {"x": 0, "y": 50}, "end": {"x": 10, "y": 50}})))
        .await
        .unwrap();
    let saved = second.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
    assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
    second.shutdown().await;
    let part: Value = serde_json::from_slice(&std::fs::read(&parts(&dir.join(".kition"))[0]).unwrap()).unwrap();
    assert_eq!(part["threads"][0]["comments"][0]["body"], "Keep the wall straight.", "a later save keeps the thread: {part}");
}

/// A run of an agent's `steps` on `file`, by the tool an agent calls; its answer.
async fn run(kits: &KitManager, file: &str, steps: Value) -> Value {
    run_with(kits, json!({ "path": file, "steps": steps })).await
}

async fn run_with(kits: &KitManager, args: Value) -> Value {
    kition_kits::tools::call(kits, "cad_run", &args).await.unwrap().unwrap_or_else(|error| panic!("{args}: {error:?}")).output
}

/// The threads an agent lists on `file` in a session of its own, which it ends.
async fn listed(dir: &Path, file: &str) -> Vec<Value> {
    let kits = kits(dir);
    // An agent looks first and names what it looked at: a run on a drawing a person changed since
    // its last call is refused once without it.
    let looked = kition_kits::tools::call(&kits, "cad_inspect", &json!({ "path": file })).await.unwrap().unwrap().output;
    let answer = run_with(&kits, json!({ "path": file, "basis": looked["revision"], "steps": [{ "command": "comment.list" }] })).await;
    kits.shutdown().await;
    answer["completed"][0]["result"]["threads"].as_array().cloned().unwrap()
}

/// An agent whose run writes comments and nothing else: the save it is told of kept them, on a DXF
/// as on a `.kcad`, and a DXF's bytes stay as they were (the format has no comments). Before, a
/// comment left a DXF with nothing to save, so the run answered `saved: true` and kept nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_comment_alone_outlives_the_session_in_every_format() {
    for file in ["Plan.dxf", "Plan.kcad"] {
        let workspace = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(workspace.path()).unwrap();
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance").join(file.replace("Plan", "basic"))).unwrap();
        std::fs::write(dir.join(file), &bytes).unwrap();

        let first = kits(&dir);
        let entities = run(&first, file, json!([{ "command": "object.query" }])).await;
        let entity = entities["completed"][0]["result"]["entities"][0]["id"].clone();
        assert!(entity.is_string(), "{entities}");
        first.shutdown().await;

        let second = kits(&dir);
        let on_entity = json!([{ "command": "comment.add", "params": { "anchor": { "ids": [entity] }, "body": "On the entity" } }]);
        let answer = run(&second, file, on_entity).await;
        assert_eq!(answer["saved"], true, "{file}: {answer}");
        let id = answer["completed"][0]["result"]["id"].clone();
        second.shutdown().await;
        // The format has no comments: the thread is in the part beside it, the bytes are the file's.
        let untouched =
            |when: &str| assert!(!file.ends_with(".dxf") || std::fs::read(dir.join(file)).unwrap() == bytes, "a DXF was written again: {when}");
        untouched("a comment on an entity");
        let threads = listed(&dir, file).await;
        untouched("a list of the threads");
        assert_eq!(threads.len(), 1, "{file}: the comment is there in the next session: {threads:?}");
        assert_eq!(threads[0]["anchor"]["ids"], json!([entity]), "{file}: {threads:?}");

        // The same for a comment at a point, a reply and a resolve, each a run of its own.
        let third = kits(&dir);
        let at_point = json!({ "anchor": { "page": "layout:model", "point": { "x": 5, "y": 5 } }, "body": "At a point" });
        for step in [
            json!({ "command": "comment.add", "params": at_point }),
            json!({ "command": "comment.reply", "params": { "id": id, "body": "Seen" } }),
            json!({ "command": "comment.resolve", "params": { "id": id, "resolved": true } }),
        ] {
            run(&third, file, json!([step])).await;
            untouched(step["command"].as_str().unwrap());
        }
        third.shutdown().await;
        untouched("the session's end");
        let threads = listed(&dir, file).await;
        assert_eq!(threads.len(), 2, "{file}: {threads:?}");
        let thread = threads.iter().find(|thread| thread["id"] == id).unwrap();
        assert_eq!((thread["comments"].as_array().map(Vec::len), &thread["resolved"]), (Some(2), &json!(true)), "{file}: {thread}");

        // Deleting a thread is the person's (an agent resolves one).
        let fourth = kits(&dir);
        let view = fourth.open(Caller::User, file).await.unwrap();
        fourth.execute(Caller::User, view.kit_id, &view.document_id, "comment.delete", params(json!({ "id": id }))).await.unwrap();
        fourth.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
        fourth.shutdown().await;
        let threads = listed(&dir, file).await;
        assert_eq!(threads.len(), 1, "{file}: a deleted thread stays deleted: {threads:?}");
    }
}
