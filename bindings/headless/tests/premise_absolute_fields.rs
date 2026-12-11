//! Unrelated fields on the addressed object may change between observation and
//! an absolute field write. Each case uses an independent document to rewrite the saved DXF.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::{
    KitDefinition, KitManager,
    tools::{self, CallOptions},
};
use serde_json::{Value, json};
use std::path::PathBuf;
#[path = "premises/writers.rs"]
mod shared;
use shared::{assert_names_the_kept_way, run_as_agent};

const FILE: &str = "Premises.dxf";
struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
    line: Value,
    text: Value,
    dim: Value,
    insert: Value,
    circle: Value,
}
impl Fixture {
    fn new() -> Self {
        let mut d = CadDocument::create(FILE, 420, 297).unwrap();
        d.execute("layer.add", json!({"name":"Editable"})).unwrap();
        let line = d.execute("line.add", json!({"points":[[0,0],[100,0]],"layer":"Editable"})).unwrap()["ids"][0].clone();
        let circle = d.execute("circle.add", json!({"center":[100,100],"radius":5,"layer":"Editable"})).unwrap()["id"].clone();
        let text = d.execute("text.add", json!({"at":[0,50],"text":"Before","height":3,"layer":"Editable"})).unwrap()["id"].clone();
        let dim = d.execute("dimension.addLinear", json!({"p1":[200,100],"p2":[250,100],"at":[225,90],"layer":"Editable"})).unwrap()["id"].clone();
        let att = d.execute("attribute.define", json!({"at":[200,200],"tag":"CODE","default":"A","height":3})).unwrap()["id"].clone();
        d.execute("block.addDialog", json!({"name":"Marker","base":[200,200],"ids":[att],"keep":"delete"})).unwrap();
        let insert = d.execute("block.insert", json!({"name":"Marker","at":[300,200],"layer":"Editable"})).unwrap()["id"].clone();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(FILE), d.save(Some(FILE)).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().into()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);
        Self { kits, workspace, line, text, dim, insert, circle }
    }
    fn path(&self) -> PathBuf {
        self.workspace.path().join(FILE)
    }
    fn disk(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap()
    }
    async fn call(&self, action: &str, mut p: Value) -> Result<Value, Value> {
        p["path"] = json!(FILE);
        match tools::call_as(&self.kits, &format!("cad_{action}"), &p, CallOptions::default(), "agent-me").await.unwrap() {
            Ok(result) => Ok(result.output),
            Err(error) => Err(error.structured()),
        }
    }
    fn add_attribute(&self, tag: &str) {
        let before = self.disk();
        let modified = std::fs::metadata(self.path()).unwrap().modified().unwrap();
        let mut drawing = kition_cad_io::read(&before, FILE).unwrap();
        let handle = kition_cad_doc::Handle::parse_hex(self.insert.as_str().unwrap()).unwrap();
        drawing
            .modify_entity(handle, |entity| {
                if let kition_cad_doc::EntityKind::Insert(insert) = &mut entity.kind {
                    let mut attr = insert.attribs.first().unwrap().clone();
                    attr.tag = tag.to_owned();
                    attr.text.value = "New".to_owned();
                    insert.attribs.push(attr);
                }
            })
            .unwrap();
        let after = kition_cad_io::write(&drawing, FILE).unwrap();
        assert_ne!(before, after);
        std::fs::write(self.path(), after).unwrap();
        std::fs::File::options().write(true).open(self.path()).unwrap().set_modified(modified - std::time::Duration::from_secs(3600)).unwrap();
    }
    fn colleague(&self, steps: &[(&str, Value)]) {
        let bytes = self.disk();
        let modified = std::fs::metadata(self.path()).unwrap().modified().unwrap();
        let mut d = CadDocument::open(FILE, &bytes).unwrap();
        for (command, p) in steps {
            d.execute(command, p.clone()).unwrap_or_else(|e| panic!("colleague {command}: {e}"));
        }
        let after = d.save(Some(FILE)).unwrap();
        assert_ne!(bytes, after);
        std::fs::write(self.path(), after).unwrap();
        std::fs::File::options().write(true).open(self.path()).unwrap().set_modified(modified - std::time::Duration::from_secs(3600)).unwrap();
    }
}
/// `id`, a handle the person's editor answers, as an agent names it: `entity:<handle>`.
fn t(id: &Value) -> Value {
    json!(format!("entity:{}", id.as_str().unwrap()))
}

