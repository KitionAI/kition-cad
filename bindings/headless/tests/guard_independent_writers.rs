//! Independent writers rewrite the real file between observe and write.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::{
    KitDefinition, KitManager,
    tools::{self, CallOptions},
};
use serde_json::{Value, json};
use std::path::PathBuf;

const FILE: &str = "Review2.dxf";
struct Fixture {
    kits: KitManager,
    dir: tempfile::TempDir,
}
impl Fixture {
    fn new(d: &mut CadDocument) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), d.save(Some(FILE)).unwrap()).unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        Self { kits: KitManager::new(Some(dir.path().into()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]), dir }
    }
    fn disk(&self) -> Vec<u8> {
        std::fs::read(self.dir.path().join(FILE)).unwrap()
    }
    async fn call(&self, action: &str, mut p: Value) -> Result<Value, Value> {
        p["path"] = json!(FILE);
        tools::call_as(&self.kits, &format!("cad_{action}"), &p, CallOptions::default(), "independent")
            .await
            .unwrap()
            .map(|r| r.output)
            .map_err(|e| e.structured())
    }
    async fn basis(&self) -> Value {
        self.call("inspect", json!({})).await.unwrap()["revision"].clone()
    }
    fn colleague(&self, steps: &[(&str, Value)]) {
        let before = self.disk();
        let mut d = CadDocument::open(FILE, &before).unwrap();
        for (id, p) in steps {
            d.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        let after = d.save(Some(FILE)).unwrap();
        assert_ne!(before, after, "the independent writer must actually rewrite the file");
        std::fs::write(self.dir.path().join(FILE), after).unwrap();
    }
    fn colleague_drawing(&self, edit: impl FnOnce(&mut kition_cad_doc::Drawing)) {
        let before = self.disk();
        let mut d = kition_cad_io::read(&before, FILE).unwrap();
        edit(&mut d);
        let after = kition_cad_io::write(&d, FILE).unwrap();
        assert_ne!(before, after);
        std::fs::write(self.dir.path().join(FILE), after).unwrap();
    }
    /// The agent's run of `steps`, refused for its form (a command kept for a person, or a
    /// parameter the kept command does not take): the refusal holds `says`, the file stays.
    async fn refused(&self, basis: Value, steps: Value, says: &str) {
        let before = self.disk();
        let e = self.call("run", json!({"basis":basis,"steps":steps})).await.expect_err("refused to an agent");
        assert_ne!(e["error"]["code"], "conflict", "refused for its form, not a premise: {e}");
        assert!(e.to_string().contains(says), "the refusal names the kept way ({says}): {e}");
        assert_eq!(self.disk(), before, "refusal must not write");
    }
    async fn steps(&self, basis: Value, steps: Value, conflict: bool) -> Option<Value> {
        let before = self.disk();
        let r = self.call("run", json!({"basis":basis,"steps":steps,"changes":"all"})).await;
        if conflict {
            let e = r.expect_err("changed observed membership must refuse");
            assert_eq!(e["error"]["code"], "conflict", "{e}");
            assert_eq!(self.disk(), before, "refusal must not write");
            None
        } else {
            Some(r.unwrap())
        }
    }
}
/// `id`, a handle the person's editor answers, as an agent names it: `entity:<handle>`.
fn t(id: &Value) -> Value {
    json!(format!("entity:{}", id.as_str().unwrap()))
}
/// What the SDK says of a command kept for a person.
const CLOSED: &str = "is the editor's, not an agent's command";
fn drawing() -> CadDocument {
    CadDocument::create(FILE, 420, 297).unwrap()
}
fn line(d: &mut CadDocument, layer: &str, y: f64) -> Value {
    d.execute("line.add", json!({"points":[[0,y],[10,y]],"layer":layer})).unwrap()["ids"][0].clone()
}

