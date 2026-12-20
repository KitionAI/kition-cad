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