/// [`check`]'s setup for a write kept for a person: after either change, the agent's write is
/// refused naming the kept way and the file stays as the colleague saved it.
async fn refused_to_agent(
    write: impl Fn(&Fixture) -> (&'static str, Value),
    necessary: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
    unrelated: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
) {
    for refuse in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let colleague = if refuse { necessary(&f) } else { unrelated(&f) };
        f.colleague(&colleague);
        let before = f.disk();
        let (command, params) = write(&f);
        let error = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await.expect_err("kept for a person");
        assert_names_the_kept_way(&error, command);
        assert_eq!(before, f.disk(), "a refused call changes nothing");
        f.kits.shutdown().await;
    }
}

fn content(d: &kition_cad_doc::Drawing) -> Value {
    let mut entities: Vec<_> = d.model.iter().map(|e| json!([e.common, e.kind]).to_string()).collect();
    entities.sort();
    let header: std::collections::BTreeMap<_, _> =
        d.header.vars.iter().filter(|(k, _)| !matches!(k.as_str(), "EXTMIN" | "EXTMAX" | "HANDSEED")).collect();
    json!({"entities":entities,"layers":d.layers,"linetypes":d.linetypes,"styles":d.text_styles,"dimstyles":d.dim_styles,"groups":d.groups,"header":header})
}

