//! What a reader reads from: a KDM state, or a transaction (the repair reads the merged state
//! through the session's `system` transaction, its own writes included).

use kition_kit::kdm::{KdmState, ObjectId, TextRun, Tx};
use serde_json::Value;

use crate::KdmResult;

pub(crate) trait Source {
    fn get(&self, id: &ObjectId, field: &str) -> KdmResult<Value>;
    fn list(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<ObjectId>>;
    fn entries(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<(String, Value)>>;
    fn exists(&self, id: &ObjectId) -> bool;
    fn type_of(&self, id: &ObjectId) -> Option<String>;
    fn runs(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<TextRun>>;
    fn text(&self, id: &ObjectId, field: &str) -> Option<String>;
}

impl Source for KdmState {
    fn get(&self, id: &ObjectId, field: &str) -> KdmResult<Value> {
        KdmState::get(self, id, field)
    }
    fn list(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<ObjectId>> {
        KdmState::list(self, id, field)
    }
    fn entries(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<(String, Value)>> {
        KdmState::map_entries(self, id, field)
    }
    fn exists(&self, id: &ObjectId) -> bool {
        KdmState::exists(self, id)
    }
    fn type_of(&self, id: &ObjectId) -> Option<String> {
        KdmState::object_type(self, id).ok()
    }
    fn runs(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<TextRun>> {
        KdmState::text_delta(self, id, field)
    }
    fn text(&self, id: &ObjectId, field: &str) -> Option<String> {
        KdmState::text(self, id, field).ok()
    }
}

impl Source for Tx<'_> {
    fn get(&self, id: &ObjectId, field: &str) -> KdmResult<Value> {
        Tx::get(self, id, field)
    }
    fn list(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<ObjectId>> {
        Tx::list_items(self, id, field)
    }
    fn entries(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<(String, Value)>> {
        Tx::map_entries(self, id, field)
    }
    fn exists(&self, id: &ObjectId) -> bool {
        Tx::exists(self, id)
    }
    fn type_of(&self, id: &ObjectId) -> Option<String> {
        Tx::object_type(self, id).ok()
    }
    fn runs(&self, id: &ObjectId, field: &str) -> KdmResult<Vec<TextRun>> {
        Tx::text_delta(self, id, field)
    }
    fn text(&self, id: &ObjectId, field: &str) -> Option<String> {
        Tx::text(self, id, field).ok()
    }
}
