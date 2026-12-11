//! Independent writer necessity controls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_current_dimension_style_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("dimensionStyle.setCurrent", json!({"name":"Standard"})),
        |_| vec![("dimensionStyle.open", json!({"name":"Standard","textHeight":8,"current":false}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"radius":7}))],
    )
    .await;
}

/// The DIM* variables are each person's own (kdm_model::is_current_var): a colleague's DIMASZ is
/// theirs, so my DIMSTYLE current, which sets my DIM* variables to the style's, applies over it;
/// the saved file carries mine (the style's 2.5 where my drawing has DIMASZ, none where it has
/// not), never the colleague's 3, and the colleague's unrelated move.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_current_dimension_style_after_a_colleagues_variable_is_refused() {
    for present in [false, true] {
        let f = Fixture::new();
        if present {
            f.colleague(&[("variable.set", json!({"name":"DIMASZ","value":2.0}))]);
        }
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        f.colleague(&[("variable.set", json!({"name":"DIMASZ","value":3})), ("object.move", json!({"ids":[f.circle],"delta":[1,0]}))]);
        f.refused(basis, json!([{"command":"dimensionStyle.setCurrent","params":{"name":"ISO-25"}}]), "dimensionStyle.setCurrent").await;
        f.kits.shutdown().await;
    }
}
