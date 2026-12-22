//! A damaged DXF a host opens is repaired before anyone reads it (`KitDocument::hosted`), and the
//! file keeps the damage until something is saved. `cad_check` says so for every kind AUDIT finds,
//! `file.audit {fix: true}` saves the repair, and then both the check and the file are clean. An
//! open, a check and a read write nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::{Path, PathBuf};

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::{KitDefinition, KitManager, tools};
use serde_json::{Value, json};

const REPAIRED: [&str; 9] = [
    "missing-layer",
    "missing-linetype",
    "missing-text-style",
    "missing-block",
    "missing-table-entry",
    "missing-reference",
    "dangling-reference",
    "block-cycle",
    "missing-current",
];

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    tools::call(kits, tool, &input).await.unwrap().unwrap_or_else(|error| panic!("{tool} {input}: {error:?}")).output
}

fn codes(answer: &Value) -> Vec<&str> {
    answer["diagnostics"].as_array().unwrap().iter().map(|d| d["code"].as_str().unwrap()).collect()
}

/// The codes of the file itself, read as the editor opens it: without a host's repairs.
fn in_the_file(path: &Path) -> Vec<String> {
    let doc = CadDocument::open("Plan.dxf", &std::fs::read(path).unwrap()).unwrap();
    doc.check().into_iter().map(|d| d.code).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_check_reports_what_the_open_repaired_until_a_save_writes_it() {
    for name in REPAIRED {
        let (file, code) = (format!("check-{name}.dxf"), format!("cad.{name}"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(&file);
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance").join(&file), &path).unwrap();
        let original = std::fs::read(&path).unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);

        let checked = call(&kits, "cad_check", json!({ "path": file })).await;
        assert!(codes(&checked).contains(&code.as_str()), "{file}: {checked}");
        call(&kits, "cad_run", json!({ "path": file, "steps": [{ "command": "object.query" }] })).await;
        assert!(std::fs::read(&path).unwrap() == original, "{file}: reading writes nothing");

        let audit = |fix: bool| json!({ "command": "file.audit", "params": { "fix": fix } });
        let run = call(&kits, "cad_run", json!({ "path": file, "steps": [audit(false), audit(true), audit(false)] })).await;
        let answers = |step: usize, member: &str| run["completed"][step]["result"][member].as_u64().unwrap_or(0);
        assert!(answers(0, "errors") > 0 && answers(0, "fixed") == 0, "{file}: {run}");
        assert_eq!(answers(1, "fixed"), answers(0, "errors"), "{file}: {run}");
        assert_eq!(answers(2, "errors"), 0, "{file}: {run}");
        let checked = call(&kits, "cad_check", json!({ "path": file })).await;
        assert!(!codes(&checked).contains(&code.as_str()), "{file}: {checked}");
        kits.shutdown().await;
        assert!(!in_the_file(&path).contains(&code), "{file}: the repair is in the file");
    }
}

/// An edit that is saved writes the repairs with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_edit_writes_the_repairs_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Plan.dxf");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/check-missing-layer.dxf"), &path).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);
    let line = json!({ "command": "line.add", "params": { "start": { "x": 20, "y": 10 }, "end": { "x": 80, "y": 10 } } });
    call(&kits, "cad_run", json!({ "path": "Plan.dxf", "steps": [line] })).await;
    let checked = call(&kits, "cad_check", json!({ "path": "Plan.dxf" })).await;
    assert_eq!(codes(&checked), Vec::<&str>::new(), "{checked}");
    kits.shutdown().await;
    assert_eq!(in_the_file(&path), Vec::<String>::new());
}