fn handleless_layers(swapped: bool) -> Vec<u8> {
    let mut tags = vec![
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$ACADVER"),
        (1, "AC1015"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "TABLES"),
        (0, "TABLE"),
        (2, "LAYER"),
        (70, "3"),
    ];
    for name in if swapped { ["0", "B", "A"] } else { ["0", "A", "B"] } {
        tags.extend([(0, "LAYER"), (2, name), (70, "0"), (62, "3"), (6, "Continuous")]);
    }
    tags.extend([(0, "ENDTAB"), (0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES"), (0, "ENDSEC"), (0, "EOF")]);
    tags.into_iter().map(|(code, value)| format!("{code}\n{value}\n")).collect::<String>().into_bytes()
}

// Neither a name-derived ID nor equal values prove survival across a handleless rewrite.
#[tokio::test(flavor = "multi_thread")]
async fn handleless_name_swaps_refuse_unknown() {
    let mut d = drawing();
    let f = Fixture::new(&mut d);
    let before = handleless_layers(false);
    std::fs::write(f.dir.path().join(FILE), &before).unwrap();
    let basis = f.basis().await;
    let colleague = handleless_layers(true);
    assert_ne!(before, colleague, "independent writer swaps records without handles or identity metadata");
    std::fs::write(f.dir.path().join(FILE), &colleague).unwrap();
    let answer = f.call("run", json!({"basis":basis,"steps":[{"command":"layer.set","params":{"id":"layer:A","color":{"index":1}}}]})).await;
    let error = answer.unwrap_err();
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert!(error["conflicts"].as_array().unwrap().iter().any(|c| c["reason"] == "unknown"), "{error}");
    assert_eq!(f.disk(), colleague, "unprovable identities must preserve the colleague's file");
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn propagation_dimension_target_holds_its_sources() {
    for relevant in [true, false] {
        let mut d = drawing();
        let source = line(&mut d, "0", 0.0);
        let far = line(&mut d, "0", 40.0);
        let dim = d.execute("dimension.addLinear", json!({"source":source,"at":[0,5]})).unwrap()["id"].clone();
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[("object.move", json!({"ids":[if relevant {source} else {far}],"delta":[1,0]}))]);
        f.steps(basis, json!([{"command":"object.set","params":{"ids":[t(&dim)],"color":{"index":1}}}]), relevant).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_replace_in_a_dimension_text_is_refused_naming_the_kept_way() {
    for relevant in [true, false] {
        let mut d = drawing();
        let source = line(&mut d, "0", 0.0);
        let far = line(&mut d, "0", 40.0);
        d.execute("dimension.addLinear", json!({"source":source,"at":[0,5],"text":"Old"})).unwrap();
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[("object.move", json!({"ids":[if relevant {source} else {far}],"delta":[1,0]}))]);
        f.refused(basis, json!([{"command":"edit.replace","params":{"text":"Old","replacement":"New","all":true}}]), CLOSED).await;
        f.kits.shutdown().await;
    }
}

// An external writer that moves the source without re-measuring the dimension leaves the
// dimension's stored values equal: only its held sources can refuse.
#[tokio::test(flavor = "multi_thread")]
async fn propagation_unpropagated_source_edit_refuses_a_dimension_write_by_id_and_other_forms_are_refused() {
    for form in ["ids", "select.quick", "select.set", "edit.replace"] {
        for relevant in [true, false] {
            let mut d = drawing();
            let source = line(&mut d, "0", 0.0);
            let far = line(&mut d, "0", 40.0);
            let dim = d.execute("dimension.addLinear", json!({"source":source,"at":[0,5],"text":"Old"})).unwrap()["id"].clone();
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            let moved = if relevant { source.clone() } else { far.clone() };
            f.colleague_drawing(|d| {
                d.modify_entity(kition_cad_doc::Handle::parse_hex(moved.as_str().unwrap()).unwrap(), |e| {
                    if let kition_cad_doc::EntityKind::Line(l) = &mut e.kind {
                        l.b.x += 3.0;
                    }
                })
                .unwrap();
            });
            let steps = match form {
                "ids" => json!([{"command":"object.set","params":{"ids":[t(&dim)],"color":{"index":1}}}]),
                "select.quick" => json!([
                    {"command":"select.quick","params":{"kind":"dimension"}},
                    {"command":"object.setProperties","params":{"color":{"index":1}}}
                ]),
                "select.set" => json!([
                    {"command":"select.set","params":{"ids":[dim]}},
                    {"command":"object.setProperties","params":{"color":{"index":1}}}
                ]),
                _ => json!([{"command":"edit.replace","params":{"text":"Old","replacement":"New","all":true}}]),
            };
            if form == "ids" {
                f.steps(basis, steps, relevant).await;
            } else {
                f.refused(basis, steps, CLOSED).await;
            }
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn propagation_source_receipt_names_dimension_and_constraint_consequences() {
    for constrained in [false, true] {
        let mut d = drawing();
        let a = line(&mut d, "0", 0.0);
        let b = d.execute("line.add", json!({"points":[[10,0],[20,0]]})).unwrap()["ids"][0].clone();
        let dim = d.execute("dimension.addLinear", json!({"source":a,"at":[0,5]})).unwrap()["id"].clone();
        if constrained {
            d.execute("constraint.coincident", json!({"id1":a,"p1":"end","id2":b,"p2":"start"})).unwrap();
        }
        let far = line(&mut d, "0", 40.0);
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[("object.move", json!({"ids":[far],"delta":[1,0]}))]);
        let result = f.steps(basis, json!([{"command":"object.move","params":{"ids":[t(&a)],"delta":{"x":2,"y":0}}}]), false).await.unwrap();
        let changed = result["changes"]["changed"].as_array().unwrap();
        assert!(changed.iter().any(|c| c["id"] == t(&dim)), "propagated dimension must be named: {result}");
        if constrained {
            assert!(changed.iter().any(|c| c["id"] == t(&b)), "solved geometry must be named: {result}");
        }
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_continued_arc_is_refused_naming_arc_add() {
    for relevant in [true, false] {
        let mut d = drawing();
        line(&mut d, "0", 0.0);
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[if relevant {
            ("line.add", json!({"points":[[0,20],[10,20]]}))
        } else {
            ("circle.add", json!({"center":[40,40],"radius":2}))
        }]);
        f.refused(basis, json!([{"command":"arc.addContinue","params":{"end":[20,10]}}]), CLOSED).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_continued_arc_after_a_line_in_either_space_is_refused() {
    for same_space in [true, false] {
        let mut d = drawing();
        line(&mut d, "0", 0.0);
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[("line.add", json!({"points":[[0,0],[10,0]],"layout":if same_space {"Model"} else {"Layout1"}}))]);
        f.refused(basis, json!([{"command":"arc.addContinue","params":{"end":[20,10]}}]), CLOSED).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_nested_copy_divide_or_tangent_circle_is_refused_naming_the_kept_way() {
    for family in ["object.copyNested", "point.divide", "circle.addTanTanRadius"] {
        for relevant in [true, false] {
            let mut d = drawing();
            let a = line(&mut d, "0", 0.0);
            let b = d.execute("line.add", json!({"points":[[0,0],[0,10]]})).unwrap()["ids"][0].clone();
            let replacement = line(&mut d, "0", 20.0);
            let far = line(&mut d, "0", 40.0);
            let (command, params) = if family == "object.copyNested" {
                d.execute("block.addDialog", json!({"name":"Inner","base":[0,0],"ids":[a],"keep":"delete"})).unwrap();
                let inner = d.execute("block.insert", json!({"name":"Inner","at":[0,0]})).unwrap()["id"].clone();
                d.execute("block.addDialog", json!({"name":"Outer","base":[0,0],"ids":[inner],"keep":"delete"})).unwrap();
                let outer = d.execute("block.insert", json!({"name":"Outer","at":[0,0]})).unwrap()["id"].clone();
                (family, json!({"id":outer,"pick":[5,0],"delta":[20,0]}))
            } else if family == "point.divide" {
                (family, json!({"id":a,"segments":4}))
            } else {
                (family, json!({"id1":a,"p1":[5,0],"id2":b,"p2":[0,5],"radius":2}))
            };
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            f.colleague(&[if !relevant {
                ("object.move", json!({"ids":[far],"delta":[1,0]}))
            } else if family == "object.copyNested" {
                ("block.addDialog", json!({"name":"Inner","base":[0,0],"ids":[replacement],"keep":"delete"}))
            } else {
                ("object.move", json!({"ids":[a],"delta":[1,0]}))
            }]);
            f.refused(basis, json!([{"command":command,"params":params}]), CLOSED).await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_trim_or_extend_by_fence_or_crossing_is_refused() {
    for command in ["object.trim", "object.extend"] {
        for form in ["fence", "crossing"] {
            for relevant in [true, false] {
                let mut d = drawing();
                d.execute("line.add", json!({"points":[[0,0],[if command=="object.trim" {10}else{3},0]]})).unwrap();
                let edge = d.execute("line.add", json!({"points":[[5,-10],[5,10]]})).unwrap()["ids"][0].clone();
                let far = line(&mut d, "0", 40.0);
                let f = Fixture::new(&mut d);
                let basis = f.basis().await;
                f.colleague(&[if relevant {
                    ("line.add", json!({"points":[[0,0.5],[if command=="object.trim" {10}else{3},0.5]]}))
                } else {
                    ("object.move", json!({"ids":[far],"delta":[1,0]}))
                }]);
                let mut p = json!({"edges":[edge]});
                p[form] = if form == "fence" { json!([[2.8, -1], [2.8, 1]]) } else { json!([[2.7, -1], [2.9, 1]]) };
                f.refused(basis, json!([{"command":command,"params":p}]), &format!("write it as {command} {{")).await;
                f.kits.shutdown().await;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_replace_all_after_any_text_change_is_refused() {
    for mutation in ["add", "enter", "change", "unrelated"] {
        let mut d = drawing();
        let a = d.execute("text.add", json!({"at":[0,0],"text":"Door"})).unwrap()["id"].clone();
        let b = d.execute("text.add", json!({"at":[0,20],"text":"Roof"})).unwrap()["id"].clone();
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[match mutation {
            "add" => ("text.add", json!({"at":[0,40],"text":"Door"})),
            "enter" => ("text.edit", json!({"id":b,"text":"Door"})),
            "change" => ("text.edit", json!({"id":a,"text":"Door colleague"})),
            _ => ("text.edit", json!({"id":b,"text":"Ceiling"})),
        }]);
        f.refused(basis, json!([{"command":"edit.replace","params":{"text":"Door","replacement":"Window","all":true}}]), CLOSED).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_copy_and_paste_of_a_reference_is_refused_naming_edit_duplicate() {
    for copy in ["edit.copy", "edit.copyWithBasePoint", "edit.cut"] {
        for relevant in [true, false] {
            let mut d = drawing();
            let a = line(&mut d, "0", 0.0);
            d.execute("block.addDialog", json!({"name":"Door","base":[0,0],"ids":[a],"keep":"delete"})).unwrap();
            let insert = d.execute("block.insert", json!({"name":"Door","at":[0,0]})).unwrap()["id"].clone();
            let replacement = line(&mut d, "0", 20.0);
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            if relevant {
                f.colleague(&[("block.addDialog", json!({"name":"Door","base":[5,0],"ids":[replacement],"keep":"delete"}))]);
            } else {
                f.colleague(&[("layer.add", json!({"name":"Other"}))]);
            }
            let params = if copy == "edit.copyWithBasePoint" { json!({"ids":[insert],"base":[0,0]}) } else { json!({"ids":[insert]}) };
            f.refused(
                basis,
                json!([
                    {"command":copy,"params":params},
                    {"command":"edit.paste","params":{"at":[40,0]}}
                ]),
                CLOSED,
            )
            .await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_copy_and_paste_after_a_style_change_is_refused_naming_edit_duplicate() {
    for family in ["layer.set", "textStyle.open"] {
        for relevant in [true, false] {
            let mut d = drawing();
            let a = d.execute("text.add", json!({"at":[0,0],"text":"Door"})).unwrap()["id"].clone();
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            f.colleague(&[if relevant {
                (family, if family == "textStyle.open" { json!({"name":"Standard","height":8}) } else { json!({"name":"0","color":{"index":1}}) })
            } else {
                ("layer.add", json!({"name":"Other"}))
            }]);
            f.refused(basis, json!([{"command":"edit.copy","params":{"ids":[a]}},{"command":"edit.paste","params":{"at":[40,0]}}]), CLOSED).await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn history_reload_never_reverts_the_independent_writer_and_step_undo_is_refused() {
    for command in ["edit.undo", "edit.redo", "edit.undoStep", "edit.undoMany", "edit.redoStep"] {
        let mut d = drawing();
        let a = line(&mut d, "0", 0.0);
        let b = line(&mut d, "0", 20.0);
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        let own = f.steps(basis, json!([{"command":"object.move","params":{"ids":[t(&a)],"delta":{"x":1,"y":0}}}]), false).await.unwrap();
        if command.contains("redo") {
            f.call("run", json!({"steps":[{"command":"edit.undo","params":{}}]})).await.unwrap();
        }
        let basis = if command.contains("redo") { f.basis().await } else { own["revision"].clone() };
        f.colleague(&[("object.move", json!({"ids":[b],"delta":[3,0]}))]);
        let before = f.disk();
        if !matches!(command, "edit.undo" | "edit.redo") {
            f.refused(basis, json!([{"command":command,"params":{}}]), CLOSED).await;
            f.kits.shutdown().await;
            continue;
        }
        let answer = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":{}}]})).await;
        assert_eq!(f.disk(), before, "reload discarded history; undo must never replace the colleague's drawing");
        assert_eq!(answer.unwrap_err()["error"]["code"], "conflict");
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_layer_merge_and_purge_hold_membership_and_delete_with_objects_or_duplicates_is_refused() {
    for command in ["layer.merge", "layer.deleteWithObjects", "file.purge", "object.deleteDuplicates"] {
        for relevant in [true, false] {
            let mut d = drawing();
            d.execute("layer.add", json!({"name":"Walls"})).unwrap();
            if command != "file.purge" {
                line(&mut d, "Walls", 0.0);
            }
            let far = line(&mut d, "0", 20.0);
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            if relevant {
                f.colleague(&[if command == "file.purge" {
                    ("layer.add", json!({"name":"NewUnused"}))
                } else {
                    ("line.add", json!({"points":[[0,0],[10,0]],"layer":"Walls"}))
                }]);
            } else {
                f.colleague(&[("object.move", json!({"ids":[far],"delta":[1,0]}))]);
            }
            let params = match command {
                "layer.merge" => json!({"ids":["layer:Walls"],"into":"layer:0"}),
                "layer.deleteWithObjects" => json!({"names":["Walls"]}),
                "file.purge" => json!({"kind":"layers"}),
                _ => json!({}),
            };
            if matches!(command, "layer.deleteWithObjects" | "object.deleteDuplicates") {
                f.refused(basis, json!([{"command":command,"params":params}]), CLOSED).await;
            } else {
                f.steps(basis, json!([{"command":command,"params":params}]), relevant).await;
            }
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_purge_of_layers_holds_victim_content_and_degenerate_purges_are_refused() {
    for kind in ["layers", "emptyText", "zeroLength"] {
        for relevant in [true, false] {
            let mut d = drawing();
            d.execute("layer.add", json!({"name":"Unused"})).unwrap();
            let a = d.execute("text.add", json!({"at":[0,0],"text":"Door"})).unwrap()["id"].clone();
            let b = line(&mut d, "0", 20.0);
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            if relevant && kind == "zeroLength" {
                f.colleague_drawing(|d| {
                    d.modify_entity(kition_cad_doc::Handle::parse_hex(b.as_str().unwrap()).unwrap(), |e| {
                        if let kition_cad_doc::EntityKind::Line(l) = &mut e.kind {
                            l.b = l.a;
                        }
                    })
                    .unwrap();
                });
            } else {
                f.colleague(&[if !relevant {
                    ("object.move", json!({"ids":[b],"delta":[1,0]}))
                } else {
                    match kind {
                        "layers" => ("layer.set", json!({"name":"Unused","color":{"index":1}})),
                        "emptyText" => ("text.edit", json!({"id":a,"text":""})),
                        _ => ("line.add", json!({"points":[[0,40],[0,40]]})),
                    }
                }]);
            }
            if kind == "layers" {
                f.steps(basis, json!([{"command":"file.purge","params":{"kind":kind}}]), relevant).await;
            } else {
                // Empty texts and zero-length lines are the person's purge: an agent deletes them by id.
                f.refused(basis, json!([{"command":"file.purge","params":{"kind":kind}}]), "kind").await;
            }
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_purge_of_layers_does_not_hold_text_and_a_purge_of_empty_text_is_refused() {
    for ty in ["layers", "emptyText"] {
        let mut d = drawing();
        d.execute("layer.add", json!({"name":"Unused"})).unwrap();
        let text = d.execute("text.add", json!({"at":[0,0],"text":"Door"})).unwrap()["id"].clone();
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[if ty == "layers" { ("text.edit", json!({"id":text,"text":""})) } else { ("layer.add", json!({"name":"AnotherUnused"})) }]);
        if ty == "layers" {
            f.steps(basis, json!([{"command":"file.purge","params":{"kind":ty}}]), false).await;
        } else {
            f.refused(basis, json!([{"command":"file.purge","params":{"kind":ty}}]), "kind").await;
        }
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_ungroup_by_group_ids_holds_its_groups_and_by_names_or_members_is_refused() {
    for form in 0..3 {
        for relevant in [true, false] {
            let mut d = drawing();
            let a = line(&mut d, "0", 0.0);
            let b = line(&mut d, "0", 20.0);
            let c = line(&mut d, "0", 40.0);
            let extra = line(&mut d, "0", 60.0);
            for (name, h) in [("G1", a.clone()), ("G2", b), ("Other", c.clone())] {
                d.execute("arrange.group", json!({"name":name,"ids":[h]})).unwrap();
            }
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            f.colleague(&[("group.edit", json!({"name":if relevant {"G1"} else {"Other"},"add":[extra]}))]);
            let params = match form {
                0 => json!({"name":"G1,G2"}),
                1 => json!({"ids":["group:G1","group:G2"]}),
                _ => json!({"ids":[a]}),
            };
            if form == 1 {
                f.steps(basis, json!([{"command":"arrange.ungroup","params":params}]), relevant).await;
            } else {
                f.refused(
                    basis,
                    json!([{"command":"arrange.ungroup","params":params}]),
                    if form == 0 { "has no parameter `name`" } else { "group:" },
                )
                .await;
            }
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_ungroup_by_group_ids_holds_replaced_groups_and_by_members_is_refused() {
    for by_handle in [true, false] {
        for relevant in [true, false] {
            let mut d = drawing();
            let a = line(&mut d, "0", 0.0);
            let b = line(&mut d, "0", 20.0);
            let c = line(&mut d, "0", 40.0);
            d.execute("arrange.group", json!({"name":"G1","ids":[a]})).unwrap();
            d.execute("arrange.group", json!({"name":"G2","ids":[b]})).unwrap();
            d.execute("arrange.group", json!({"name":"Other","ids":[c]})).unwrap();
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            let params = if by_handle {
                f.colleague(&[("arrange.group", json!({"name":"New","ids":[if relevant {a.clone()} else {c.clone()}]}))]);
                json!({"ids":[a]})
            } else {
                let name = if relevant { "G1" } else { "Other" };
                f.colleague(&[("arrange.ungroup", json!({"name":name})), ("arrange.group", json!({"name":name,"ids":[b]}))]);
                json!({"ids":["group:G1","group:G2"]})
            };
            if by_handle {
                f.refused(basis, json!([{"command":"arrange.ungroup","params":params}]), "group:").await;
            } else {
                f.steps(basis, json!([{"command":"arrange.ungroup","params":params}]), relevant).await;
            }
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_audit_holds_new_invalid_geometry_but_allows_healthy_edits() {
    for relevant in [true, false] {
        let mut d = drawing();
        let a = line(&mut d, "0", 0.0);
        let b = line(&mut d, "0", 20.0);
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        if relevant {
            f.colleague_drawing(|d| {
                d.modify_entity(kition_cad_doc::Handle::parse_hex(a.as_str().unwrap()).unwrap(), |e| {
                    if let kition_cad_doc::EntityKind::Line(l) = &mut e.kind {
                        l.b = l.a;
                    }
                })
                .unwrap();
            });
        } else {
            f.colleague(&[("object.move", json!({"ids":[b],"delta":[1,0]}))]);
        }
        f.steps(basis, json!([{"command":"file.audit","params":{"fix":true}}]), relevant).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_selection_by_quick_select_then_set_is_refused_naming_ids() {
    for mutation in ["add", "remove", "enter", "unrelated"] {
        let mut d = drawing();
        d.execute("layer.add", json!({"name":"Walls"})).unwrap();
        let a = line(&mut d, "Walls", 0.0);
        let b = line(&mut d, "0", 20.0);
        let f = Fixture::new(&mut d);
        let basis = f.basis().await;
        f.colleague(&[match mutation {
            "add" => ("line.add", json!({"points":[[0,40],[10,40]],"layer":"Walls"})),
            "remove" => ("object.delete", json!({"ids":[a]})),
            "enter" => ("object.setProperties", json!({"ids":[b],"layer":"Walls"})),
            _ => ("object.move", json!({"ids":[b],"delta":[1,0]})),
        }]);
        f.refused(
            basis,
            json!([
                {"command":"select.quick","params":{"layer":"Walls"}},
                {"command":"object.setProperties","params":{"color":{"index":1}}}
            ]),
            CLOSED,
        )
        .await;
        let _ = &a;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_selection_chained_is_refused_naming_ids() {
    for by_window in [false, true] {
        for relevant in [true, false] {
            let mut d = drawing();
            let a = line(&mut d, "0", 0.0);
            let b = line(&mut d, "0", 20.0);
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            f.colleague(&[("object.setProperties", json!({"ids":[if relevant {a.clone()} else {b}],"color":{"index":1}}))]);
            f.refused(
                basis,
                json!([
                    {"command":"select.set","params":if by_window { json!({"window":[[-1,-1],[11,1]]}) } else { json!({"ids":[a]}) }},
                    {"command":"select.quick","params":{"color":{"index":1},"applyTo":"selection","mode":"append"}},
                    {"command":"object.setProperties","params":{"color":{"index":2}}}
                ]),
                CLOSED,
            )
            .await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_selection_by_any_quick_filter_is_refused_naming_ids() {
    for (query, change) in [
        (json!({"kind":"circle"}), json!({"radius":4})),
        (json!({"color":{"index":1}}), json!({"color":{"index":1}})),
        (json!({"kind":"circle","property":"radius","operator":">","value":3}), json!({"radius":4})),
        (json!({"property":"layer","operator":"*","value":"W*"}), json!({"layer":"Walls"})),
        (json!({"color":{"index":1},"mode":"exclude"}), json!({"color":{"index":1}})),
    ] {
        for relevant in [false, true] {
            let mut d = drawing();
            d.execute("layer.add", json!({"name":"Walls"})).unwrap();
            let b = d.execute("circle.add", json!({"center":[20,20],"radius":2})).unwrap()["id"].clone();
            let far = line(&mut d, "0", 40.0);
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            if relevant {
                if query.get("property").is_none() && query.get("kind").is_some() {
                    f.colleague(&[("circle.add", json!({"center":[40,20],"radius":4}))]);
                } else {
                    let mut p = change.clone();
                    p["ids"] = json!([b]);
                    f.colleague(&[("object.setProperties", p)]);
                }
            } else {
                f.colleague(&[("layer.add", json!({"name":"Other"}))]);
            }
            f.refused(
                basis,
                json!([
                    {"command":"select.quick","params":query},
                    {"command":"object.setProperties","params":{"ids":[far],"color":{"index":3}}}
                ]),
                CLOSED,
            )
            .await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_selection_of_all_in_a_space_is_refused_naming_ids() {
    for (space, used, other) in [("Model", "Used", "Other"), ("Layout1", "Other", "Used")] {
        for relevant in [true, false] {
            let mut d = drawing();
            for name in ["Used", "Other"] {
                d.execute("layer.add", json!({"name":name})).unwrap();
            }
            line(&mut d, "Used", 0.0);
            d.execute("line.add", json!({"points":[[0,0],[10,0]],"layer":"Other","layout":"Layout1"})).unwrap();
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            f.colleague(&[("layer.set", json!({"name":if relevant {used} else {other},"locked":true}))]);
            // The person's selection was in `space`; an agent's is refused wherever it is.
            let _ = space;
            f.refused(
                basis,
                json!([
                    {"command":"edit.selectAll"},
                    {"command":"object.setProperties","params":{"color":{"index":2}}}
                ]),
                CLOSED,
            )
            .await;
            f.kits.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_selection_unfiltered_is_refused_naming_ids() {
    for command in ["edit.selectAll", "select.quick"] {
        for relevant in [false, true] {
            let mut d = drawing();
            line(&mut d, "0", 0.0);
            let f = Fixture::new(&mut d);
            let basis = f.basis().await;
            f.colleague(&[if relevant { ("line.add", json!({"points":[[0,20],[10,20]]})) } else { ("layer.add", json!({"name":"Other"})) }]);
            f.refused(basis, json!([{"command":command,"params":{}},{"command":"object.scale","params":{"base":[0,0],"factor":2}}]), CLOSED).await;
            f.kits.shutdown().await;
        }
    }
}
