//! Copied records consume stored payloads; group removal ignores other group positions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn layout_copy_ignores_source_layer_lock() {
    check(
        |_| ("layout.duplicate", json!({"id":"layout:Layout1","name":"Sheet"})),
        |f| vec![("viewport.set", json!({"id":f.viewport,"viewHeight":10}))],
        |_| vec![("layer.set", json!({"name":"0","locked":true}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn block_reference_ignores_member_layer_lock() {
    check(
        |_| ("block.insert", json!({"block":"block:Marker","at":{"x":700,"y":0}})),
        |f| vec![("block.addDialog", json!({"name":"Marker","base":[500,0],"ids":[f.rect],"keep":"retain"}))],
        |_| vec![("layer.set", json!({"name":"0","locked":true}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn ungroup_ignores_a_preceding_group_deletion() {
    check_with_setup(
        |f| ("arrange.ungroup", json!({"ids":[f.record_id(kition_cad_kit::engine::agent::ids::Record::Group, "Group")]})),
        |f| vec![("group.edit", json!({"name":"Group","add":[f.rect]}))],
        |_| vec![("arrange.ungroup", json!({"name":"Before"}))],
        |f| vec![("group.edit", json!({"name":"Group","rename":"Before"})), ("arrange.group", json!({"name":"Group","ids":[f.circle]}))],
    )
    .await;
}
