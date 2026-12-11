//! Dimension assignment classes and unrelated-field controls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_override_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.override", json!({"ids":[f.dim],"arrowSize":4})),
        |f| vec![("dimension.override", json!({"ids":[f.dim],"arrowSize":8}))],
        |f| vec![("dimension.override", json!({"ids":[f.dim],"textHeight":8}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_text_justification_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.textLeft", json!({"ids":[f.dim]})),
        |f| vec![("dimension.textRight", json!({"ids":[f.dim]}))],
        |f| vec![("dimension.override", json!({"ids":[f.dim],"arrowSize":8}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_flatten_is_refused_naming_the_kept_way() {
    for relevant in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let h = kition_cad_doc::Handle::parse_hex(f.circle.as_str().unwrap()).unwrap();
        f.rewrite(|d| {
            d.modify_entity(h, |e| {
                if let kition_cad_doc::EntityKind::Circle(c) = &mut e.kind {
                    if relevant {
                        c.center.z = 4.0;
                    } else {
                        c.center.x += 1.0;
                    }
                }
            })
            .unwrap();
        });
        f.refused(basis, json!([{"command":"object.flatten","params":{"ids":[f.circle]}}]), "object.flatten").await;
        f.kits.shutdown().await;
    }
}
