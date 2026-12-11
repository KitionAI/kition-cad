//! Copying geometry does not remeasure dimensions attached to the original.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_rotated_copy_is_refused_as_not_a_parameter() {
    refused_to_agent_as(
        |f| ("object.rotate", json!({"ids":[f.line],"base":[0,0],"angle":90,"copy":true})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"end":[110,0]}))],
        |f| vec![("text.edit", json!({"id":f.attached_dim,"text":"Colleague"}))],
        "has no parameter `copy`",
    )
    .await;
}
