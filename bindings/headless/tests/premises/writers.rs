//! Independent file writers and necessity controls for the reviewed classes.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::{
    KitDefinition, KitManager,
    tools::{self, CallOptions},
};
use serde_json::{Value, json};
use std::path::PathBuf;

pub const FILE: &str = "Premises.dxf";
pub struct Fixture {
    pub kits: KitManager,
    pub workspace: tempfile::TempDir,
    pub line: Value,
    pub text: Value,
    pub dim: Value,
    pub insert: Value,
    pub circle: Value,
    pub table: Value,
    pub joined: Value,
}
impl Fixture {
    pub fn new() -> Self {
        let mut d = CadDocument::create(FILE, 420, 297).unwrap();
        d.execute("layer.add", json!({"name":"Editable"})).unwrap();
        let line = d.execute("line.add", json!({"points":[[0,0],[100,0]],"layer":"Editable"})).unwrap()["ids"][0].clone();
        let circle = d.execute("circle.add", json!({"center":[100,100],"radius":5,"layer":"Editable"})).unwrap()["id"].clone();
        let text = d.execute("text.add", json!({"at":[0,50],"text":"Before","height":3,"layer":"Editable"})).unwrap()["id"].clone();
        let dim = d.execute("dimension.addLinear", json!({"p1":[200,100],"p2":[250,100],"at":[225,90],"layer":"Editable"})).unwrap()["id"].clone();
        let att = d.execute("attribute.define", json!({"at":[200,200],"tag":"CODE","default":"A","height":3})).unwrap()["id"].clone();
        d.execute("block.addDialog", json!({"name":"Marker","base":[200,200],"ids":[att],"keep":"delete"})).unwrap();
        let insert = d.execute("block.insert", json!({"name":"Marker","at":[300,200],"layer":"Editable"})).unwrap()["id"].clone();
        let table = d.execute("table.add", json!({"at":[400,0],"rows":3,"cols":3})).unwrap()["id"].clone();
        d.execute("layer.add", json!({"name":"Secondary"})).unwrap();
        let joined = d.execute("line.add", json!({"points":[[100,0],[100,50]],"layer":"Secondary"})).unwrap()["ids"][0].clone();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(FILE), d.save(Some(FILE)).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().into()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);
        Self { kits, workspace, line, text, dim, insert, circle, table, joined }
    }
    pub fn path(&self) -> PathBuf {
        self.workspace.path().join(FILE)
    }
    pub fn disk(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap()
    }
    pub async fn call(&self, action: &str, mut p: Value) -> Result<Value, Value> {
        p["path"] = json!(FILE);
        match tools::call_as(&self.kits, &format!("cad_{action}"), &p, CallOptions::default(), "agent-me").await.unwrap() {
            Ok(result) => Ok(result.output),
            Err(error) => Err(error.structured()),
        }
    }
    #[allow(dead_code)]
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
    pub fn rewrite(&self, edit: impl FnOnce(&mut kition_cad_doc::Drawing)) {
        let before = self.disk();
        let mut drawing = kition_cad_io::read(&before, FILE).unwrap();
        edit(&mut drawing);
        let after = kition_cad_io::write(&drawing, FILE).unwrap();
        assert_ne!(before, after);
        std::fs::write(self.path(), after).unwrap();
    }
    /// The agent's run of `steps` on `basis`, refused because `command` is kept for a person:
    /// the refusal names the kept way and the file stays as it was.
    pub async fn refused(&self, basis: Value, steps: Value, command: &str) {
        let before = self.disk();
        let error = self.call("run", json!({"basis":basis,"steps":steps})).await.expect_err("a command kept for a person is refused to an agent");
        assert_names_the_kept_way(&error, command);
        assert_eq!(self.disk(), before, "a refused call changes nothing");
    }
    /// The agent's run of `steps` on `basis`, refused because it writes a form an agent no longer
    /// has (a parameter or address of a kept command): the refusal holds `says`, the file stays.
    pub async fn refused_saying(&self, basis: Value, steps: Value, says: &str) {
        let before = self.disk();
        let error = self.call("run", json!({"basis":basis,"steps":steps})).await.expect_err("a form an agent no longer has is refused");
        assert!(error.to_string().contains(says), "the refusal names the one form ({says}): {error}");
        assert_eq!(self.disk(), before, "a refused call changes nothing");
    }
    /// The person, in their editor on the same server, runs `steps` (the editor's own commands)
    /// and saves: another writer the server sees, not through the file.
    pub async fn person_on_the_server(&self, steps: &[(&str, Value)]) {
        use kition_kits::Caller;
        let view = self.kits.open(Caller::User, FILE).await.unwrap();
        for (command, params) in steps {
            let drawing = kition_cad_io::read(&self.disk(), FILE).unwrap();
            let params = in_served_form(&drawing, command, params);
            let params = params.as_object().cloned().unwrap_or_default();
            self.kits
                .execute(Caller::User, view.kit_id, &view.document_id, command, params)
                .await
                .unwrap_or_else(|e| panic!("the person's {command}: {e}"));
        }
        self.kits.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
    }
    pub fn colleague(&self, steps: &[(&str, Value)]) {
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
pub fn typed(id: &Value) -> Value {
    json!(format!("entity:{}", id.as_str().unwrap()))
}

/// Runs `command` as the agent's call runs it: an offered command in its one form (the kit's
/// agent face), any other as the person's editor runs it.
pub fn run_as_agent(d: &mut CadDocument, command: &str, params: Value) -> Result<Value, String> {
    use kition_cad_kit::engine::agent;
    if agent::catalog::is_kept(command) && !agent::catalog::PASSTHROUGH.contains(&command) {
        d.execute(agent::CALL, agent::wrap(command, params))
    } else {
        d.execute(command, params)
    }
}

/// `params` of the editor's `command` in the form the headless kit serves it: an offered command
/// (the agent's face lists it in its one form: ids typed, records by id) respelled, any other as it is.
pub fn in_served_form(d: &kition_cad_doc::Drawing, command: &str, params: &Value) -> Value {
    use kition_cad_kit::engine::agent::ids::{self, Record};
    let id = |kind: Record, name: &Value| json!(ids::record(d, kind, name.as_str().unwrap()));
    if !kition_cad_kit::engine::agent::catalog::is_kept(command) || kition_cad_kit::engine::agent::catalog::PASSTHROUGH.contains(&command) {
        return params.clone();
    }
    let mut p = params.clone();
    let typed_list = |v: &Value| json!(v.as_array().map(|a| a.iter().map(typed).collect::<Vec<_>>()).unwrap_or_default());
    if let Some(ids) = params.get("ids") {
        p["ids"] = typed_list(ids);
    }
    if params.get("id").is_some_and(Value::is_string) && !matches!(command, "layer.set" | "layout.rename" | "layout.delete") {
        p["id"] = typed(&params["id"]);
    }
    let o = p.as_object_mut().unwrap();
    match command {
        "layer.set" => {
            let name = o.remove("name").unwrap();
            o.insert("id".into(), id(Record::Layer, &name));
            if let Some(to) = o.remove("newName") {
                o.insert("name".into(), to);
            }
        }
        "layout.rename" => {
            let from = o.remove("from").unwrap();
            let to = o.remove("to").unwrap();
            o.insert("id".into(), id(Record::Layout, &from));
            o.insert("name".into(), to);
        }
        "layout.delete" => {
            let name = o.remove("name").unwrap();
            o.insert("id".into(), id(Record::Layout, &name));
        }
        "layout.add" => {
            o.remove("viewport");
        }
        "arrange.ungroup" => {
            if let Some(name) = o.remove("name") {
                o.insert("ids".into(), json!([id(Record::Group, &name)]));
            }
        }
        "viewport.set" => {
            // The served form names the whole list of layers frozen in the viewport.
            if o.contains_key("freeze") || o.contains_key("thaw") {
                let handle = kition_cad_doc::Handle::parse_hex(params["id"].as_str().unwrap()).unwrap();
                let mut frozen: Vec<String> = match d.entity(handle).map(|e| &e.kind) {
                    Some(kition_cad_doc::EntityKind::Viewport(v)) => v.frozen_layers.clone(),
                    _ => Vec::new(),
                };
                let names = |v: Option<Value>| -> Vec<String> {
                    v.and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().map(|n| n.as_str().unwrap().to_owned()).collect()
                };
                let (freeze, thaw) = (names(o.remove("freeze")), names(o.remove("thaw")));
                frozen.retain(|n| !thaw.iter().any(|t| t.eq_ignore_ascii_case(n)));
                for n in freeze {
                    if !frozen.iter().any(|f| f.eq_ignore_ascii_case(&n)) {
                        frozen.push(n);
                    }
                }
                o.insert("frozenLayers".into(), json!(frozen.iter().map(|n| id(Record::Layer, &json!(n))).collect::<Vec<_>>()));
            }
            if let Some(center) = o.remove("center") {
                o.insert("viewCenter".into(), center);
            }
        }
        "object.move" => {
            if let (Some(from), Some(to)) = (o.remove("from"), o.remove("to")) {
                let d = |i: usize| to[i].as_f64().unwrap() - from[i].as_f64().unwrap();
                o.insert("delta".into(), json!([d(0), d(1)]));
            }
        }
        "line.add" => {
            let points = o.remove("points").unwrap();
            o.insert("start".into(), points[0].clone());
            o.insert("end".into(), points[1].clone());
        }
        "file.setUnits" => {
            if let Some(n) = o.remove("insunits") {
                let code = n.as_u64().unwrap();
                let word = kition_cad_doc::INSERT_UNIT_WORDS.iter().find(|(c, _)| u64::from(*c) == code).map(|(_, w)| *w).unwrap();
                o.insert("insertUnits".into(), json!(word));
            }
        }
        "block.insert" => {
            if let Some(name) = o.remove("name") {
                o.insert("block".into(), id(Record::Block, &name));
            }
        }
        _ => {}
    }
    if let Some(layer) = o.get("layer").filter(|l| l.as_str().is_some_and(|l| !l.starts_with("layer:"))).cloned() {
        o.insert("layer".into(), id(Record::Layer, &layer));
    }
    if let Some(layout) = o.get("layout").filter(|l| l.as_str().is_some_and(|l| !l.starts_with("layout:"))).cloned() {
        o.insert("layout".into(), if layout == "Model" { json!(ids::MODEL) } else { id(Record::Layout, &layout) });
    }
    // Points and displacements as an agent writes them, `{x, y}` (`z` for a 3D point).
    for v in o.values_mut() {
        if let Some(point) = as_point(v) {
            *v = point;
        } else if let Some(list) = v.as_array().and_then(|a| a.iter().map(as_point).collect::<Option<Vec<_>>>()).filter(|l| !l.is_empty()) {
            *v = json!(list);
        }
    }
    p
}

/// An engine point `[x, y]` or `[x, y, z]` as an agent writes it.
fn as_point(v: &Value) -> Option<Value> {
    let a = v.as_array().filter(|a| a.len() == 2 || a.len() == 3)?;
    let n: Vec<f64> = a.iter().map(Value::as_f64).collect::<Option<_>>()?;
    Some(match n.as_slice() {
        [x, y] => json!({ "x": x, "y": y }),
        [x, y, z] => json!({ "x": x, "y": y, "z": z }),
        _ => return None,
    })
}

/// The id of the record of `kind` named `name` in the file as saved now.
pub fn record_id(f: &Fixture, kind: kition_cad_kit::engine::agent::ids::Record, name: &str) -> Value {
    let d = kition_cad_io::read(&f.disk(), FILE).unwrap();
    json!(kition_cad_kit::engine::agent::ids::record(&d, kind, name))
}

/// What `agent.editorOnly` says an agent uses instead of `command`.
pub fn kept_way(command: &str) -> String {
    let manifest: Value = serde_json::from_str(include_str!("../../../../kit.json")).unwrap();
    manifest["agent"]["editorOnly"][command].as_str().unwrap_or_else(|| panic!("{command} is not kept for a person")).to_owned()
}

/// An agent's refused call: a command kept for a person, refused naming the kept way.
pub fn assert_names_the_kept_way(error: &Value, command: &str) {
    assert_eq!(error["error"]["code"], "unknown-command", "{command}: {error}");
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains(&kept_way(command)), "{command}: the refusal names the kept way: {error}");
}

