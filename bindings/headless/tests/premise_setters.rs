//! Setters hold assigned fields and preserve unrelated fields.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn setter_viewport_scale_preserves_frozen_layers() {
    check(
        |f| ("viewport.set", json!({"id":typed(&f.viewport),"scale":0.1})),
        |f| vec![("viewport.set", json!({"id":f.viewport,"scale":0.2}))],
        |f| vec![("viewport.set", json!({"id":f.viewport,"freeze":["Secondary"]}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_table_style_change_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("tableStyle.open", json!({"name":"Standard","textHeight":3,"current":false})),
        |_| vec![("tableStyle.open", json!({"name":"Standard","textHeight":9,"current":false}))],
        |_| vec![("tableStyle.open", json!({"name":"Standard","margin":9,"current":false}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_multileader_style_change_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("multileaderStyle.open", json!({"name":"Standard","arrowSize":3,"current":false})),
        |_| vec![("multileaderStyle.open", json!({"name":"Standard","arrowSize":9,"current":false}))],
        |_| vec![("multileaderStyle.open", json!({"name":"Standard","textHeight":9,"current":false}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn setter_rename_layer_preserves_color() {
    check(
        |_| ("layer.set", json!({"id":"layer:Editable","name":"Mine"})),
        |_| vec![("layer.set", json!({"name":"Editable","newName":"Theirs"}))],
        |_| vec![("layer.set", json!({"name":"Editable","color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn setter_draw_order_preserves_color() {
    check(
        |f| ("arrange.bringToFront", json!({"ids":[typed(&f.circle)]})),
        |f| vec![("arrange.sendToBack", json!({"ids":[f.circle]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_hatch_edit_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("hatch.edit", json!({"ids":[f.hatch],"pattern":"ANSI31"})),
        |f| vec![("hatch.edit", json!({"ids":[f.hatch],"pattern":"ANSI37"}))],
        |f| vec![("object.setProperties", json!({"ids":[f.hatch],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_group_edit_is_refused_naming_arrange_group() {
    refused_to_agent(
        |_| ("group.edit", json!({"name":"Group","rename":"Mine"})),
        |_| vec![("group.edit", json!({"name":"Group","rename":"Theirs"}))],
        |f| vec![("group.edit", json!({"name":"Group","add":[f.circle]}))],
    )
    .await;
}
