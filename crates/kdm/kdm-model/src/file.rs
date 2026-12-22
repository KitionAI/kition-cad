//! The `.kcad` file as a KDM state: the file holds the drawing's **content**, not its history
//! (kition-sdk data model 7.3, rule M16b). [`save_file`] writes a KDM state's content
//! (`content.json`, the state and nothing else, data model 7.4); [`open_file`] loads it as the same
//! document (same docId, same object ids); neither writes anything else. The container is
//! kition-sdk's `kition-container`, with the format `kition-cad-kcad` declares; entries this build does not know are written back as they were
//! ([`FileBase::extra`]).
//!
//! Each person's current properties ([`crate::CURRENT_VARS`]) are not in a KDM state, so not in the
//! file either: a `.kcad` opens with the defaults, as a drawing shared live does.
//!
//! Follows kition-board's `crates/kdm/kdm-model/src/file.rs`, the same scheme for `.kboard`.

use kition_cad_kcad::{self as kcad, Container, Meta};
use kition_kit::kdm::{ActorId, KDM_VERSION, KdmError, KdmState};
use kition_kit::session::{KitError, KitModel, Result};

use crate::CadModel;

/// The kit a `.kcad` file is for (`meta.json`'s `kit`).
pub const KIT: &str = "kit.cad";

/// What a drawing's file holds besides its content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileBase {
    /// The document the file holds.
    pub doc_id: String,
    /// Entries this build does not know, written back as they were.
    pub extra: Vec<(String, Vec<u8>)>,
}

/// A `.kcad` file, read: its content (KDM content, `KdmState::content_snapshot`) and what else it holds.
#[derive(Clone, Debug)]
pub struct OpenedFile {
    pub content: Vec<u8>,
    pub base: FileBase,
}

/// Whether `bytes` are a `.kcad` file (a ZIP whose first entry is the drawing's `mimetype`), not a
/// DXF or DWG. Says nothing of whether it reads.
pub fn is_file(bytes: &[u8]) -> bool {
    kcad::is_container(bytes)
}

fn damaged(error: impl std::fmt::Display) -> KitError {
    KitError::new(format!("damaged: {error}"))
}

/// Why a drawing's content does not load: `newer-version: …`, `not-a-drawing: …` or `damaged: …`.
fn load_error(error: KdmError) -> KitError {
    match error {
        KdmError::NewerSchema { .. } => KitError::new(format!("newer-version: {error}")),
        KdmError::Schema(_) => KitError::new(format!("not-a-drawing: {error}")),
        other => damaged(other),
    }
}

