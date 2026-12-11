//! Concrete reasons for retained holds, with independent merge controls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_set_current_layer_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("layer.setCurrent", json!({"name":"Secondary"})),
        |_| vec![("layer.set", json!({"name":"Editable","color":{"index":5}}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layer_delete_with_objects_is_refused_naming_edit_delete() {
    refused_to_agent(
        |_| ("layer.deleteWithObjects", json!({"names":["Secondary"]})),
        |f| vec![("object.setProperties", json!({"ids":[f.joined],"color":{"index":5}}))],
        |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn held_linetype_library_scale_uses_measurement() {
    check(
        |_| ("linetype.add", json!({"name":"HIDDEN"})),
        |_| vec![("variable.set", json!({"name":"MEASUREMENT","value":0}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn held_setvar_refuses_the_assigned_setting_even_at_same_destination() {
    check(
        |_| ("file.properties", json!({"set":{"linetypeScale":2}})),
        |_| vec![("variable.set", json!({"name":"LTSCALE","value":2}))],
        |_| vec![("file.setUnits", json!({"insunits":1}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_region_is_refused_naming_polyline_add() {
    refused_to_agent(
        |f| ("region.add", json!({"ids":[f.circle]})),
        |f| vec![("constraint.fix", json!({"id1":f.circle}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}