pub fn content(d: &kition_cad_doc::Drawing) -> Value {
    let entities: Vec<_> = d.model.iter().map(|e| json!([e.common, e.kind]).to_string()).collect();
    let header: std::collections::BTreeMap<_, _> =
        d.header.vars.iter().filter(|(k, _)| !matches!(k.as_str(), "EXTMIN" | "EXTMAX" | "HANDSEED")).collect();
    let members = |store: &kition_cad_doc::EntityStore| {
        let values: Vec<_> = store.iter().map(|e| json!([e.common, e.kind]).to_string()).collect();
        values
    };
    let blocks: std::collections::BTreeMap<_, _> =
        d.blocks.iter().map(|(name, block)| (name, json!({"data":block,"members":members(&block.entities)}))).collect();
    let layouts: Vec<_> = d
        .layouts
        .iter()
        .map(|layout| json!({"name":layout.name,"page":layout.page,"order":layout.tab_order,"view":layout.view,"members":members(&layout.entities)}))
        .collect();
    json!({"entities":entities,"layouts":layouts,"blocks":blocks,"layers":d.layers,"linetypes":d.linetypes,"styles":d.text_styles,"dimstyles":d.dim_styles,"groups":d.groups,"header":header,"constraints":d.constraints,"parametric":d.parametric})
}

