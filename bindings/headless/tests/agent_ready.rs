//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-cad` serves over the Kit Protocol,
//! on the fixtures in `conformance/` (`basic.kcad`: kit.json's first format).
//!
//! kit.json still claims `basic`: `khp check` also compares the preview with
//! `conformance/expected/basic.png`, a picture of the editor's view (1848 x 1307), while the preview
//! an agent gets is framed to the drawing. Everything else of the tier is kept here, so the manifest
//! is read as if it claimed the tier.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use kition_cad_kit::CadDocument;
use kition_headless::{FileIdentity, Headless, KitInfo};

const MANIFEST: &str = include_str!("../../../kit.json");

fn kit() -> Headless<CadDocument> {
    let info = KitInfo::from_manifest(MANIFEST, &[], kition_cad_kit::EDITOR_STATE).unwrap();
    Headless::<CadDocument>::with_kdm_state_port(info)
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(Arc::new(kition_cad::CadFiles)))
}

#[test]
fn passes_the_shared_agent_ready_check() {
    kition_cad_kit::agent_face::serve_agents();
    let mut claimed: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    claimed["level"] = "agent-ready".into();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Err(failures) = kition_headless::agent_ready::check(&claimed.to_string(), repo, kit) {
        panic!("{failures:#?}");
    }
}
