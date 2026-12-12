//! Independent writer necessity controls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn lock_conflicts_for_discarded_join_sources_and_an_agents_polyline_edit_is_refused() {
    for command in ["object.join", "polyline.edit"] {
        check_or_refused(
            command == "polyline.edit",
            |f| {
                (
                    command,
                    if command == "object.join" {
                        json!({"ids":[typed(&f.line),typed(&f.joined)]})
                    } else {
                        json!({"id":f.line,"option":"join","joinIds":[f.joined]})
                    },
                )
            },
            |_| vec![("layer.set", json!({"name":"Secondary","locked":true}))],
            |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lock_conflicts_for_field_writes_and_an_agents_dimension_override_is_refused() {
    for command in ["object.set", "dimension.override", "attribute.edit"] {
        check_or_refused(
            command == "dimension.override",
            |f| {
                (
                    command,
                    match command {
                        "object.set" => json!({"ids":[typed(&f.line)],"color":{"index":1}}),
                        "dimension.override" => json!({"ids":[f.dim],"arrowSize":8}),
                        _ => json!({"id":typed(&f.insert),"values":{"CODE":"After"}}),
                    },
                )
            },
            |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
            |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn locks_of_solver_neighbours_are_guarded() {
    let f = Fixture::new();
    f.colleague(&[("constraint.coincident", json!({"id1":f.line,"p1":"end","id2":f.joined,"p2":"start"}))]);
    let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
    f.colleague(&[("layer.set", json!({"name":"Secondary","locked":true}))]);
    let before = f.disk();
    let error = f
        .call("run", json!({"basis":basis,"steps":[{"command":"object.move","params":{"ids":[typed(&f.line)],"delta":{"x":2,"y":3}}}]}))
        .await
        .unwrap_err();
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert_eq!(f.disk(), before);
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_find_and_replace_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("edit.replace", json!({"text":"Before","replacement":"After","all":true})),
        |f| vec![("text.edit", json!({"id":f.text,"text":"Before colleague"}))],
        |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
    )
    .await;
}
