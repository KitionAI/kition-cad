//! Snap sources and ignored explicit annotation targets are read by their roles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_reassociation_is_refused_naming_object_set() {
    refused_to_agent_with_setup(
        |f| ("dimension.reassociate", json!({"ids":[f.attached_dim]})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[0,5]}))],
        |_| vec![("layer.set", json!({"name":"Secondary","locked":true}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"layer":"Secondary"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_disassociation_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.disassociate", json!({"ids":[f.circle]})),
        |f| vec![("object.delete", json!({"ids":[f.circle]}))],
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_style_update_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.updateStyle", json!({"ids":[f.circle]})),
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
        |_| vec![("dimensionStyle.setCurrent", json!({"name":"Standard"}))],
    )
    .await;
}
