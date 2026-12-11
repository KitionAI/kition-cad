//! CHSPACE uses the chosen viewport and transformed geometry.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn space_change_preserves_source_color() {
    check(
        |f| ("object.changeSpace", json!({"ids":[typed(&f.line)],"layout":"layout:Layout1"})),
        |f| vec![("viewport.set", json!({"id":f.viewport,"viewHeight":10}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn space_change_ignores_unselected_destination_entities() {
    check(
        |f| ("object.changeSpace", json!({"ids":[typed(&f.line)],"layout":"layout:Layout1"})),
        |f| vec![("viewport.set", json!({"id":f.viewport,"viewHeight":10}))],
        |_| vec![("line.add", json!({"points":[[1000,1000],[1100,1000]],"layout":"Layout1"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn space_change_holds_its_remeasured_dimension() {
    check(
        |f| ("object.changeSpace", json!({"ids":[typed(&f.line)],"layout":"layout:Layout1"})),
        |f| vec![("text.edit", json!({"id":f.attached_dim,"text":"Colleague"}))],
        |f| vec![("object.setProperties", json!({"ids":[f.attached_dim],"color":{"index":5}}))],
    )
    .await;
}
