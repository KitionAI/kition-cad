//! `file.identity` and `file.fork` (Kit Process Protocol section 5.6, KitModel M7a)
//! through the real `kition-cad` process. A `.kcad` file embeds the drawing's KDM state (its
//! content, `meta.json` naming its docId), so a byte copy carries the same identity and a fork
//! writes the same drawing under a new id. A `.dxf` carries no Kition identity (document-data D17):
//! neither one the kit saved nor one another program wrote (nor an empty file) carries an id, and
//! each forks as the same bytes; a fork never replaces a file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kit_host::{HeadlessKit, LaunchOptions};

const LIMIT: Duration = Duration::from_secs(30);

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kition-cad-identity-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

async fn launch(dir: &Path) -> HeadlessKit {
    let mut options = LaunchOptions::new(env!("CARGO_BIN_EXE_kition-cad"));
    options.workspace = Some(dir.to_path_buf());
    HeadlessKit::launch(options).await.unwrap()
}

/// A saved drawing: a new one, as a person's first save writes it, in `name`'s format (`.kcad` or
/// `.dxf`), with one line.
fn drawing(name: &str) -> Vec<u8> {
    let mut doc = CadDocument::create(name, 1920, 1080).unwrap();
    doc.execute("line.add", serde_json::json!({ "points": [[0, 0], [100, 0]] })).unwrap();
    doc.save(Some(name)).unwrap()
}

/// The drawing a `.kcad` file holds, as the DXF it saves as (no identity in it), to compare two
/// files' drawings.
fn as_dxf(name: &str, bytes: &[u8]) -> Vec<u8> {
    CadDocument::open(name, bytes).unwrap().save(Some("Compare.dxf")).unwrap()
}

#[tokio::test]
async fn a_drawing_carries_its_identity_and_forks_under_a_new_one() {
    let dir = workspace("plain");
    let bytes = drawing("Plan.kcad");
    std::fs::write(dir.join("Plan.kcad"), &bytes).unwrap();
    let dxf = drawing("Plan.dxf");
    std::fs::write(dir.join("Plan.dxf"), &dxf).unwrap();
    // An empty `.dxf` (a file made for the kit before it saved a drawing there).
    std::fs::write(dir.join("New.dxf"), b"").unwrap();
    let kit = launch(&dir).await;
    assert!(kit.serves("file.identity"), "{}", kit.capabilities());

    // The saved `.kcad` carries its identity, and a byte copy carries the same one; a `.dxf` the
    // kit saved and the empty file none.
    let id = kit.identity("Plan.kcad", LIMIT).await.unwrap().doc_id;
    assert!(id.is_some(), "a .kcad embeds its document's KDM state");
    assert_eq!(kdm_model::file::doc_id_of(&bytes), id.as_ref().map(ToString::to_string));
    std::fs::copy(dir.join("Plan.kcad"), dir.join("Copy.kcad")).unwrap();
    assert_eq!(kit.identity("Copy.kcad", LIMIT).await.unwrap().doc_id, id);
    assert_eq!(kit.identity("Plan.dxf", LIMIT).await.unwrap().doc_id, None, "a .dxf carries no Kition identity");
    assert_eq!(kit.identity("New.dxf", LIMIT).await.unwrap().doc_id, None, "New.dxf carries no identity");

    // A fork is the same drawing under a new id, in a new file that opens as that document.
    let fork = kit.fork("Plan.kcad", "Fork.kcad", LIMIT).await.unwrap();
    assert!(fork.doc_id.is_some() && fork.doc_id != id, "a fork is a new document");
    assert_eq!(fork.name, "Fork.kcad");
    assert!(!fork.version.is_empty());
    let forked = std::fs::read(dir.join("Fork.kcad")).unwrap();
    assert_eq!(kdm_model::file::doc_id_of(&forked), fork.doc_id.as_ref().map(ToString::to_string));
    assert_eq!(as_dxf("Fork.kcad", &forked), as_dxf("Plan.kcad", &bytes), "the fork holds the same drawing");
    assert_eq!(std::fs::read(dir.join("Plan.kcad")).unwrap(), bytes, "the source is unchanged");
    assert_eq!(kit.identity("Fork.kcad", LIMIT).await.unwrap().doc_id, fork.doc_id);
    let state = kit.open("Fork.kcad", true, LIMIT).await.unwrap();
    assert!(state["documentId"].is_string(), "{state}");
    // A `.dxf` and an empty file fork as the same bytes, with no id.
    let plain = kit.fork("Plan.dxf", "PlanCopy.dxf", LIMIT).await.unwrap();
    assert_eq!(plain.doc_id, None);
    assert_eq!(std::fs::read(dir.join("PlanCopy.dxf")).unwrap(), dxf);
    let empty = kit.fork("New.dxf", "NewCopy.dxf", LIMIT).await.unwrap();
    assert_eq!(empty.doc_id, None);
    assert_eq!(std::fs::read(dir.join("NewCopy.dxf")).unwrap(), b"");

    // A fork never replaces a file.
    let taken = kit.fork("Copy.kcad", "Fork.kcad", LIMIT).await.unwrap_err();
    assert_eq!(taken.reason(), Some("file_conflict"), "{taken}");
    assert_eq!(std::fs::read(dir.join("Fork.kcad")).unwrap(), forked, "the first fork is kept");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_dxf_another_program_wrote_carries_none_and_forks_into_the_same_bytes() {
    let dir = workspace("foreign");
    let bytes = kition_cad_io::write(&kition_cad_io::read(&drawing("Plan.dxf"), "Plan.dxf").unwrap(), "Plan.dxf").unwrap();
    std::fs::write(dir.join("Plan.dxf"), &bytes).unwrap();
    let kit = launch(&dir).await;
    assert_eq!(kit.identity("Plan.dxf", LIMIT).await.unwrap().doc_id, None, "a .dxf carries no Kition identity");
    let fork = kit.fork("Plan.dxf", "Fork.dxf", LIMIT).await.unwrap();
    assert_eq!(fork.doc_id, None);
    assert_eq!(std::fs::read(dir.join("Fork.dxf")).unwrap(), bytes, "a file without an id forks unchanged");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}
