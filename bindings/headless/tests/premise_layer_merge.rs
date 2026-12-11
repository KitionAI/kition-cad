//! Merging uses the destination name and conditionally thaws it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn layer_merge_preserves_destination_color() {
    check(
        |_| ("layer.merge", json!({"ids":["layer:Secondary"],"into":"layer:Editable"})),
        |_| vec![("layer.set", json!({"name":"Secondary","description":"Colleague"}))],
        |_| vec![("layer.set", json!({"name":"Editable","color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn layer_merge_holds_the_freeze_state_it_assigns_when_becoming_current() {
    check_with_setup(
        |_| ("layer.merge", json!({"ids":["layer:Secondary"],"into":"layer:Editable"})),
        |_| vec![("layer.set", json!({"name":"Editable","frozen":true}))],
        |_| vec![("layer.set", json!({"name":"Editable","color":{"index":5}}))],
        |_| vec![("layer.setCurrent", json!({"name":"Secondary"}))],
    )
    .await;
}
