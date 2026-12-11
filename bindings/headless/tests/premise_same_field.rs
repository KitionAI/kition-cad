//! Same-field decision, with independent file writers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/writers.rs"]
mod common;
use common::*;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::json;

async fn written_field(command: &'static str, refused: bool) {
    let write = |f: &Fixture| match command {
        "text.edit" => (command, json!({"id":f.text,"text":"Mine"})),
        "attribute.edit" => (command, json!({"id":typed(&f.insert),"values":{"CODE":"Mine"}})),
        "plot.style" => (command, json!({"ids":[f.circle],"name":"ByLayer"})),
        "layer.changeToCurrent" => (command, json!({"ids":[f.circle]})),
        "object.matchProperties" => (command, json!({"source":f.line,"ids":[f.circle]})),
        "table.set" => (command, json!({"id":typed(&f.table),"row":1,"col":1,"text":"Mine"})),
        _ => panic!("command"),
    };
    let necessary = |f: &Fixture| match command {
        "text.edit" => vec![(command, json!({"id":f.text,"text":"Colleague"}))],
        "attribute.edit" => vec![(command, json!({"id":f.insert,"values":{"CODE":"Colleague"}}))],
        "plot.style" => vec![(command, json!({"ids":[f.circle],"name":"Normal"}))],
        "layer.changeToCurrent" => vec![("object.setProperties", json!({"ids":[f.circle],"layer":"Secondary"}))],
        "object.matchProperties" => vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
        "table.set" => vec![(command, json!({"id":f.table,"row":1,"col":1,"text":"Colleague"}))],
        _ => panic!("command"),
    };
    let unrelated = |f: &Fixture| match command {
        "text.edit" => vec![("object.setProperties", json!({"ids":[f.text],"height":6}))],
        "attribute.edit" => vec![("object.move", json!({"ids":[f.insert],"delta":[1,0]}))],
        "table.set" => vec![(command, json!({"id":f.table,"row":2,"col":2,"text":"Kept"}))],
        _ => vec![("object.setProperties", json!({"ids":[f.circle],"radius":7}))],
    };
    if refused {
        refused_to_agent(write, necessary, unrelated).await;
    } else {
        check(write, necessary, unrelated).await;
    }
}

macro_rules! probe {
    ($name:ident, $command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            written_field($command, false).await;
        }
    };
}
/// A command kept for a person: the agent's write is refused naming the kept way.
macro_rules! refused_probe {
    ($name:ident, $command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            written_field($command, true).await;
        }
    };
}
refused_probe!(an_agents_text_edit_is_refused_naming_object_set, "text.edit");
probe!(attribute_same_field, "attribute.edit");
refused_probe!(an_agents_plot_style_is_refused_naming_the_kept_way, "plot.style");
refused_probe!(an_agents_change_to_the_current_layer_is_refused_naming_the_kept_way, "layer.changeToCurrent");
refused_probe!(an_agents_match_properties_is_refused_naming_object_set, "object.matchProperties");
probe!(table_text_same_field, "table.set");

async fn current_setting(command: &'static str, refused: bool) {
    let write = |f: &Fixture| match command {
        "attribute.display" => (command, json!({"mode":"on"})),
        "layer.setCurrent" => (command, json!({"name":"Editable"})),
        _ => (command, json!({"ids":[f.line]})),
    };
    let necessary = |_: &Fixture| match command {
        "attribute.display" => vec![("attribute.display", json!({"mode":"off"}))],
        _ => vec![("layer.setCurrent", json!({"name":"Secondary"}))],
    };
    let unrelated = |f: &Fixture| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))];
    if refused {
        refused_to_agent(write, necessary, unrelated).await;
    } else {
        check(write, necessary, unrelated).await;
    }
}
#[allow(unused_macros)]
macro_rules! current_probe {
    ($name:ident,$command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            current_setting($command, false).await;
        }
    };
}
/// A setting kept for a person: the agent's write is refused naming the kept way.
macro_rules! refused_current_probe {
    ($name:ident,$command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            current_setting($command, true).await;
        }
    };
}
refused_current_probe!(an_agents_attribute_display_is_refused_naming_the_kept_way, "attribute.display");

