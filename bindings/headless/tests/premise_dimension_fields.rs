//! Dimension field assignments preserve attachments and geometry they do not consume.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_disassociation_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.disassociate", json!({"ids":[f.attached_dim]})),
        |f| vec![("dimension.disassociate", json!({"ids":[f.attached_dim]}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[0,5]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn dimension_text_override_holds_its_assigned_text() {
    check(
        |f| ("object.set", json!({"ids":[typed(&f.attached_dim)],"textOverride":"Agent"})),
        |f| vec![("text.edit", json!({"id":f.attached_dim,"text":"Colleague"}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_arrow_override_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.override", json!({"ids":[f.attached_dim],"arrowSize":3})),
        |f| vec![("dimension.override", json!({"ids":[f.attached_dim],"arrowSize":8}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}
