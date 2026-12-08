//! Snap sources and ignored explicit annotation targets are read by their roles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn annotation_reassociation_ignores_source_layer_lock() {
    check_with_setup(
        |f| ("dimension.reassociate", json!({"ids":[f.attached_dim]})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[0,5]}))],
        |_| vec![("layer.set", json!({"name":"Secondary","locked":true}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"layer":"Secondary"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn annotation_disassociation_ignores_non_dimension_lock() {
    check(
        |f| ("dimension.disassociate", json!({"ids":[f.circle]})),
        |f| vec![("object.delete", json!({"ids":[f.circle]}))],
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn annotation_style_update_ignores_unused_current_style() {
    check(
        |f| ("dimension.updateStyle", json!({"ids":[f.circle]})),
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
        |_| vec![("dimensionStyle.setCurrent", json!({"name":"Standard"}))],
    )
    .await;
}