async fn check(
    write: impl Fn(&Fixture) -> (&'static str, Value),
    necessary: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
    unrelated: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
) {
    for refuse in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let colleague = if refuse { necessary(&f) } else { unrelated(&f) };
        f.colleague(&colleague);
        let before = f.disk();
        let (command, params) = write(&f);
        let expected = if refuse {
            None
        } else {
            let mut oracle = CadDocument::open(FILE, &before).unwrap();
            run_as_agent(&mut oracle, command, params.clone()).unwrap_or_else(|e| panic!("oracle {command}: {e}"));
            Some(kition_cad_io::read(&oracle.save(Some(FILE)).unwrap(), FILE).unwrap())
        };
        let answer = f.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await;
        if refuse {
            let error = answer.expect_err("a needed premise changed");
            assert_eq!(error["error"]["code"], "conflict", "{error}");
            assert_eq!(before, f.disk());
        } else {
            answer.unwrap_or_else(|e| panic!("{command} after unrelated {colleague:?} must apply: {e}"));
            let actual = kition_cad_io::read(&f.disk(), FILE).unwrap();
            assert_eq!(content(&actual), content(expected.as_ref().unwrap()), "{command}: saved result");
        }
        f.kits.shutdown().await;
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn assigning_text_does_not_hold_its_placement() {
    check(
        |f| ("object.set", json!({"ids":[t(&f.text)],"text":"After"})),
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
        |f| vec![("object.move", json!({"ids":[f.text],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_plot_style_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |f| ("plot.style", json!({"ids":[f.line],"name":"ByLayer"})),
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn grouping_does_not_hold_member_geometry() {
    check(
        |f| ("arrange.group", json!({"name":"G","ids":[t(&f.line)]})),
        |f| vec![("object.delete", json!({"ids":[f.line]}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_text_angle_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.textAngle", json!({"ids":[f.dim],"angle":30})),
        |f| vec![("object.delete", json!({"ids":[f.dim]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.dim],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn a_dimension_text_override_does_not_hold_geometry() {
    check(
        |f| ("object.set", json!({"ids":[t(&f.dim)],"textOverride":"After"})),
        |f| vec![("object.delete", json!({"ids":[f.dim]}))],
        |f| vec![("object.move", json!({"ids":[f.dim],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_reverse_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |f| ("object.reverse", json!({"ids":[f.line]})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_lengthen_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |f| ("object.lengthen", json!({"id":f.line,"delta":5,"pick":[100,0]})),
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_flatten_after_a_lock_is_refused_naming_the_kept_way() {
    refused_to_agent(
        |f| ("object.flatten", json!({"ids":[f.line]})),
        |_| vec![("layer.set", json!({"name":"Editable","locked":true}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn attribute_values_do_not_hold_insert_placement() {
    check(
        |f| ("attribute.edit", json!({"id":t(&f.insert),"values":{"CODE":"B"}})),
        |f| vec![("object.delete", json!({"ids":[f.insert]}))],
        |f| vec![("object.move", json!({"ids":[f.insert],"delta":[1,0]}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_override_after_a_delete_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.override", json!({"ids":[f.dim],"arrowSize":4})),
        |f| vec![("object.delete", json!({"ids":[f.dim]}))],
        |f| vec![("dimension.override", json!({"ids":[f.dim],"textHeight":8}))],
    )
    .await;
}

/// same-field decision: the replaced override is an observed value.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_dimension_override_of_the_same_key_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("dimension.override", json!({"ids":[f.dim],"arrowSize":4})),
        |f| vec![("dimension.override", json!({"ids":[f.dim],"arrowSize":8}))],
        |f| vec![("dimension.override", json!({"ids":[f.dim],"textHeight":8}))],
    )
    .await;
}

/// same-field decision: same-tag text is held; insertion placement is independent.
#[tokio::test(flavor = "multi_thread")]
async fn absolute_attribute_assignment_holds_written_text() {
    check(
        |f| ("attribute.edit", json!({"id":t(&f.insert),"values":{"CODE":"B"}})),
        |f| vec![("attribute.edit", json!({"id":f.insert,"values":{"CODE":"Colleague"}}))],
        |f| vec![("object.move", json!({"ids":[f.insert],"delta":[1,0]}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_centre_mark_of_a_circle_is_refused_naming_polyline_add() {
    refused_to_agent(
        |f| ("centerMark.add", json!({"ids":[f.circle]})),
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"radius":7}))],
        |f| vec![("object.setProperties", json!({"ids":[f.circle],"color":{"index":5}}))],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_layer_off_through_an_object_is_refused_naming_layer_set() {
    refused_to_agent(
        |f| ("layer.off", json!({"ids":[f.line]})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"layer":"0"}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
    )
    .await;
}
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_match_properties_is_refused_naming_object_set() {
    refused_to_agent(
        |f| ("object.matchProperties", json!({"source":f.line,"ids":[f.text]})),
        |f| vec![("object.setProperties", json!({"ids":[f.line],"color":{"index":5}}))],
        |f| vec![("object.move", json!({"ids":[f.line],"delta":[1,0]}))],
    )
    .await;
}

/// An ignored tag must not silently start naming a newly added attribute; an unrelated tag
/// does not change the meaning of the write. Stored attribute content regions retain
/// tag membership and assigned values without holding unrelated tags or appearance.
#[tokio::test(flavor = "multi_thread")]
async fn an_absent_attribute_tag_is_held_without_holding_other_tags() {
    for refuse in [true, false] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        f.add_attribute(if refuse { "MISSING" } else { "OTHER" });
        let before = f.disk();
        let answer =
            f.call("run", json!({"basis":basis,"steps":[{"command":"attribute.edit","params":{"id":t(&f.insert),"values":{"MISSING":"B"}}}]})).await;
        if refuse {
            let error = answer.expect_err("a formerly ignored tag now names a new attribute");
            assert_eq!(error["error"]["code"], "conflict", "{error}");
            assert_eq!(before, f.disk());
        } else {
            answer.unwrap_or_else(|e| panic!("a different new tag must apply: {e}"));
            let before = kition_cad_io::read(&before, FILE).unwrap();
            let after = kition_cad_io::read(&f.disk(), FILE).unwrap();
            assert_eq!(content(&before), content(&after));
        }
        f.kits.shutdown().await;
    }
}
