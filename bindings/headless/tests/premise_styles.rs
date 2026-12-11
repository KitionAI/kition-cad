//! Named style identity differs from unused style data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_linear_dimension_by_the_current_text_style_is_refused_naming_dimension_add() {
    refused_to_agent_with_setup(
        |_| ("dimension.addLinear", json!({"p1":[700,0],"p2":[710,0],"at":[705,-10]})),
        |_| vec![("textStyle.open", json!({"name":"S","height":8,"current":false}))],
        |_| vec![("textStyle.open", json!({"name":"S","annotative":true,"current":false}))],
        |_| vec![("textStyle.open", json!({"name":"S","current":false})), ("variable.set", json!({"name":"DIMTXSTY","value":"S"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn style_copy_preserves_font_data() {
    check(
        |_| ("dimensionStyle.add", json!({"name":"Fresh","from":"dimStyle:ISO-25"})),
        |_| vec![("dimensionStyle.open", json!({"name":"ISO-25","arrowSize":8,"current":false}))],
        |_| vec![("textStyle.open", json!({"name":"Standard","height":8,"current":false}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn style_record_rename_preserves_data() {
    check(
        |_| ("layer.set", json!({"id":"layer:Editable","name":"Mine"})),
        |_| vec![("layer.set", json!({"name":"Editable","newName":"Theirs"}))],
        |_| vec![("layer.set", json!({"name":"Editable","color":{"index":5}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn style_rename_with_constraints_preserves_display_settings() {
    check_with_setup(
        |_| ("layer.set", json!({"id":"layer:Editable","name":"Mine"})),
        |_| vec![("layer.set", json!({"name":"Editable","newName":"Theirs"}))],
        |_| vec![("constraint.settings", json!({"barOpacity":0.6}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn style_explosion_uses_font_geometry_fields() {
    check(
        |f| ("object.explode", json!({"ids":[typed(&f.attached_dim)]})),
        |_| vec![("textStyle.open", json!({"name":"Standard","height":8,"current":false}))],
        |_| vec![("textStyle.open", json!({"name":"Standard","annotative":true,"current":false}))],
    )
    .await;
}
