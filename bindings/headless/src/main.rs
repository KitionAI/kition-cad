//! `kition-cad`: the CAD kit for Kition's agent. The same document the in-page editor runs
//! (`kition-cad-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`): a `.kcad` file embeds the drawing's KDM state (its
//! content, `meta.json` names its docId), so a copy of it is the same document and a fork a new
//! one; a `.dxf` embeds no KDM state, only its document id (the XRECORD `KITION_CAD_DOCUMENT` every
//! save writes), so a copy of it is the same document and a fork writes a new id; a DXF another
//! program wrote carries none and forks as the same bytes.

use std::sync::Arc;

use kdm_model::kition_kit::session::KitModel;
use kition_headless::{EmbeddedKdmState, FileIdentity, Headless, KitInfo};
use kition_kit_server::{ErrorReason, RpcError};

/// Where a drawing's file keeps its KDM state or its id (`kdm_model::file`).
struct CadFiles;

fn unsupported(error: impl std::fmt::Display) -> RpcError {
    RpcError::kit_detail(ErrorReason::UnsupportedFormat, error.to_string())
}

impl EmbeddedKdmState for CadFiles {
    fn schema(&self) -> Arc<kdm_model::kition_kit::kdm::Schema> {
        kdm_model::CadModel::schema()
    }

    fn kdm_state(&self, file: &[u8]) -> Result<Option<Vec<u8>>, RpcError> {
        kdm_model::file::embedded_kdm_state(file).map_err(unsupported)
    }

    fn replace(&self, file: &[u8], snapshot: &[u8]) -> Result<Vec<u8>, RpcError> {
        kdm_model::file::replace_kdm_state(file, snapshot).map_err(unsupported)
    }
}

const SANDBOXED: &[&str] = &[];

/// `inspect()`'s editor state (`kition_cad_kit::EDITOR_STATE`, JSON Pointers) is what an agent
/// does not read as the drawing's.
fn main() -> std::process::ExitCode {
    // An agent reaches the drawing through this process: it serves the agent's face.
    kition_cad_kit::agent_face::serve_agents();
    let kit = match KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, kition_cad_kit::EDITOR_STATE) {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    let backend =
        Headless::<kition_cad_kit::CadDocument>::with_kdm_state_port(kit.clone()).with_file_identity(FileIdentity::Embedded(Arc::new(CadFiles)));
    kition_headless::serve_backend(&kit, backend)
}
