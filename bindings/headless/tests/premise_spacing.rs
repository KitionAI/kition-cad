//! Spacing uses the base geometry and baseline scale rather than unrelated style data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn spacing_preserves_base_color() {
    check(
        |f| ("dimension.space", json!({"base":f.dim,"ids":[f.attached_dim],"spacing":12})),
        |f| vec![("object.move", json!({"ids":[f.dim],"delta":[0,5]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.dim],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn spacing_noop_preserves_base_geometry() {
    check(
        |f| ("dimension.space", json!({"base":f.dim,"ids":[f.dim],"spacing":12})),
        |f| vec![("object.delete", json!({"ids":[f.dim]}))],
        |f| vec![("object.move", json!({"ids":[f.dim],"delta":[0,5]}))],
    )
    .await;
}
