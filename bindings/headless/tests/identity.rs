//! `file.identity` and `file.fork` (Kit Process Protocol section 5.6, KitModel M7a)
//! through the real `kition-cad` process. A `.dxf` embeds no KDM state, only its document id: every
//! save the kit makes writes it into an XRECORD `KITION_CAD_DOCUMENT` of the named object
//! dictionary (`kition_cad_io::doc_id`), and opening the file makes the KDM state under that id. So a
//! drawing the kit saved carries its identity and a byte copy carries the same one; a fork writes
//! a new id into the copy and leaves the source alone. A DXF another program wrote (or an empty
//! file) carries none and forks as the same bytes; a fork never replaces a file.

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

/// A saved drawing: a new one, as a person's first save writes it.
fn drawing() -> Vec<u8> {
    CadDocument::create("Plan.dxf", 1920, 1080).unwrap().save(Some("Plan.dxf")).unwrap()
}

#[tokio::test]
async fn a_drawing_carries_its_identity_and_forks_under_a_new_one() {
    let dir = workspace("plain");
    let bytes = drawing();
    std::fs::write(dir.join("Plan.dxf"), &bytes).unwrap();
    // An empty `.dxf` (a file made for the kit before it saved a drawing there).
    std::fs::write(dir.join("New.dxf"), b"").unwrap();
    let kit = launch(&dir).await;
    assert!(kit.serves("file.identity"), "{}", kit.capabilities());

    // The saved drawing carries its identity, and a byte copy carries the same one; the empty file none.
    let id = kit.identity("Plan.dxf", LIMIT).await.unwrap().doc_id;
    assert!(id.is_some(), "a .dxf the kit saved carries its document id");
    assert_eq!(kition_cad_io::doc_id(&bytes), id.as_ref().map(ToString::to_string));
    std::fs::copy(dir.join("Plan.dxf"), dir.join("Copy.dxf")).unwrap();
    assert_eq!(kit.identity("Copy.dxf", LIMIT).await.unwrap().doc_id, id);
    assert_eq!(kit.identity("New.dxf", LIMIT).await.unwrap().doc_id, None, "New.dxf carries no identity");

    // A fork is the same drawing under a new id, in a new file that opens as that document.
    let fork = kit.fork("Plan.dxf", "Fork.dxf", LIMIT).await.unwrap();
    assert!(fork.doc_id.is_some() && fork.doc_id != id, "a fork is a new document");
    assert_eq!(fork.name, "Fork.dxf");
    assert!(!fork.version.is_empty());
    let forked = std::fs::read(dir.join("Fork.dxf")).unwrap();
    assert_eq!(kition_cad_io::doc_id(&forked), fork.doc_id.as_ref().map(ToString::to_string));
    assert_eq!(
        kition_cad_io::write_dxf(&kition_cad_io::read(&forked, "Fork.dxf").unwrap()),
        kition_cad_io::write_dxf(&kition_cad_io::read(&bytes, "Plan.dxf").unwrap()),
        "the fork holds the same drawing"
    );
    assert_eq!(std::fs::read(dir.join("Plan.dxf")).unwrap(), bytes, "the source is unchanged");
    assert_eq!(kit.identity("Fork.dxf", LIMIT).await.unwrap().doc_id, fork.doc_id);
    let state = kit.open("Fork.dxf", true, LIMIT).await.unwrap();
    assert!(state["documentId"].is_string(), "{state}");
    let empty = kit.fork("New.dxf", "NewCopy.dxf", LIMIT).await.unwrap();
    assert_eq!(empty.doc_id, None);
    assert_eq!(std::fs::read(dir.join("NewCopy.dxf")).unwrap(), b"");

    // A fork never replaces a file.
    let taken = kit.fork("Copy.dxf", "Fork.dxf", LIMIT).await.unwrap_err();
    assert_eq!(taken.reason(), Some("file_conflict"), "{taken}");
    assert_eq!(std::fs::read(dir.join("Fork.dxf")).unwrap(), forked, "the first fork is kept");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_dxf_another_program_wrote_carries_none_and_forks_into_the_same_bytes() {
    let dir = workspace("foreign");
    let bytes = kition_cad_io::write(&kition_cad_io::read(&drawing(), "Plan.dxf").unwrap(), "Plan.dxf").unwrap();
    assert_eq!(kition_cad_io::doc_id(&bytes), None);
    std::fs::write(dir.join("Plan.dxf"), &bytes).unwrap();
    let kit = launch(&dir).await;
    assert_eq!(kit.identity("Plan.dxf", LIMIT).await.unwrap().doc_id, None, "a .dxf without the XRECORD carries no identity");
    let fork = kit.fork("Plan.dxf", "Fork.dxf", LIMIT).await.unwrap();
    assert_eq!(fork.doc_id, None);
    assert_eq!(std::fs::read(dir.join("Fork.dxf")).unwrap(), bytes, "a file without an id forks unchanged");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}
