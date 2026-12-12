//! Associative propagation consumes attachments and measured points.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn propagation_move_holds_rendered_dimension_text() {
    check(
        |f| ("object.move", json!({"ids":[typed(&f.line)],"delta":{"x":0,"y":5}})),
        |f| vec![("text.edit", json!({"id":f.attached_dim,"text":"Colleague"}))],
        |f| vec![("object.setProperties", json!({"ids":[f.attached_dim],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_override_after_a_disassociation_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.override", json!({"ids":[f.attached_dim],"arrowSize":3})),
        |f| vec![("dimension.disassociate", json!({"ids":[f.attached_dim]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn propagation_remeasures_with_font_metrics() {
    check(
        |f| ("object.move", json!({"ids":[typed(&f.line)],"delta":{"x":0,"y":5}})),
        |_| vec![("textStyle.open", json!({"name":"Standard","height":8}))],
        |_| vec![("textStyle.open", json!({"name":"Standard","annotative":true}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn propagation_holds_a_remeasured_targets_lock() {
    check_with_setup(
        |f| ("object.move", json!({"ids":[typed(&f.line)],"delta":{"x":0,"y":5}})),
        |_| vec![("layer.set", json!({"name":"Secondary","locked":true}))],
        |_| vec![("layer.set", json!({"name":"Secondary","color":{"index":5}}))],
        |f| vec![("object.setProperties", json!({"ids":[f.attached_dim],"layer":"Secondary"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn rendered_dimension_uses_positive_style_scale_before_header_scale() {
    check(
        |f| ("object.explode", json!({"ids":[typed(&f.dim)]})),
        |_| vec![("dimensionStyle.open", json!({"name":"ISO-25","scale":2,"current":false}))],
        |_| vec![("variable.set", json!({"name":"DIMSCALE","value":2}))],
    )
    .await;
}
