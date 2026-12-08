//! Constraint writes protect solver geometry and assigned settings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn constraints_hideall_preserves_transparency() {
    check_with_setup(
        |_| ("constraint.hideAllBars", json!({})),
        |_| vec![("constraint.settings", json!({"barsVisible":false}))],
        |_| vec![("constraint.settings", json!({"barTransparency":0.4}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn constraints_setting_preserves_other_setting() {
    check_with_setup(
        |_| ("constraint.settings", json!({"distanceTolerance":0.1})),
        |_| vec![("constraint.settings", json!({"distanceTolerance":0.2}))],
        |_| vec![("constraint.settings", json!({"barTransparency":0.4}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn constraints_new_constraint_preserves_source_color() {
    check(
        |f| ("constraint.coincident", json!({"id1":f.line,"p1":"end","id2":f.joined,"p2":"start"})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[10,0]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":"blue"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn constraints_showall_noop_preserves_geometry() {
    check_with_setup(
        |_| ("constraint.showAllBars", json!({})),
        |_| vec![("constraint.hideAllBars", json!({}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[5,0]}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn constraints_delete_last_preserves_removed_constraint_geometry() {
    check_with_setup(
        |_| ("constraint.delete", json!({"ids":[1]})),
        |_| vec![("constraint.delete", json!({"ids":[1]}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[5,0]}))],
        |f| vec![("constraint.perpendicular", json!({"id1":f.line,"id2":f.joined}))],
    )
    .await;
}
