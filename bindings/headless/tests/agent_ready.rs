//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-cad` serves over the Kit Protocol,
//! on the fixtures in `conformance/` (`basic.kcad`: kit.json's first format).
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
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Err(failures) = kition_headless::agent_ready::check(MANIFEST, repo, kit) {
        panic!("{failures:#?}");
    }
}
