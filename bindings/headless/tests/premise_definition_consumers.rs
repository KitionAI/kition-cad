//! Definition consumers hold the inputs used by their native result.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use kition_cad_doc::EntityKind;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use serde_json::json;

#[allow(dead_code)]
async fn definition_input(command: &str) {
    definition_input_as(command, None).await;
}

/// [`definition_input`]'s setup; with `refused`, the agent's write is refused, the message holding it.
async fn definition_input_as(command: &str, refused: Option<&str>) {
    for outside in [false, true] {
        for refuse in [false, true] {
            let f = Fixture::new();
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            let observed = f.disk();
            let drawing = kition_cad_io::read(&observed, FILE).unwrap();
            let member = drawing
                .block("Marker")
                .unwrap()
                .entities
                .iter()
                .find(|e| {
                    if command == "attribute.sync" && refuse {
                        matches!(e.kind, EntityKind::AttDef(_))
                    } else {
                        matches!(e.kind, EntityKind::Line(_))
                    }
                })
                .unwrap();
            let mut changed = (**member).clone();
            let (field, value) = if command == "multileader.add" && !refuse {
                changed.common.color = serde_json::from_value(json!({"index":5})).unwrap();
                ("common", serde_json::to_value(&changed.common).unwrap())
            } else {
                match &mut changed.kind {
                    EntityKind::Line(line) => line.b.x += 100.0,
                    EntityKind::AttDef(att) => att.text.height += 8.0,
                    _ => panic!("fixture member kind"),
                }
                ("kind", serde_json::to_value(&changed.kind).unwrap())
            };
            if outside {
                f.rewrite(|d| {
                    std::sync::Arc::make_mut(d.blocks.get_mut("Marker").unwrap()).entities.modify(member.handle, |e| *e = changed.clone());
                });
            } else {
                tools::call_as_environment(
                    &f.kits,
                    "cad_batch",
                    &json!({"path":FILE,"ops":[{"op":"set","target":format!("entity:{}", member.handle.hex()),"field":field,"value":value}]}),
                    CallOptions::default(),
                    "colleague",
                )
                .await
                .unwrap()
                .unwrap();
            }
            let before = f.disk();
            assert_ne!(observed, before, "the colleague must save the change");
            let params = if command == "attribute.sync" { json!({"name":"Marker"}) } else { json!({"points":[[0,0],[10,10]],"block":"Marker"}) };
            if let Some(says) = refused {
                // A command or form kept for a person: refused, naming the kept way.
                f.refused_saying(basis, json!([{"command":command,"params":params}]), says).await;
                f.kits.shutdown().await;
                continue;
            }
            let mut oracle = CadDocument::open(FILE, &before).unwrap();
            oracle.execute(command, params.clone()).unwrap();
            let expected = kition_cad_io::read(&oracle.save(Some(FILE)).unwrap(), FILE).unwrap();
            let answer = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await;
            if refuse {
                let error = answer.expect_err("the block input used by the native result changed");
                assert_eq!(error["error"]["code"], "conflict", "{error}");
                assert_eq!(before, f.disk());
            } else {
                answer.unwrap_or_else(|e| panic!("{command} outside={outside}: unrelated block input must apply: {e}"));
                assert_eq!(content(&kition_cad_io::read(&f.disk(), FILE).unwrap()), content(&expected));
            }
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_attribute_sync_is_refused_whatever_block_input_changed() {
    definition_input_as("attribute.sync", Some(&kept_way("attribute.sync"))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_multileader_with_a_block_is_refused_whatever_block_input_changed() {
    definition_input_as("multileader.add", Some("has no parameter")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_multileader_with_a_block_is_refused_as_not_a_parameter() {
    refused_with_setup(
        |_| vec![("multileader.add", json!({"points":[[0,0],[10,10]],"block":"Marker"}))],
        |_| vec![("layer.set", json!({"name":"Secondary","on":false}))],
        |_| vec![("layer.set", json!({"name":"Secondary","locked":true}))],
        |f| vec![("block.addDialog", json!({"name":"Marker","ids":[f.joined],"base":[0,0],"keep":"retain"}))],
        Some("has no parameter"),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_attribute_sync_after_a_lock_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("attribute.sync", json!({"name":"Marker"})),
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
        |f| vec![("object.setProperties", json!({"ids":[f.insert],"color":{"index":5}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_gradient_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("hatch.addGradient", json!({"ids":[f.rect],"angle":0})),
        |f| vec![("object.move", json!({"ids":[f.rect],"delta":[1,0]}))],
        |f| vec![("variable.set", json!({"name":"HPNAME","value":"SOLID"})), ("object.setProperties", json!({"ids":[f.text],"color":{"index":5}}))],
    )
    .await;
}
