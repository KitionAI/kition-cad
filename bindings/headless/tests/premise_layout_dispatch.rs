//! The bracketed LAYOUT set wrapper preserves its editor state.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_manage_set_is_refused_after_a_page_setup() {
    refused_to_agent(
        |_| ("layout.manage", json!({"option":"set","name":"Layout1"})),
        |_| vec![("layout.delete", json!({"name":"Layout1"}))],
        |_| vec![("plot.pageSetup", json!({"layout":"Layout1","width":300,"height":200}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_manage_set_is_refused_after_another_layouts_rename() {
    refused_to_agent(
        |_| ("layout.manage", json!({"option":"set","name":"Layout1"})),
        |_| vec![("layout.delete", json!({"name":"Layout1"}))],
        |_| vec![("layout.rename", json!({"from":"Layout2","to":"Other"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_manage_set_is_refused_after_a_case_rename() {
    refused_to_agent(
        |_| ("layout.manage", json!({"option":"set","name":"Layout1"})),
        |_| vec![("layout.delete", json!({"name":"Layout1"}))],
        |_| vec![("layout.rename", json!({"from":"Layout1","to":"LAYOUT1"}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_manage_set_to_model_space_is_refused_naming_the_kept_way() {
    for params in [json!({"option":"set"}), json!({"option":"set","name":"Model"})] {
        program_refused_to_agent(
            |f| vec![("layout.manage", params.clone()), ("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
            |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":1}}))],
            |_| vec![("layout.delete", json!({"name":"Layout2"}))],
        )
        .await;
    }
}
