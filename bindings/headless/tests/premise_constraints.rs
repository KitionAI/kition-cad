//! Constraint writes protect solver geometry and assigned settings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_hide_all_constraint_bars_is_refused_as_not_in_this_round() {
    refused_to_agent_with_setup(
        |_| ("constraint.hideAllBars", json!({})),
        |_| vec![("constraint.settings", json!({"barsVisible":false}))],
        |_| vec![("constraint.settings", json!({"barOpacity":0.6}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_constraint_setting_is_refused_as_not_in_this_round() {
    refused_to_agent_with_setup(
        |_| ("constraint.settings", json!({"distanceTolerance":0.1})),
        |_| vec![("constraint.settings", json!({"distanceTolerance":0.2}))],
        |_| vec![("constraint.settings", json!({"barOpacity":0.6}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_new_constraint_is_refused_as_not_in_this_round() {
    refused_to_agent(
        |f| ("constraint.coincident", json!({"id1":f.line,"p1":"end","id2":f.joined,"p2":"start"})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[10,0]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_show_all_constraint_bars_is_refused_as_not_in_this_round() {
    refused_to_agent_with_setup(
        |_| ("constraint.showAllBars", json!({})),
        |_| vec![("constraint.hideAllBars", json!({}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[5,0]}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_constraint_delete_is_refused_as_not_in_this_round() {
    refused_to_agent_with_setup(
        |_| ("constraint.delete", json!({"ids":[1]})),
        |_| vec![("constraint.delete", json!({"ids":[1]}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[5,0]}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
