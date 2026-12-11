//! Simple polyline flags do not consume preserved geometry or common properties.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn polyline_open_preserves_color() {
    check(
        |f| ("object.set", json!({"ids":[typed(&f.rect)],"closed":false})),
        |f| vec![("polyline.edit", json!({"id":f.rect,"option":"open"}))],
        |f| vec![("object.setProperties", json!({"ids":[f.rect],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn polyline_open_preserves_vertex_coordinates() {
    check(
        |f| ("object.set", json!({"ids":[typed(&f.rect)],"closed":false})),
        |f| vec![("polyline.edit", json!({"id":f.rect,"option":"open"}))],
        |f| vec![("polyline.edit", json!({"id":f.rect,"option":"vertex","index":1,"action":"move","to":[512,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn polyline_close_uses_eligibility_without_vertex_coordinates() {
    check_with_setup(
        |f| ("object.set", json!({"ids":[typed(&f.rect)],"closed":true})),
        |f| vec![("polyline.edit", json!({"id":f.rect,"option":"close"}))],
        |f| vec![("polyline.edit", json!({"id":f.rect,"option":"vertex","index":1,"action":"move","to":[512,0]}))],
        |f| vec![("polyline.edit", json!({"id":f.rect,"option":"open"}))],
    )
    .await;
}
