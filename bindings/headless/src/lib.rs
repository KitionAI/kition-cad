//! What the `kition-cad` executable and its tests share: where a drawing's file keeps its KDM
//! state (`file.identity`, `file.fork`, `template.instantiate`), and the kit's fonts.

use std::sync::Arc;

use kdm_model::kition_kit::session::KitModel;
use kition_headless::EmbeddedKdmState;
use kition_kit_server::{ErrorReason, RpcError};

include!(concat!(env!("OUT_DIR"), "/shipped_fonts.rs"));

/// Gives the engine the kit's fonts for the characters a text's own font lacks (Inter, Droid Sans
/// Fallback for Chinese and Japanese, Nanum Gothic for Korean), built into the executable
/// (`build.rs`): the editor's page has the same ones in the same order, so an export draws what
/// the page draws. Answers how many faces were added.
pub fn add_shipped_fonts() -> usize {
    kition_cad_fonts::package::ship(SHIPPED)
}

/// Where a drawing's file keeps its KDM state or its id (`kdm_model::file`).
pub struct CadFiles;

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
