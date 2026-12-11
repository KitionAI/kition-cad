//! Session variables are distinct from same-named DXF header data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_session_variable_is_refused_naming_the_kept_way() {
    for outside in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let observed = f.disk();
        let mut d = kition_cad_io::read(&observed, FILE).unwrap();
        d.header.set_i64("ORTHOMODE", 1);
        if outside {
            f.rewrite(|d| d.header.set_i64("ORTHOMODE", 1));
        } else {
            kition_kits::tools::call_as_environment(&f.kits, "cad_batch", &json!({"path":FILE,"ops":[{"op":"map.set","target":"drawing","field":"header","key":"ORTHOMODE","value":d.header.get("ORTHOMODE")}]}),kition_kits::tools::CallOptions::default(),"colleague").await.unwrap().unwrap();
        }
        let before = f.disk();
        assert!(before != observed);
        f.refused(basis, json!([{"command":"variable.set","params":{"name":"ORTHOMODE","value":0}}]), "variable.set").await;
        let actual = kition_cad_io::read(&f.disk(), FILE).unwrap();
        assert_eq!(actual.header.i64("ORTHOMODE", 0), 1, "the colleague's header is preserved");
        f.kits.shutdown().await;
    }
}
