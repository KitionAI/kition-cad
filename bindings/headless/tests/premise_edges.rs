//! An explicit cutter must remain in the space whose scan consumes it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use kition_cad_doc::{EntityKind, Handle, Space};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_trim_by_a_pick_is_refused_naming_the_kept_way() {
    for relevant in [true, false] {
        let f = Fixture::new();
        let edge = Handle::parse_hex(f.joined.as_str().unwrap()).unwrap();
        f.rewrite(|d| {
            d.modify_entity(edge, |e| {
                if let EntityKind::Line(l) = &mut e.kind {
                    l.a.x = 50.0;
                    l.a.y = -10.0;
                    l.b.x = 50.0;
                    l.b.y = 10.0;
                }
            })
            .unwrap();
        });
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let moved = if relevant { edge } else { Handle::parse_hex(f.circle.as_str().unwrap()).unwrap() };
        f.rewrite(|d| {
            let e = d.remove_entity(moved).unwrap();
            d.space_mut(&Space::Paper("Layout1".into())).unwrap().push(e.as_ref().clone());
        });
        let params = json!({"id":f.line,"pick":[75,0],"edges":[f.joined],"mode":"quick"});
        f.refused(basis, json!([{"command":"object.trim","params":params}]), "object.trim").await;
        f.kits.shutdown().await;
    }
}