/// Reads a `.kcad` file: its content, checked to load and to be the document `meta.json` names.
/// Answers `not-a-drawing: …`, `damaged: …` or `newer-version: …` for files it does not open; never
/// panics.
pub fn open_file(bytes: &[u8]) -> Result<OpenedFile> {
    let parts = kcad::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    // A host's snapshot in a file is damage (KDM C10).
    let kdm_state = KdmState::load_content(CadModel::schema(), &parts.content, ActorId::random()).map_err(load_error)?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(damaged(format!("meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok(OpenedFile { content: parts.content, base: FileBase { doc_id, extra: parts.extra } })
}

/// The document id a `.kcad` file's `meta.json` names, without loading its content; `None` for any
/// other bytes.
pub fn doc_id_of(bytes: &[u8]) -> Option<String> {
    kcad::read(bytes).ok().map(|parts| parts.meta.doc_id).filter(|id| !id.is_empty())
}

/// The `.kcad` file `kdm_state` saves to. `base` is what the file held when it is the same document
/// (its entries this build does not know are written back); another document's is ignored. The
/// content depends on the state alone, so an unchanged drawing saves to the same bytes.
pub fn save_file(kdm_state: &KdmState, base: Option<&FileBase>) -> Result<Vec<u8>> {
    let doc_id = kdm_state.doc_id().to_string();
    let extra = base.filter(|base| base.doc_id == doc_id).map(|base| base.extra.clone()).unwrap_or_default();
    let parts = Container {
        meta: Meta { kit: KIT.to_owned(), kdm: KDM_VERSION, schema_version: kdm_state.schema().schema_version, doc_id, ..Default::default() },
        content: kdm_state.content_snapshot()?,
        extra,
    };
    kcad::write(&parts).map_err(|error| KitError::new(error.to_string()))
}

/// The KDM state a drawing's file embeds (`file.identity`, KitModel M7a): a `.kcad` file's content.
/// `None` for any other file: a DXF carries no Kition identity (document-data D17; a document id
/// an older build wrote into it is not read), an empty file (one made for the kit before it saved
/// a drawing there) and a DWG none either. Never repairs, never writes.
pub fn embedded_kdm_state(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if !is_file(bytes) {
        return Ok(None);
    }
    open_file(bytes).map(|opened| Some(opened.content))
}

/// `bytes` holding the document `snapshot` instead of its own (`file.fork`): a `.kcad` file's
/// content is the snapshot's and `meta.json`'s docId the snapshot's, so no earlier identity stays
/// in the file; entries this build does not know are kept. Other bytes, which embed no KDM state,
/// are refused.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    if !is_file(bytes) {
        return Err(KitError::new("the file embeds no KDM state to replace"));
    }
    let mut parts = kcad::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = KdmState::load(CadModel::schema(), snapshot, ActorId::random()).map_err(load_error)?;
    parts.meta.doc_id = kdm_state.doc_id().to_string();
    parts.content = kdm_state.content_snapshot()?;
    kcad::write(&parts).map_err(|error| KitError::new(error.to_string()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::CadSession;

    fn drawing() -> kition_cad_doc::Drawing {
        crate::decode("plan.dxf", &kition_cad_io::write(&kition_cad_doc::Drawing::new_metric(), "plan.dxf").unwrap()).unwrap()
    }

    /// A file holds content, no host's snapshot (KDM C10). A fork, which is given a snapshot,
    /// still writes content.
    #[test]
    fn a_file_holding_a_host_snapshot_is_damaged() {
        let session = CadSession::create(&drawing()).unwrap();
        let bytes = save_file(session.kdm_state(), None).unwrap();
        let snapshot = session.kdm_state().snapshot().unwrap();
        let mut parts = kcad::read(&bytes).unwrap();
        parts.content = snapshot.clone();
        let error = open_file(&kcad::write(&parts).unwrap()).unwrap_err().to_string();
        assert!(error.starts_with("damaged:"), "{error}");
        assert!(open_file(&replace_kdm_state(&bytes, &snapshot).unwrap()).is_ok());
    }

    #[test]
    fn a_saved_drawing_opens_as_the_same_document_and_saves_the_same_bytes() {
        let session = CadSession::create(&drawing()).unwrap();
        let bytes = save_file(session.kdm_state(), None).unwrap();
        assert!(is_file(&bytes));
        let opened = open_file(&bytes).unwrap();
        assert_eq!(opened.base.doc_id, session.doc_id().to_string());
        assert_eq!(doc_id_of(&bytes).as_deref(), Some(opened.base.doc_id.as_str()));
        let again = CadSession::open_snapshot(&opened.content).unwrap();
        assert_eq!(again.doc_id(), session.doc_id());
        assert_eq!(save_file(again.kdm_state(), Some(&opened.base)).unwrap(), bytes, "an unchanged drawing saves to the same bytes");
    }

    #[test]
    fn a_saved_drawing_reads_and_writes_back_through_the_shared_container_to_the_same_bytes() {
        let session = CadSession::create(&drawing()).unwrap();
        let bytes = save_file(session.kdm_state(), None).unwrap();
        let parts = kcad::CAD.read(&bytes).unwrap();
        assert_eq!(parts.meta.doc_id, session.doc_id().to_string());
        assert_eq!(kcad::CAD.write(&parts).unwrap(), bytes);
    }

    #[test]
    fn unknown_entries_are_written_back_for_the_same_document_only() {
        let session = CadSession::create(&drawing()).unwrap();
        let base = FileBase { doc_id: session.doc_id().to_string(), extra: vec![("later/part.json".into(), b"{}".to_vec())] };
        let bytes = save_file(session.kdm_state(), Some(&base)).unwrap();
        assert_eq!(open_file(&bytes).unwrap().base.extra, base.extra);
        let other = FileBase { doc_id: "another".into(), ..base };
        assert!(open_file(&save_file(session.kdm_state(), Some(&other)).unwrap()).unwrap().base.extra.is_empty());
    }

    #[test]
    fn a_dxf_embeds_no_kdm_state_and_a_fork_is_another_document() {
        let dxf = kition_cad_io::write(&drawing(), "plan.dxf").unwrap();
        assert!(!is_file(&dxf));
        assert_eq!(embedded_kdm_state(&dxf).unwrap(), None);
        // The DXF a drawing's KDM state exports carries no Kition identity (document-data D17).
        let named = CadSession::create(&drawing()).unwrap();
        let exported = named.model().export(named.kdm_state(), "plan.dxf", &kition_kit::session::MemoryBlobs::default()).unwrap();
        assert!(!String::from_utf8_lossy(&exported).contains("KITION_CAD_DOCUMENT"));
        assert_eq!(embedded_kdm_state(&exported).unwrap(), None);
        assert_eq!(embedded_kdm_state(b"").unwrap(), None);
        let session = CadSession::create(&drawing()).unwrap();
        let bytes = save_file(session.kdm_state(), None).unwrap();
        let other = CadSession::create(&drawing()).unwrap();
        let forked = replace_kdm_state(&bytes, &other.kdm_state().content_snapshot().unwrap()).unwrap();
        assert_eq!(doc_id_of(&forked), Some(other.doc_id().to_string()));
        assert!(replace_kdm_state(&dxf, &other.kdm_state().content_snapshot().unwrap()).is_err(), "a DXF has no KDM state to replace");
    }

    #[test]
    fn a_file_whose_meta_names_another_document_is_damaged() {
        let session = CadSession::create(&drawing()).unwrap();
        let mut parts = kcad::read(&save_file(session.kdm_state(), None).unwrap()).unwrap();
        parts.meta.doc_id = "someone-else".into();
        let bytes = kcad::write(&parts).unwrap();
        assert!(open_file(&bytes).unwrap_err().to_string().starts_with("damaged:"));
        parts.content = b"not content".to_vec();
        parts.meta.doc_id = session.doc_id().to_string();
        assert!(open_file(&kcad::write(&parts).unwrap()).is_err(), "content that does not load");
    }
}
