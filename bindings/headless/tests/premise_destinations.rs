//! An occupied creation name changes the insertion gap without changing tab-order seed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn destination_new_layout_holds_the_empty_name_slot() {
    check(
        |_| ("layout.add", json!({"name":"Sheet"})),
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Sheet"}))],
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Other"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn destination_layout_copy_holds_the_empty_name_slot() {
    check(
        |_| ("layout.duplicate", json!({"id":"layout:Layout1","name":"Sheet"})),
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Sheet"}))],
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Other"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_manage_new_is_refused_naming_layout_add() {
    refused_to_agent(
        |_| ("layout.manage", json!({"option":"new","name":"Sheet"})),
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Sheet"}))],
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Other"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_manage_copy_is_refused_naming_layout_add() {
    refused_to_agent(
        |_| ("layout.manage", json!({"option":"copy","name":"Layout1","to":"Sheet"})),
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Sheet"}))],
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Other"}))],
    )
    .await;
}
