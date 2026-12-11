//! Independent writer necessity controls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn lock_conflicts_for_discarded_join_sources() {
    for command in ["object.join", "polyline.edit"] {
        check(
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
async fn lock_conflicts_for_field_writes() {
    for command in ["object.set", "dimension.override", "attribute.edit"] {
        check(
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
    let error =
        f.call("run", json!({"basis":basis,"steps":[{"command":"object.move","params":{"ids":[typed(&f.line)],"delta":[2,3]}}]})).await.unwrap_err();
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert_eq!(f.disk(), before);
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn find_holds_both_matching_words_and_lock_eligibility() {
    check(
        |_| ("edit.replace", json!({"text":"Before","replacement":"After","all":true})),
        |f| vec![("text.edit", json!({"id":f.text,"text":"Before colleague"}))],
        |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
    )
    .await;
}
