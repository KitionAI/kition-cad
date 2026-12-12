//! Referenced definitions consume shape/base, not descriptions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use serde_json::{Value, json};
use std::sync::Arc;

/// The block Marker's id, as an agent names it.
fn marker(f: &Fixture) -> Value {
    let d = kition_cad_io::read(&f.disk(), FILE).unwrap();
    json!(format!("block:{}", d.record_id("block", "Marker", 0).unwrap()))
}

#[allow(dead_code)]
async fn definition(write: impl Fn(&Fixture) -> (&'static str, Value)) {
    definition_as(write, false).await;
}

/// [`definition`]'s setup; with `refused`, the agent's write (a command kept for a person) is
/// refused naming the kept way.
async fn definition_as(write: impl Fn(&Fixture) -> (&'static str, Value), refused: bool) {
    for outside in [false, true] {
        for refuse in [false, true] {
            let f = Fixture::new();
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            let observed = f.disk();
            let d = kition_cad_io::read(&observed, FILE).unwrap();
            let id = format!("block:{}", d.record_id("block", "Marker", 0).unwrap());
            let mut block = (**d.block("Marker").unwrap()).clone();
            if refuse {
                block.base.x += 1.0;
            } else {
                block.description = "Colleague".into();
            }
            if outside {
                f.rewrite(|d| {
                    *Arc::make_mut(d.blocks.get_mut("Marker").unwrap()) = block.clone();
                });
            } else {
                tools::call_as_environment(
                    &f.kits,
                    "cad_batch",
                    &json!({"path":FILE,"ops":[{"op":"set","target":id,"field":"data","value":block}]}),
                    CallOptions::default(),
                    "colleague",
                )
                .await
                .unwrap()
                .unwrap();
            }
            let before = f.disk();
            assert!(observed != before, "the independent definition writer must save");
            let (command, params) = write(&f);
            if refused {
                f.refused(basis, json!([{"command":command,"params":params}]), command).await;
                f.kits.shutdown().await;
                continue;
            }
            let expected = if refuse {
                None
            } else {
                let mut oracle = CadDocument::open(FILE, &before).unwrap();
                run_as_agent(&mut oracle, command, params.clone()).unwrap();
                Some(kition_cad_io::read(&oracle.save(Some(FILE)).unwrap(), FILE).unwrap())
            };
            let answer = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await;
            if refuse {
                let error = answer.expect_err("changed definition base is necessary");
                assert_eq!(error["error"]["code"], "conflict", "{error}");
                assert_eq!(before, f.disk());
            } else {
                answer.unwrap_or_else(|e| panic!("{command}, outside={outside}: unrelated description must merge: {e}"));
                assert_eq!(content(&kition_cad_io::read(&f.disk(), FILE).unwrap()), content(expected.as_ref().unwrap()));
            }
            f.kits.shutdown().await;
        }
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn definition_insert_preserves_description() {
    definition(|f| ("block.insert", json!({"block":marker(f),"at":{"x":700,"y":0}}))).await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_divide_by_blocks_is_refused_naming_the_kept_way() {
    definition_as(|f| ("point.divide", json!({"id":f.line,"segments":3,"block":"Marker"})), true).await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_nested_copy_is_refused_naming_edit_duplicate() {
    definition_as(|f| ("object.copyNested", json!({"id":f.insert,"delta":[0,20]})), true).await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_nested_copy_of_a_reference_is_refused_naming_edit_duplicate() {
    refused_to_agent(
        |f| ("object.copyNested", json!({"id":f.insert,"delta":[0,20]})),
        |f| vec![("object.move", json!({"ids":[f.insert],"delta":[1,0]}))],
        |f| vec![("attribute.edit", json!({"id":f.insert,"values":{"CODE":"Colleague"}}))],
    )
    .await;
}
