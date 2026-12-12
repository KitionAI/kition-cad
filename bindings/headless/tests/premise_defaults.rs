//! Each excess-premise class has saved-merge and necessary-change controls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn defaults_layout_without_viewport_does_not_read_current_color() {
    check(
        |_| ("layout.add", json!({"name":"Mine"})),
        |_| vec![("file.setUnits", json!({"insunits":1})), ("layout.add", json!({"name":"Other","viewport":false}))],
        |_| vec![("property.color", json!({"color":{"index":1}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn defaults_viewport_limits_only_when_model_is_empty() {
    check(
        |_| ("viewport.add", json!({"layout":"layout:Layout1","p1":{"x":0,"y":0},"p2":{"x":20,"y":20}})),
        |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1000,0]}))],
        |_| vec![("file.setLimits", json!({"min":[0,0],"max":[999,999]}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn defaults_explicit_table_height_does_not_read_style_height() {
    check(
        |_| ("table.add", json!({"at":{"x":0,"y":300},"rows":2,"cols":2,"textHeight":3})),
        |_| vec![("tableStyle.open", json!({"name":"Standard","margin":9}))],
        |_| vec![("tableStyle.open", json!({"name":"Standard","textHeight":9}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn defaults_retained_block_uses_source_properties() {
    check(
        |f| ("block.add", json!({"name":"Mine","ids":[typed(&f.line)],"base":{"x":0,"y":0},"keep":"retain"})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
        |_| vec![("property.color", json!({"color":{"index":1}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_spline_conversion_is_refused_as_not_a_member() {
    refused_to_agent_as(
        |f| ("spline.add", json!({"convert":true,"ids":[f.rect]})),
        |f| vec![("object.move", json!({"ids":[f.rect],"delta":[1,0]}))],
        |_| vec![("property.color", json!({"color":{"index":1}}))],
        "convert",
    )
    .await;
}
