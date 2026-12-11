//! FIND membership and following writes must remain distinct.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;

#[allow(dead_code)]
async fn following_write(geometry: bool) {
    following_write_as(geometry, false).await;
}

/// [`following_write`]'s setup; with `refused`, the agent's find (a command kept for a person) is
/// refused naming the kept way.
async fn following_write_as(geometry: bool, refused: bool) {
    for outside in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let change = if geometry {
            ("object.move", json!({"ids":[f.text],"delta":[1,0]}))
        } else {
            ("text.edit", json!({"id":f.text,"text":"Before colleague"}))
        };
        if outside {
            f.colleague(&[change]);
        } else {
            f.person_on_the_server(&[change]).await;
        }
        let before = f.disk();
        let step = if geometry {
            json!({"command":"object.move","params":{"delta":[0,5]}})
        } else {
            json!({"command":"text.edit","params":{"text":"Mine"}})
        };
        if refused {
            f.refused(basis, json!([{"command":"edit.find","params":{"text":"Before"}},step]), "edit.find").await;
            f.kits.shutdown().await;
            continue;
        }
        let answer = f.call("run", json!({"basis":basis,"steps":[{"command":"edit.find","params":{"text":"Before"}},step]})).await;
        if let Ok(out) = &answer {
            println!("unexpected applied follower, geometry={geometry}, outside={outside}: {}", out["completed"]);
            assert!(
                content(&kition_cad_io::read(&before, FILE).unwrap()) != content(&kition_cad_io::read(&f.disk(), FILE).unwrap()),
                "the unexpectedly accepted follower must really change drawing content"
            );
        }
        assert!(answer.is_err(), "FIND then a dependent writer must refuse; geometry={geometry}, outside={outside}");
        assert_eq!(answer.unwrap_err()["error"]["code"], "conflict");
        assert_eq!(before, f.disk());
        f.kits.shutdown().await;
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_find_then_text_edit_is_refused_naming_the_kept_way() {
    following_write_as(false, true).await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_find_then_move_of_the_found_is_refused_naming_the_kept_way() {
    following_write_as(true, true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_find_then_move_after_an_unrelated_edit_is_refused_naming_the_kept_way() {
    program_refused_to_agent(
        |_| vec![("edit.find", json!({"text":"Before"})), ("object.move", json!({"delta":[0,5]}))],
        |f| vec![("object.move", json!({"ids":[f.text],"delta":[1,0]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}
