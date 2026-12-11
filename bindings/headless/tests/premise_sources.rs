//! Source shapes do not consume source display properties.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn source_xline_uses_line_geometry() {
    check(
        |f| ("constructionLine.add", json!({"id":f.line,"distance":5,"side":[50,10]})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[0,2]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn source_hatch_uses_closed_geometry() {
    check(
        |f| ("hatch.add", json!({"boundary":[typed(&f.rect)],"pattern":"SOLID"})),
        |f| vec![("object.move", json!({"ids":[f.rect],"delta":[0,2]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.rect],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn source_spline_conversion_preserves_unassigned_common() {
    check(
        |f| ("spline.add", json!({"convert":true,"ids":[f.rect]})),
        |f| vec![("object.move", json!({"ids":[f.rect],"delta":[0,2]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.rect],"color":{"index":5}}))],
    )
    .await;
}