/// The current layer is each person's own: after a colleague made Secondary their current layer
/// (or made an unrelated change), my command setting my current layer applies, and the saved file
/// is the colleague's with my command run on it (my current layer in it).
async fn my_current_layer(command: &'static str, refused: bool) {
    for colleague_current in [true, false] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let colleague = if colleague_current {
            vec![("layer.setCurrent", json!({"name":"Secondary"}))]
        } else {
            vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))]
        };
        f.colleague(&colleague);
        let before = f.disk();
        let params = match command {
            "layer.setCurrent" => json!({"name":"Editable"}),
            _ => json!({"ids":[f.line]}),
        };
        if refused {
            // A command kept for a person: refused naming the kept way, the file as it was.
            f.refused(basis, json!([{"command":command,"params":params}]), command).await;
            f.kits.shutdown().await;
            continue;
        }
        let mut oracle = CadDocument::open(FILE, &before).unwrap();
        oracle.execute(command, params.clone()).unwrap_or_else(|e| panic!("oracle {command}: {e}"));
        let expected = kition_cad_io::read(&oracle.save(Some(FILE)).unwrap(), FILE).unwrap();
        f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]}))
            .await
            .unwrap_or_else(|e| panic!("{command} after {colleague:?} must apply: {e}"));
        let actual = kition_cad_io::read(&f.disk(), FILE).unwrap();
        assert_eq!(content(&actual), content(&expected), "{command}: saved result");
        assert_eq!(actual.header.str("CLAYER", "?"), "Editable", "{command}: my current layer is saved");
        f.kits.shutdown().await;
    }
}
#[allow(unused_macros)]
macro_rules! my_current_layer_probe {
    ($name:ident,$command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            my_current_layer($command, false).await;
        }
    };
}
/// The current layer is the person's own (R5): an agent's command setting it is refused naming the
/// kept way.
macro_rules! refused_current_layer_probe {
    ($name:ident,$command:literal) => {
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            my_current_layer($command, true).await;
        }
    };
}
refused_current_layer_probe!(an_agents_set_current_layer_is_refused_naming_the_kept_way, "layer.setCurrent");
refused_current_layer_probe!(an_agents_make_object_layer_current_is_refused_naming_the_kept_way, "layer.makeObjectCurrent");
refused_current_layer_probe!(an_agents_layer_isolate_is_refused_naming_layer_set, "layer.isolate");

/// `own`: the variable is each person's own (kdm_model::is_current_var), so a colleague's value is
/// theirs and my write applies; otherwise it is the drawing's, and replacing it holds the value I
/// observed.
#[allow(dead_code)]
async fn injected_header(command: &str, variable: &str, code: &str, value: &str, params: serde_json::Value, own: bool) {
    injected_header_as(command, variable, code, value, params, own, None).await;
}

/// [`injected_header`]'s setup; with `refused`, the agent's write is refused (the message holds
/// `refused`) and the file stays as it was.
async fn injected_header_as(command: &str, variable: &str, code: &str, value: &str, params: serde_json::Value, own: bool, refused: Option<&str>) {
    for relevant in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        if relevant {
            // The writer does not round-trip these header variables. A separate file
            // writer supplies the real header instead; verify it survived parsing.
            let before = String::from_utf8(f.disk()).unwrap();
            let mut lines: Vec<_> = before.lines().collect();
            let at = lines.iter().position(|line| line.trim() == "ENDSEC").unwrap() - 1;
            let key = format!("${variable}");
            lines.splice(at..at, ["9", key.as_str(), code, value]);
            let after = lines.join("\n") + "\n";
            assert_ne!(before, after);
            std::fs::write(f.path(), after).unwrap();
            let d = kition_cad_io::read(&f.disk(), FILE).unwrap();
            assert!(d.header.get(variable).is_some(), "{variable} is a real saved colleague change");
        } else {
            f.colleague(&[("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))]);
        }
        let before = f.disk();
        let answer = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await;
        if let Some(says) = refused {
            let error = answer.expect_err("refused to an agent");
            assert!(error.to_string().contains(says), "{command}: the refusal names the kept way: {error}");
            assert_eq!(f.disk(), before, "a refused call changes nothing");
            f.kits.shutdown().await;
            continue;
        }
        if relevant && !own {
            assert_eq!(answer.err().map(|e| e["error"]["code"].clone()), Some(json!("conflict")));
            assert_eq!(f.disk(), before);
        } else {
            answer.unwrap();
        }
        if relevant && own {
            let d = kition_cad_io::read(&f.disk(), FILE).unwrap();
            let colleague: f64 = value.parse().unwrap();
            assert_ne!(
                d.header.get(variable).and_then(kition_cad_doc::HVal::as_f64),
                Some(colleague),
                "the file never carries the colleague's {variable}"
            );
        }
        f.kits.shutdown().await;
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_circle_by_diameter_is_refused_naming_circle_add() {
    injected_header_as(
        "circle.addCenterDiameter",
        "CIRCLERAD",
        "40",
        "6",
        json!({"center":[750,0],"diameter":10}),
        true,
        Some(&kept_way("circle.addCenterDiameter")),
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_wipeout_frame_setting_is_refused_as_not_a_member() {
    injected_header_as("wipeout.add", "WIPEOUTFRAME", "70", "1", json!({"frames":"off"}), false, Some("frames")).await;
}
