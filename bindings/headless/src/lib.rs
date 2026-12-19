//! What the `kition-cad` executable and its tests share: where a drawing's file keeps its KDM
//! state (`file.identity`, `file.fork`, `template.instantiate`).

use std::sync::Arc;

use kdm_model::kition_kit::session::KitModel;
use kition_headless::EmbeddedKdmState;
use kition_kit_server::{ErrorReason, RpcError};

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
