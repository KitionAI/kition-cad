//! Conditional drawing inputs and copied properties.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn drawing_wipeout_preserves_source_color() {
    check(
        |f| ("wipeout.add", json!({"id":f.rect})),
        |f| vec![("object.move", json!({"ids":[f.rect],"delta":[0,2]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.rect],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn drawing_offset_current_does_not_copy_source_layer() {
    check(
        |f| ("object.offset", json!({"id":f.line,"distance":2,"side":[50,5],"layer":"current"})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"layer":"Secondary"}))],
    )
    .await;
}
