//! Named dimension sources ignore coincident neighbours.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_by_a_source_entity_is_refused_naming_dimension_add() {
    refused_to_agent(
        |f| ("dimension.addLinear", json!({"source":f.line,"at":[50,-10]})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
        |f| vec![("object.move", json!({"ids":[f.joined],"delta":[0,10]})), ("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
    )
    .await;
}
