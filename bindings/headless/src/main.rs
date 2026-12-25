//! `kition-cad`: the CAD kit for Kition's agent. The same document the in-page editor runs
//! (`kition-cad-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`): a `.kcad` file embeds the drawing's KDM state (its
//! content, `meta.json` names its docId), so a copy of it is the same document and a fork a new
//! one; a `.dxf` carries no Kition identity (document-data D17), so it forks as the same bytes.

use std::sync::Arc;

use kition_cad::CadFiles;
use kition_headless::{FileIdentity, Headless, KitInfo};

const SANDBOXED: &[&str] = &[];

/// `inspect()`'s editor state (`kition_cad_kit::EDITOR_STATE`, JSON Pointers) is what an agent
/// does not read as the drawing's.
fn main() -> std::process::ExitCode {
    // An agent reaches the drawing through this process: it serves the agent's face.
    kition_cad_kit::agent_face::serve_agents();
    // The fonts for the characters a text's own font lacks are files the kit brings, asked of the
    // host once a drawing's text needs one: the page draws with the same.
    kition_cad_fonts::package::fonts_from_package();
    let kit = KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, kition_cad_kit::EDITOR_STATE)
        .and_then(|kit| kit.with_resources(include_str!("../../../resources.lock.json")));
    let kit = match kit {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    // A DXF keeps no comments: their home is the comments part kept beside it (`kit.json`
    // `collaboration.comments.home`), which this serves to `kition mcp` and `kition serve`.
    let backend = Headless::<kition_cad_kit::CadDocument>::with_kdm_state_port(kit.clone())
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(Arc::new(CadFiles)));
    kition_headless::serve_backend(&kit, backend)
}
