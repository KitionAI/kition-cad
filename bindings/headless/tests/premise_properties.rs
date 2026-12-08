//! A common property does not invoke the geometry solver.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn common_color_preserves_new_constraint_but_holds_written_color() {
    check(
        |f| ("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}})),
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":1}}))],
        |f| vec![("constraint.fix", json!({"id1":f.circle}))],
    )
    .await;
}
