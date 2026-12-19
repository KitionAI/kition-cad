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
use kition_kit::kdm::{ActorId, DocId, KDM_VERSION, KdmError, KdmState};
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

/// A drawing's content loaded as a KDM state of `actor`: `newer-version: …`, `not-a-drawing: …` or
/// `damaged: …` when it does not load.
fn load(content: &[u8], actor: ActorId) -> Result<KdmState> {
    KdmState::load(CadModel::schema(), content, actor).map_err(|error| match error {
        KdmError::NewerSchema { .. } => KitError::new(format!("newer-version: {error}")),
        KdmError::Schema(_) => KitError::new(format!("not-a-drawing: {error}")),
        other => damaged(other),
    })
}

/// Reads a `.kcad` file: its content, checked to load and to be the document `meta.json` names.
/// Answers `not-a-drawing: …`, `damaged: …` or `newer-version: …` for files it does not open; never
/// panics.
pub fn open_file(bytes: &[u8]) -> Result<OpenedFile> {
    let parts = kcad::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = load(&parts.content, ActorId::random())?;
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

/// The KDM state a drawing's file embeds (`file.identity`, KitModel M7a): a `.kcad` file's content;
/// for a DXF that carries a document id (`KITION_CAD_DOCUMENT`, [`kition_cad_io::doc_id`]) a
/// KDM state that holds only that id (no content: the file is the content). `None` for an empty file
/// (one made for the kit before it saved a drawing there), a DWG and a DXF another program wrote.
/// Never repairs, never writes.
pub fn embedded_kdm_state(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if !is_file(bytes) {
        let Some(id) = kition_cad_io::doc_id(bytes) else { return Ok(None) };
        let doc_id = DocId::parse(&id).map_err(damaged)?;
        let kdm_state = KdmState::create(CadModel::schema(), doc_id, ActorId::random()).map_err(damaged)?;
        return kdm_state.content_snapshot().map(Some).map_err(Into::into);
    }
    open_file(bytes).map(|opened| Some(opened.content))
}

/// `bytes` holding the document `snapshot` instead of its own (`file.fork`). A `.kcad` file: its
/// content is the snapshot's and `meta.json`'s docId the snapshot's, so no earlier identity stays
/// in the file; entries this build does not know are kept. A DXF: its `KITION_CAD_DOCUMENT` names
/// the snapshot's document. Other bytes are refused.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    if !is_file(bytes) {
        let doc_id = load(snapshot, ActorId::random())?.doc_id().to_string();
        return kition_cad_io::with_doc_id(bytes, &doc_id).map_err(|error| KitError::new(error.to_string()));
    }
    let mut parts = kcad::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = load(snapshot, ActorId::random())?;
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
        assert_eq!(embedded_kdm_state(b"").unwrap(), None);
        let session = CadSession::create(&drawing()).unwrap();
        let bytes = save_file(session.kdm_state(), None).unwrap();
        let other = CadSession::create(&drawing()).unwrap();
        let forked = replace_kdm_state(&bytes, &other.kdm_state().content_snapshot().unwrap()).unwrap();
        assert_eq!(doc_id_of(&forked), Some(other.doc_id().to_string()));
        assert!(replace_kdm_state(&dxf, &other.kdm_state().content_snapshot().unwrap()).is_err(), "a DXF has no KDM state to replace");
    }

    #[test]
    fn a_dxf_carries_its_document_id_and_a_fork_names_another() {
        let session = CadSession::create(&drawing()).unwrap();
        let id = session.doc_id().to_string();
        let dxf = kition_cad_io::write_identified(&drawing(), "plan.dxf", Some(&id)).unwrap();
        assert_eq!(kition_cad_io::doc_id(&dxf).as_deref(), Some(id.as_str()));
        let embedded = embedded_kdm_state(&dxf).unwrap().expect("the DXF carries its id");
        assert_eq!(load(&embedded, ActorId::random()).unwrap().doc_id(), session.doc_id());
        let other = CadSession::create(&drawing()).unwrap();
        let forked = replace_kdm_state(&dxf, &other.kdm_state().content_snapshot().unwrap()).unwrap();
        assert_eq!(kition_cad_io::doc_id(&forked), Some(other.doc_id().to_string()));
        assert_eq!(
            kition_cad_io::write_dxf(&crate::decode("fork.dxf", &forked).unwrap()),
            kition_cad_io::write_dxf(&crate::decode("plan.dxf", &dxf).unwrap()),
            "the fork is the same drawing"
        );
        assert_eq!(forked, kition_cad_io::write_identified(&drawing(), "plan.dxf", Some(&other.doc_id().to_string())).unwrap());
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
