//! Conditional drawing inputs and copied properties.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_wipeout_from_an_entity_is_refused_as_not_a_parameter() {
    refused_to_agent_as(
        |f| ("wipeout.add", json!({"id":f.rect})),
        |f| vec![("object.move", json!({"ids":[f.rect],"delta":[0,2]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.rect],"color":{"index":5}}))],
        "has no parameter `id`",
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_offset_onto_the_current_layer_is_refused_as_not_a_parameter() {
    refused_to_agent_as(
        |f| ("object.offset", json!({"id":f.line,"distance":2,"side":[50,5],"layer":"current"})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"layer":"Secondary"}))],
        "has no parameter `layer`",
    )
    .await;
}