pub async fn check(
    write: impl Fn(&Fixture) -> (&'static str, Value),
    necessary: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
    unrelated: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
) {
    for refuse in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let observed = f.disk();
        let colleague = if refuse { necessary(&f) } else { unrelated(&f) };
        f.colleague(&colleague);
        let before = f.disk();
        let (command, params) = write(&f);
        let expected = if refuse {
            None
        } else {
            // The current layer, styles and settings (kdm_model::is_current_var) are each
            // person's own: the agent keeps those of the file it observed, whatever the colleague
            // saved as theirs.
            let mine = kition_cad_io::read(&observed, FILE).unwrap();
            let mut file = kition_cad_io::read(&before, FILE).unwrap();
            let oracle_bytes = if kdm_model::current_vars(&mine) != kdm_model::current_vars(&file) {
                kdm_model::carry_current(&mine, &mut file);
                kition_cad_io::write(&file, FILE).unwrap()
            } else {
                before.clone()
            };
            let mut oracle = CadDocument::open(FILE, &oracle_bytes).unwrap();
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

/// [`check`]'s setup for a write an agent can no longer make (a command kept for a person): after
/// either colleague's change, the agent's write is refused naming the kept way and the file stays
/// as the colleague saved it.
pub async fn refused_to_agent(
    write: impl Fn(&Fixture) -> (&'static str, Value),
    necessary: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
    unrelated: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
) {
    for refuse in [false, true] {
        let f = Fixture::new();
        let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
        let colleague = if refuse { necessary(&f) } else { unrelated(&f) };
        f.colleague(&colleague);
        let (command, params) = write(&f);
        f.refused(basis, json!([{"command":command,"params":params}]), command).await;
        f.kits.shutdown().await;
    }
}

/// [`check`] for a write an agent still makes, [`refused_to_agent`] for one kept for a person.
pub async fn check_or_refused(
    refused: bool,
    write: impl Fn(&Fixture) -> (&'static str, Value),
    necessary: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
    unrelated: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
) {
    if refused {
        refused_to_agent(write, necessary, unrelated).await;
    } else {
        check(write, necessary, unrelated).await;
    }
}
