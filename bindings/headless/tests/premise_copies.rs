//! Copies consume stored source values and source space.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn copy_preserves_unrelated_source_group_membership() {
    check(
        |f| ("edit.duplicate", json!({"ids":[typed(&f.line)],"delta":{"x":0,"y":20}})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
        |f| vec![("group.edit", json!({"name":"Group","add":[f.circle]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn array_preserves_unrelated_source_layer_lock() {
    check(
        |f| ("object.array", json!({"ids":[typed(&f.line)],"kind":"rectangular","rows":2,"cols":2,"rowSpacing":20,"colSpacing":20})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
    )
    .await;
}
