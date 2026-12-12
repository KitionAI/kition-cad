//! Scan dependencies with an independent writer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};
fn result_kind(bytes: &[u8], command: &str) -> Value {
    let mut doc = CadDocument::open(FILE, bytes).unwrap();
    let result = doc.execute(command, json!({"points":[[100,100]]})).unwrap();
    let id = result.get("id").unwrap_or(&result["ids"][0]).as_str().unwrap();
    let h = kition_cad_doc::Handle::parse_hex(id).unwrap();
    let d = kition_cad_io::read(&doc.save(Some(FILE)).unwrap(), FILE).unwrap();
    serde_json::to_value(&d.entity(h).unwrap().kind).unwrap()
}

#[allow(dead_code)]
async fn boundary_tolerance(command: &'static str) {
    boundary_tolerance_as(command, None).await;
}

/// [`boundary_tolerance`]'s setup; with `refused`, the agent's write is refused, the message holding it.
async fn boundary_tolerance_as(command: &'static str, refused: Option<&str>) {
    for relevant in [false, true] {
        let f = Fixture::new();
        let observed = f.disk();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        f.colleague(&[if relevant {
            ("line.add", json!({"points":[[10000,10000],[20000,20000]]}))
        } else {
            ("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))
        }]);
        let before = f.disk();
        if relevant {
            assert_ne!(result_kind(&observed, command), result_kind(&before, command), "the changed extents must actually change the output loops");
        }
        if let Some(says) = refused {
            f.refused_saying(basis, json!([{"command":command,"params":{"points":[[100,100]]}}]), says).await;
            f.kits.shutdown().await;
            continue;
        }
        let answer = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":{"points":[{"x":100,"y":100}]}}]})).await;
        if relevant {
            assert_eq!(
                answer.err().map(|e| e["error"]["code"].clone()),
                Some(json!("conflict")),
                "{command}: changed extents alter the boundary tolerance"
            );
            assert_eq!(f.disk(), before);
        } else {
            answer.unwrap_or_else(|e| panic!("{command}: {e}"));
            let d = kition_cad_io::read(&f.disk(), FILE).unwrap();
            assert!(d.model.len() > kition_cad_io::read(&before, FILE).unwrap().model.len());
        }
        f.kits.shutdown().await;
    }
}
#[allow(unused_macros)]
macro_rules! probe {
    ($name:ident, $command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            boundary_tolerance($command).await;
        }
    };
}
/// A command or form kept for a person: the agent's write is refused, the message holding `$says`.
macro_rules! refused_probe {
    ($name:ident, $command:literal, $says:expr) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            boundary_tolerance_as($command, Some($says)).await;
        }
    };
}
refused_probe!(an_agents_boundary_by_a_pick_is_refused_naming_polyline_add, "boundary.add", &kept_way("boundary.add"));
refused_probe!(an_agents_hatch_by_a_pick_is_refused_as_not_a_parameter, "hatch.add", "has no parameter `points`");
refused_probe!(an_agents_gradient_by_a_pick_is_refused_naming_object_set, "hatch.addGradient", &kept_way("hatch.addGradient"));

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layer_state_save_is_refused_naming_layer_set() {
    refused_to_agent(
        |_| ("layerState.save", json!({"name":"Mine"})),
        |_| vec![("layerState.save", json!({"name":"Mine"}))],
        |_| vec![("layerState.save", json!({"name":"Other"}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn point_dimension_scans_follow_new_sources_and_allow_unrelated_properties() {
    check(
        |_| ("dimension.add", json!({"type":"linear","p1":{"x":700,"y":700},"p2":{"x":710,"y":700},"at":{"x":705,"y":690}})),
        |_| vec![("line.add", json!({"points":[[700,700],[710,700]]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_replace_all_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("edit.replace", json!({"text":"Before","replacement":"Mine","all":true})),
        |f| vec![("text.edit", json!({"id":f.text,"text":"Before colleague"}))],
        |f| vec![("attribute.edit", json!({"id":f.insert,"values":{"CODE":"Kept"}}))],
    )
    .await;
}
