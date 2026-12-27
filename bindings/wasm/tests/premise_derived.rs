//! Computed guard facts must be described so same-server receipts refresh them.
#![allow(clippy::unwrap_used, clippy::panic)]
use kition_cad_kit::CadDocument;
use kition_kit::{KitDocument, session::model::Exchange};
use serde_json::json;

#[test]
fn drawing_and_layout_answer_their_facts_once_per_id() {
    let d = CadDocument::create("Plan.dxf", 420, 297).unwrap();
    let names = ["dimSync", "memberOrder", "selection", "chspaceViewport"].map(str::to_owned);
    let rows = d.derived(&[json!("drawing"), json!("layout:Layout1")], &names).unwrap();
    assert_eq!(rows.len(), 2);
    let drawing = rows.iter().find(|r| r.id == "drawing").unwrap();
    assert_eq!(drawing.values["dimSync"]["DIMSCALE"], "real");
    let layout = rows.iter().find(|r| r.id == "layout:Layout1").unwrap();
    assert_eq!(json!(layout.values), json!({"memberOrder": [], "selection": [], "chspaceViewport": null}));
}

#[test]
fn every_computed_guard_fact_has_a_model_declaration() {
    let mut d = CadDocument::create("Plan.dxf", 420, 297).unwrap();
    d.execute("line.add", json!({"points":[[0,0],[10,0]]})).unwrap();
    let schema = Exchange::new().describe(&mut d).unwrap();
    let mut missing = Vec::new();
    for fact in d.derived(&[], &[]).unwrap() {
        let id = fact.id.as_str().unwrap();
        let ty = match id.split(':').next().unwrap() {
            "drawing" => "Drawing",
            "layout" => "Layout",
            "block" => "Block",
            "layer" => "Layer",
            "textstyle" => "TextStyle",
            "dimstyle" => "DimStyle",
            _ => "Entity",
        };
        for name in fact.values.keys() {
            if schema["types"][ty]["derived"].get(name).is_none() {
                missing.push(format!("{ty}.{name}"));
            }
        }
    }
    assert!(missing.is_empty(), "computed premises absent from the description: {missing:?}");
}
