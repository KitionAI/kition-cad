//! Behavioral witnesses for corrections found in the remaining blind rows.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "premises/merge.rs"]
mod common;
use common::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn new_layers_hold_the_observed_name_gap() {
    check(
        |_| ("layer.add", json!({"name":"Taken"})),
        |_| vec![("layer.add", json!({"name":"Taken"}))],
        |_| vec![("layer.add", json!({"name":"Other"}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn group_creation_holds_the_destination_gap_and_an_agents_group_rename_is_refused() {
    for rename in [false, true] {
        check_or_refused(
            rename,
            |f| {
                if rename {
                    ("group.edit", json!({"name":"Group","rename":"Taken"}))
                } else {
                    ("arrange.group", json!({"name":"Taken","ids":[typed(&f.line)]}))
                }
            },
            |f| vec![("arrange.group", json!({"name":"Taken","ids":[f.circle]}))],
            |f| vec![("arrange.group", json!({"name":"Other","ids":[f.circle]}))],
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn record_renames_hold_destination_names_within_their_type_and_an_agents_layer_state_rename_is_refused() {
    for command in ["layer.set", "layout.rename", "textStyle.rename", "dimensionStyle.rename", "layerState.rename"] {
        check_or_refused_with_setup(
            command == "layerState.rename",
            |_| match command {
                "layer.set" => (command, json!({"id":"layer:Editable","name":"Taken"})),
                "layout.rename" => (command, json!({"id":"layout:Layout1","name":"Taken"})),
                "textStyle.rename" => ("textStyle.set", json!({"id":"textStyle:Source","name":"Taken"})),
                "dimensionStyle.rename" => ("dimensionStyle.set", json!({"id":"dimStyle:Source","name":"Taken"})),
                _ => (command, json!({"from":"Source","to":"Taken"})),
            },
            |_| {
                vec![match command {
                    "layer.set" => ("layer.add", json!({"name":"Taken"})),
                    "layout.rename" => ("layout.add", json!({"name":"Taken","viewport":false})),
                    "textStyle.rename" => ("textStyle.open", json!({"name":"Taken","current":false})),
                    "dimensionStyle.rename" => ("dimensionStyle.open", json!({"name":"Taken","current":false})),
                    _ => ("layerState.save", json!({"name":"Taken"})),
                }]
            },
            |_| vec![("layer.add", json!({"name":"Other"}))],
            |_| match command {
                "textStyle.rename" => vec![("textStyle.open", json!({"name":"Source","current":false}))],
                "dimensionStyle.rename" => vec![("dimensionStyle.open", json!({"name":"Source","current":false}))],
                "layerState.rename" => vec![("layerState.save", json!({"name":"Source"}))],
                _ => vec![],
            },
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layout_without_a_name_is_refused_and_an_implicit_group_name_holds_the_first_free_candidate() {
    refused_to_agent_as(
        |_| ("layout.add", json!({})),
        |_| vec![("layout.rename", json!({"from":"Layout1","to":"Renamed"}))],
        |_| vec![("group.edit", json!({"name":"Group","rename":"Other"}))],
        "`name` is required",
    )
    .await;
    check(
        |f| ("arrange.group", json!({"ids":[typed(&f.line)]})),
        |f| vec![("arrange.group", json!({"ids":[f.circle]}))],
        |f| vec![("arrange.group", json!({"name":"Other","ids":[f.circle]}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_command_line_assignment_is_refused_naming_the_kept_way() {
    for text in ["ltscale {\"scale\":2}", "LTS {\"scale\":2}"] {
        refused_to_agent(
            |_| ("command.runLine", json!({"text":text})),
            |_| vec![("property.linetypeScale", json!({"scale":3}))],
            |_| vec![("file.setUnits", json!({"insunits":1}))],
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_paste_as_block_is_refused_naming_edit_duplicate() {
    let f = Fixture::new();
    let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
    f.colleague(&[("property.color", json!({"color":{"index":1}}))]);
    f.refused(basis, json!([{"command":"edit.pasteAsBlock","params":{"at":[0,0]}}]), "edit.pasteAsBlock").await;
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn radius_is_assigned_even_by_a_move_and_an_agents_grip_edit_is_refused() {
    for command in ["object.move", "grip.move", "grip.rotate", "grip.mirror"] {
        check_or_refused(
            command != "object.move",
            |f| {
                (
                    command,
                    match command {
                        "object.move" => json!({"ids":[typed(&f.circle)],"delta":{"x":1,"y":0}}),
                        "grip.move" => json!({"ids":[f.circle],"base":[100,100],"to":[101,100],"mode":"move"}),
                        "grip.rotate" => json!({"ids":[f.circle],"base":[0,0],"angle":30}),
                        _ => json!({"ids":[f.circle],"base":[0,0],"to":[0,10]}),
                    },
                )
            },
            |f| vec![("object.setProperties", json!({"ids":[f.circle],"radius":8}))],
            |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layer_history_command_is_refused_naming_layer_set() {
    for command in ["layer.previous", "layer.unisolate"] {
        let f = Fixture::new();
        let mut native = kition_cad_kit::CadDocument::open(FILE, &f.disk()).unwrap();
        use kition_kit::KitDocument;
        assert!(native.execute(command, json!({})).is_err(), "fixture must lack the saved layer history");
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        f.colleague(&[("layer.set", json!({"name":"Editable","color":{"index":1}}))]);
        f.refused(basis, json!([{"command":command}]), command).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_auto_constraint_is_refused_as_not_in_this_round() {
    refused_to_agent(
        |f| ("constraint.auto", json!({"ids":[f.circle]})),
        |f| vec![("object.delete", json!({"ids":[f.circle]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"radius":8}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_constraint_display_exception_is_refused_as_not_in_this_round() {
    for command in ["constraint.bars", "constraint.dynamicDimensions"] {
        refused_to_agent(
            |f| (command, json!({"mode":"show","ids":[f.circle]})),
            |f| vec![(command, json!({"mode":"hide","ids":[f.circle]}))],
            |f| vec![("object.delete", json!({"ids":[f.circle]}))],
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_command_line_without_parameters_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |_| ("command.runLine", json!({"text":"layon"})),
        |_| vec![("layer.set", json!({"name":"Editable","color":{"index":5}}))],
        |f| vec![("object.move", json!({"ids":[f.circle],"delta":[1,0]}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_find_then_edit_of_the_first_match_is_refused_naming_the_kept_way() {
    for outside in [false, true] {
        for relevant in [false, true] {
            let f = Fixture::new();
            f.colleague(&[("text.add", json!({"at":[200,30],"text":"Before second"}))]);
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            let params = json!({"ids":[if relevant { &f.text } else { &f.circle }]});
            if outside {
                f.colleague(&[("arrange.bringToFront", params)]);
            } else {
                f.person_on_the_server(&[("arrange.bringToFront", params)]).await;
            }
            f.refused(
                basis,
                json!([{"command":"edit.find","params":{"text":"Before"}},{"command":"text.edit","params":{"text":"Mine"}}]),
                "edit.find",
            )
            .await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_close_is_refused_with_or_without_the_guard() {
    for command in ["file.close", "file.closeAll"] {
        for guard in ["premise", "off"] {
            let f = Fixture::new();
            let before = f.disk();
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            // Keep the single-step guarded close and the unguarded suffix controls.
            // The guarded suffix is covered separately below.
            let mut steps = vec![json!({"command":command,"params":{}})];
            if guard == "off" {
                steps.push(json!({"command":"property.color","params":{"color":{"index":1}}}));
            }
            let result = kition_kits::tools::call_as(
                &f.kits,
                "cad_run",
                &json!({"path":FILE,"basis":basis,"steps":steps}),
                kition_kits::tools::CallOptions { guard: kition_kits::tools::Guard::parse(guard).unwrap(), ..Default::default() },
                "agent-me",
            )
            .await
            .unwrap()
            .map(|r| r.output)
            .map_err(|e| e.structured())
            .expect_err("a close is the person's");
            assert_names_the_kept_way(&result, command);
            assert_eq!(before, f.disk());
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_close_before_another_step_is_refused_naming_the_kept_way() {
    for command in ["file.close", "file.closeAll"] {
        let f = Fixture::new();
        let before = f.disk();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        f.refused(basis, json!([{"command":command,"params":{}},{"command":"property.color","params":{"color":{"index":1}}}]), command).await;
        assert_eq!(before, f.disk());
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_new_constraint_display_exception_is_refused_as_not_in_this_round() {
    for command in ["constraint.bars", "constraint.dynamicDimensions"] {
        refused_to_agent(
            |f| (command, json!({"mode":"hide","ids":[f.circle]})),
            |f| vec![("object.delete", json!({"ids":[f.circle]}))],
            |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
        )
        .await;
    }
}
