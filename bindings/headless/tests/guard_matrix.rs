//! Expectations are declared before execution; every cell rewrites a real DXF.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_cad_doc::{Drawing, EntityKind, Handle};
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::{
    KitDefinition, KitManager,
    tools::{self, CallOptions},
};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};

const FILE: &str = "Matrix.dxf";
const CHANGES: &[&str] = &[
    "same",
    "other",
    "delete",
    "move",
    "rotate",
    "scale",
    "enter",
    "leave",
    "freeze",
    "lock",
    "off",
    "rename-layer",
    "redefine",
    "explode",
    "source",
    "ucs",
    "units",
    "dimstyle",
    "order",
    "unrelated",
];
// A: apply; C: changed; D: deleted; R: relocated. Expectations follow consumed facts,
// not the current implementation. Columns are CHANGES above, including unrelated controls.
// same-field decision: replacing an observed field holds its old value.
// Public SDK guard.rs:2037-2042 distinguishes a
// deleted covered recipient (D) from one relocated out of the place (R).
// Owner lock policy is enforced by the engine transaction: handle-color, point,
// window, crossing and fence / lock must refuse; selection cannot bypass it.
const ADDRESSES: &[(&str, &str)] = &[
    ("handle-color", "CADAAAAAACAAADAAAAAA"),
    ("handle-move", "AADCCCAAACAAADAAAAAA"),
    ("point", "CADRRCRRRCRAARAAAARA"),
    ("window", "CADRRRRRRCRAARAAAAAA"),
    ("crossing", "CADRCCRRRCRAARAAAAAA"),
    ("fence", "CADRCCRRRCRAARAAAAAA"),
    ("layer-name", "CADAAAAAAAARAAAAAAAA"),
    ("style-name", "CADAAAAAAAAAAAAAAAAA"),
    ("block-name", "CCDAAAAAAAAACAAAAAAA"),
    ("table-index", "CADAAAAAAAAAAAAAAAAA"),
    ("snap", "AAAAAAAAAAAAAACAACAA"),
    ("dimension", "CADAAAAAAAAAAACAAAAA"),
    ("view-name", "RADAAAAAAAAAAAAAAAAA"),
    ("ucs-name", "RADAAAAAAAAAAAAAAAAA"),
];

struct Fixture {
    kits: KitManager,
    dir: tempfile::TempDir,
    /// The file as first written: the one the matrix observes, and so where its own current
    /// layer, styles and settings come from (kdm_model::is_current_var).
    observed: Vec<u8>,
}
impl Fixture {
    fn new(d: &mut CadDocument) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let observed = d.save(Some(FILE)).unwrap();
        std::fs::write(dir.path().join(FILE), &observed).unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        Self { kits: KitManager::new(Some(dir.path().into()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]), dir, observed }
    }
    fn disk(&self) -> Vec<u8> {
        std::fs::read(self.dir.path().join(FILE)).unwrap()
    }
    async fn call(&self, action: &str, mut params: Value) -> Result<Value, Value> {
        params["path"] = json!(FILE);
        tools::call_as(&self.kits, &format!("cad_{action}"), &params, CallOptions::default(), "matrix")
            .await
            .unwrap()
            .map(|r| r.output)
            .map_err(|e| e.structured())
    }
    fn colleague(&self, edit: impl FnOnce(&mut CadDocument)) {
        let before = self.disk();
        let mut d = CadDocument::open(FILE, &before).unwrap();
        edit(&mut d);
        let after = d.save(Some(FILE)).unwrap();
        assert!(before != after, "every cell must rewrite the file");
        std::fs::write(self.dir.path().join(FILE), after).unwrap();
    }
}
fn run(d: &mut CadDocument, command: &str, params: Value) -> Value {
    d.execute(command, params).unwrap_or_else(|e| panic!("{command}: {e}"))
}
fn raw(d: &mut CadDocument, edit: impl FnOnce(&mut Drawing)) {
    let mut drawing = kition_cad_io::read(&d.save(Some(FILE)).unwrap(), FILE).unwrap();
    edit(&mut drawing);
    *d = CadDocument::open(FILE, &kition_cad_io::write(&drawing, FILE).unwrap()).unwrap();
}
fn h(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}
fn shape(d: &mut CadDocument, y: i32, layer: &str) -> Value {
    run(d, "rectangle.add", json!({"p1":[0,y],"p2":[10,y+10],"layer":layer}))["id"].clone()
}
fn line(d: &mut CadDocument, a: [i32; 2], b: [i32; 2], layer: &str) -> Value {
    run(d, "line.add", json!({"points":[a,b],"layer":layer}))["ids"][0].clone()
}
struct DrawingIds {
    a: Value,
    b: Value,
    member: Value,
    insert: Value,
    table: Value,
    source: Value,
    dim: Value,
}
fn drawing(change: &str) -> (CadDocument, DrawingIds) {
    let mut d = CadDocument::create(FILE, 420, 297).unwrap();
    run(&mut d, "layer.add", json!({"name":"Walls"}));
    run(&mut d, "layer.add", json!({"name":"Far"}));
    let a = shape(&mut d, 0, "Walls");
    let b = shape(&mut d, if matches!(change, "leave" | "order") { 0 } else { 40 }, "Far");
    let original = line(&mut d, [0, 80], [10, 80], "0");
    run(&mut d, "block.addDialog", json!({"name":"B","base":[0,80],"ids":[original],"keep":"delete"}));
    let saved = kition_cad_io::read(&d.save(Some(FILE)).unwrap(), FILE).unwrap();
    let member = json!(saved.block("B").unwrap().entities.iter().next().unwrap().handle.hex());
    let insert = run(&mut d, "block.insert", json!({"name":"B","at":[100,0]}))["id"].clone();
    run(&mut d, "textStyle.open", json!({"name":"S","height":2,"current":false}));
    let table = run(&mut d, "table.add", json!({"at":[150,0],"rows":2,"cols":2}))["id"].clone();
    let source = line(&mut d, [30, 0], [40, 0], "0");
    let dim = run(&mut d, "dimension.addLinear", json!({"source":source,"at":[30,5]}))["id"].clone();
    raw(&mut d, |d| {
        d.views.push(serde_json::from_value(json!({"name":"N","center":{"x":0,"y":0},"height":10,"width":10})).unwrap());
        d.ucss.push(
            serde_json::from_value(json!({"name":"N","origin":{"x":0,"y":0,"z":0},"xAxis":{"x":1,"y":0,"z":0},"yAxis":{"x":0,"y":1,"z":0}})).unwrap(),
        );
    });
    (d, DrawingIds { a, b, member, insert, table, source, dim })
}
fn address_steps(row: &str, ids: &DrawingIds) -> Value {
    let p = match row {
        "handle-color" => json!({"ids":[ids.a],"color":{"index":1}}),
        "handle-move" => return json!([{"command":"object.move","params":{"ids":[ids.a],"delta":[2,0]}}]),
        "point" => json!({"pick":[5,0],"aperture":0.1,"color":{"index":1}}),
        "window" | "crossing" | "fence" => {
            return json!([
                {"command":"select.set","params": if row == "fence" {json!({"fence":[[5,-1],[5,11]]})}
                    else {json!({"window":[[-1,-1],[11,11]],"crossing":row == "crossing"})}},
                {"command":"object.setProperties","params":{"color":{"index":1}}}
            ]);
        }
        "layer-name" => return json!([{"command":"layer.set","params":{"name":"Walls","color":{"index":1}}}]),
        "style-name" => return json!([{"command":"textStyle.open","params":{"name":"S","height":4,"current":false}}]),
        "block-name" => return json!([{"command":"block.insert","params":{"name":"B","at":[120,0]}}]),
        "table-index" => return json!([{"command":"table.set","params":{"id":ids.table,"row":0,"col":0,"text":"Mine"}}]),
        "snap" => return json!([{"command":"dimension.addLinear","params":{"source":ids.source,"at":[30,10]}}]),
        "dimension" => json!({"ids":[ids.dim],"color":{"index":1}}),
        "view-name" | "ucs-name" => {
            return json!([{"command":"namedObject.rename","params":{"table":if row == "view-name" {"view"} else {"ucs"},"from":"N","to":"Mine"}}]);
        }
        _ => panic!("unknown row {row}"),
    };
    json!([{"command":"object.setProperties","params":p}])
}
fn edit_address(d: &mut CadDocument, row: &str, change: &str, ids: &DrawingIds) {
    let target = if row == "table-index" {
        &ids.table
    } else if row == "dimension" {
        &ids.dim
    } else {
        &ids.a
    };
    match change {
        "same" | "other" | "delete" if matches!(row, "view-name" | "ucs-name") => {
            if change == "same" {
                run(d, "namedObject.rename", json!({"table":if row == "view-name" {"view"} else {"ucs"},"from":"N","to":"Theirs"}));
            } else {
                raw(d, |d| {
                    if row == "view-name" {
                        if change == "delete" {
                            d.views.clear();
                        } else {
                            d.views.get_mut(0).unwrap().center.x += 1.0;
                        }
                    } else if change == "delete" {
                        d.ucss.clear();
                    } else {
                        d.ucss.get_mut(0).unwrap().origin.x += 1.0;
                    }
                });
            }
        }
        "same" | "other" | "delete" if row == "style-name" => {
            run(
                d,
                if change == "delete" { "textStyle.delete" } else { "textStyle.open" },
                match change {
                    "delete" => json!({"name":"S"}),
                    "same" => json!({"name":"S","height":3,"current":false}),
                    _ => json!({"name":"S","widthFactor":2,"current":false}),
                },
            );
        }
        "same" | "other" | "delete" if row == "layer-name" => {
            if change == "delete" {
                run(d, "layer.deleteWithObjects", json!({"names":["Walls"]}));
            } else {
                run(
                    d,
                    "layer.set",
                    if change == "same" { json!({"name":"Walls","color":{"index":5}}) } else { json!({"name":"Walls","description":"Colleague"}) },
                );
            }
        }
        "same" | "other" | "delete" if row == "block-name" => raw(d, |d| {
            if change == "delete" {
                d.remove_entity(h(&ids.insert));
                d.blocks.remove("B");
            } else if let Some(b) = d.blocks.get_mut("B") {
                let b = Arc::make_mut(b);
                if change == "same" {
                    b.base.x += 1.0;
                } else {
                    b.entities.modify(h(&ids.member), |e| e.common.visible = false);
                }
            }
        }),
        "same" if row == "table-index" => {
            run(d, "table.set", json!({"id":ids.table,"row":0,"col":0,"text":"Theirs"}));
        }
        "other" if row == "table-index" => {
            run(d, "table.set", json!({"id":ids.table,"row":1,"col":1,"text":"Theirs"}));
        }
        "same" => {
            run(d, "object.setProperties", json!({"ids":[target],"color":{"index":5}}));
        }
        "other" => {
            run(d, "object.setProperties", json!({"ids":[target],"lineweight":{"kind":"width","width":30}}));
        }
        "delete" => {
            run(d, "object.delete", json!({"ids":[target]}));
        }
        "move" => {
            run(d, "object.move", json!({"ids":[ids.a],"delta":[0,20]}));
        }
        "rotate" => {
            run(d, "object.rotate", json!({"ids":[ids.a],"base":[0,0],"angle":45}));
        }
        "scale" => {
            run(d, "object.scale", json!({"ids":[ids.a],"base":[0,0],"factor":2}));
        }
        "enter" | "leave" => {
            run(d, "object.move", json!({"ids":[ids.b],"delta":[0,if change == "enter" {-40} else {40}]}));
        }
        "freeze" | "lock" | "off" => {
            let mut p = json!({"name":"Walls"});
            p[match change {
                "freeze" => "frozen",
                "lock" => "locked",
                _ => "on",
            }] = json!(change != "off");
            run(d, "layer.set", p);
        }
        "rename-layer" => {
            run(d, "layer.set", json!({"name":"Walls","newName":"Renamed"}));
        }
        "redefine" => raw(d, |d| {
            Arc::make_mut(d.blocks.get_mut("B").unwrap()).entities.modify(h(&ids.member), |e| {
                if let EntityKind::Line(l) = &mut e.kind {
                    l.b.x += 2.0;
                }
            });
        }),
        "explode" => {
            run(d, "object.explode", json!({"ids":[if row == "table-index" {&ids.insert} else {&ids.a}]}));
        }
        "source" => raw(d, |d| {
            d.modify_entity(h(&ids.source), |e| {
                if let EntityKind::Line(l) = &mut e.kind {
                    l.b.x += 2.0;
                }
            })
            .unwrap();
        }),
        "ucs" => raw(d, |d| {
            d.ucss.get_mut(0).unwrap().origin.x += 2.0;
        }),
        "units" => {
            run(d, "file.setUnits", json!({"insunits":1}));
        }
        "dimstyle" => {
            run(d, "dimensionStyle.open", json!({"name":"ISO-25","textHeight":4}));
        }
        "order" => {
            run(d, "arrange.bringToFront", json!({"ids":[ids.a]}));
        }
        "unrelated" => {
            run(d, "layer.add", json!({"name":"Unrelated"}));
        }
        _ => panic!("unknown change {change}"),
    }
}

/// `v`, a handle the person's editor answers, as an agent names it: `entity:<handle>`.
fn typed(v: &Value) -> Value {
    json!(format!("entity:{}", v.as_str().unwrap()))
}

/// The steps of a cell in the one form an agent writes them (decisions batch 4: ids typed, points
/// `{x, y}`, `object.set`, `dimension.add {type}`, `hatch.add {boundary}`, `file.properties {set}`,
/// `linetype.add`), or `None` when a step is a form an agent no longer has (a command kept for a
/// person, a pick point, a name, the selection, the current properties).
fn agent_form(steps: &Value) -> Option<Value> {
    let mut out = Vec::new();
    for step in steps.as_array()? {
        let p = &step["params"];
        let ids = |p: &Value| -> Option<Value> { Some(json!(p.get("ids")?.as_array()?.iter().map(typed).collect::<Vec<_>>())) };
        let (command, params) = match step["command"].as_str()? {
            "object.setProperties" => {
                let mut q = p.clone();
                q["ids"] = ids(p)?;
                ("object.set", q)
            }
            "object.move" => ("object.move", json!({"ids":ids(p)?,"delta":p["delta"]})),
            "table.set" => {
                let mut q = p.clone();
                q["id"] = typed(&p["id"]);
                ("table.set", q)
            }
            "dimension.addLinear" if p.get("source").is_none() => ("dimension.add", json!({"type":"linear","p1":p["p1"],"p2":p["p2"],"at":p["at"]})),
            "object.offset" => ("object.offset", json!({"id":typed(&p["id"]),"distance":p["distance"],"side":p["side"]})),
            "object.trim" | "object.extend" => {
                let mut q = p.clone();
                q["id"] = typed(&p["id"]);
                q["edges"] = json!(p["edges"].as_array()?.iter().map(typed).collect::<Vec<_>>());
                (if step["command"] == "object.trim" { "object.trim" } else { "object.extend" }, q)
            }
            "object.fillet" | "object.chamfer" => {
                let mut q = p.clone();
                q["id1"] = typed(&p["id1"]);
                q["id2"] = typed(&p["id2"]);
                (if step["command"] == "object.fillet" { "object.fillet" } else { "object.chamfer" }, q)
            }
            "hatch.add" => ("hatch.add", json!({"boundary":ids(p)?,"pattern":p["pattern"]})),
            "object.join" => ("object.join", json!({"ids":ids(p)?})),
            "property.linetypeScale" => ("file.properties", json!({"set":{"linetypeScale":p["scale"]}})),
            "point.style" => ("file.properties", json!({"set":{"pointMode":p["pdmode"]}})),
            "file.setUnits" => ("file.setUnits", json!({"lengthPrecision":p["luprec"]})),
            "file.setLimits" => ("file.setLimits", p.clone()),
            "property.linetype" if p.get("load").is_some() => ("linetype.add", json!({"name":p["load"]})),
            _ => return None,
        };
        out.push(json!({"command":command,"params":points(params)}));
    }
    Some(json!(out))
}

/// `params` with each point and displacement (`[x, y]`, or a list of them) as an agent writes it,
/// `{x, y}`.
fn points(mut params: Value) -> Value {
    let point = |v: &Value| -> Option<Value> {
        match v.as_array().map(Vec::as_slice) {
            Some([x, y]) if x.is_number() && y.is_number() => Some(json!({"x":x,"y":y})),
            _ => None,
        }
    };
    for v in params.as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
        if let Some(p) = point(v) {
            *v = p;
        } else if let Some(list) = v.as_array().and_then(|a| a.iter().map(point).collect::<Option<Vec<_>>>()).filter(|l| !l.is_empty()) {
            *v = json!(list);
        }
    }
    params
}

/// Runs `command` as the agent's call runs it (the kit's agent face), in the person's editor.
fn run_as_agent(d: &mut CadDocument, command: &str, params: Value) {
    use kition_cad_kit::engine::agent;
    d.execute(agent::CALL, agent::wrap(command, params)).unwrap_or_else(|e| panic!("{command}: {e}"));
}

#[derive(Default, Debug)]
struct Counts {
    /// Cells whose write is a form an agent no longer has: refused for it, the file unchanged.
    refused_forms: usize,
    cells: usize,
    wrong: usize,
    false_refusal: usize,
    wrong_reason: usize,
    failures: usize,
}
impl Counts {
    async fn cell(&mut self, f: &Fixture, row: &str, change: &str, steps: Value, want: char, basis: Value) {
        self.cells += 1;
        let before = f.disk();
        let Some(steps) = agent_form(&steps) else {
            // A form an agent no longer has: refused for its form (not as a conflict), nothing written.
            let error = f.call("run", json!({"basis":basis,"steps":steps})).await.expect_err("refused to an agent");
            assert_ne!(error["error"]["code"], "conflict", "{row}/{change}: refused for its form: {error}");
            assert_eq!(f.disk(), before, "refusal wrote {row}/{change}");
            self.refused_forms += 1;
            return;
        };
        let result = f.call("run", json!({"basis":basis,"steps":steps,"changes":"all"})).await;
        match (&result, want) {
            (Ok(_), 'A') => {
                // Independently run the same write on the colleague's file and compare saved geometry.
                // The current layer, styles and settings (kdm_model::is_current_var) are each
                // person's own: the matrix keeps those of the file it observed, whatever the
                // colleague saved as theirs.
                let mine = kition_cad_io::read(&f.observed, FILE).unwrap();
                let mut file = kition_cad_io::read(&before, FILE).unwrap();
                let oracle_bytes = if kdm_model::current_vars(&mine) != kdm_model::current_vars(&file) {
                    kdm_model::carry_current(&mine, &mut file);
                    kition_cad_io::write(&file, FILE).unwrap()
                } else {
                    before.clone()
                };
                let mut oracle = CadDocument::open(FILE, &oracle_bytes).unwrap();
                for step in steps.as_array().unwrap() {
                    run_as_agent(&mut oracle, step["command"].as_str().unwrap(), step["params"].clone());
                }
                let expected = kition_cad_io::read(&oracle.save(Some(FILE)).unwrap(), FILE).unwrap();
                let actual = kition_cad_io::read(&f.disk(), FILE).unwrap();
                assert_eq!(content(&actual), content(&expected), "saved result {row}/{change}");
            }
            (Ok(_), _) => {
                self.wrong += 1;
                println!("WRONG {row}/{change} want={want} got=apply");
            }
            (Err(e), _) if e["error"]["code"] == "conflict" => {
                assert_eq!(f.disk(), before, "refusal wrote {row}/{change}");
                if want == 'A' {
                    self.false_refusal += 1;
                    println!("FALSE {row}/{change}: {}", e["conflicts"]);
                } else {
                    let reason = match want {
                        'C' => "changed",
                        'D' => "deleted",
                        'R' => "relocated",
                        _ => panic!("expectation"),
                    };
                    if !e["conflicts"].as_array().unwrap().iter().any(|c| c["reason"] == reason) {
                        self.wrong_reason += 1;
                        println!("REASON {row}/{change} want={reason}: {}", e["conflicts"]);
                    }
                }
            }
            (Err(e), _) => {
                self.failures += 1;
                println!("FAILURE {row}/{change} want={want}: {}", e["error"]);
            }
        }
    }
    fn finish(&self, name: &str) {
        println!("MATRIX {name}: {self:?}");
        assert_eq!((self.wrong, self.false_refusal, self.wrong_reason, self.failures), (0, 0, 0, 0), "{name}: {self:?}");
    }
}
fn content(d: &Drawing) -> Value {
    let mut entities: Vec<_> = d.model.iter().map(|e| json!([e.common, e.kind]).to_string()).collect();
    entities.sort();
    let header: std::collections::BTreeMap<_, _> =
        d.header.vars.iter().filter(|(k, _)| !matches!(k.as_str(), "EXTMIN" | "EXTMAX" | "HANDSEED")).collect();
    json!({"entities":entities,"layers":d.layers,"linetypes":d.linetypes,"styles":d.text_styles,"dimstyles":d.dim_styles,"header":header,"views":d.views,"ucss":d.ucss})
}

async fn address_cells(selection_consumers: bool) {
    let mut counts = Counts::default();
    for &(row, expected) in ADDRESSES {
        let expected: Vec<_> = expected.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(expected.len(), CHANGES.len(), "row {row}");
        for (index, &change) in CHANGES.iter().enumerate() {
            let sdk_consumer = matches!(row, "window" | "crossing" | "fence") && matches!(change, "other" | "rename-layer" | "order");
            if sdk_consumer != selection_consumers {
                continue;
            }
            let (mut d, ids) = drawing(change);
            let f = Fixture::new(&mut d);
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            f.colleague(|d| edit_address(d, row, change, &ids));
            let refusals = counts.false_refusal;
            counts.cell(&f, row, change, address_steps(row, &ids), expected[index], basis).await;
            if selection_consumers {
                assert_eq!(expected[index], 'A', "the desired outcome remains apply");
                assert_eq!(counts.false_refusal, refusals, "selection consumer must apply: {row}/{change}");
            }
            f.kits.shutdown().await;
        }
    }
    if selection_consumers {
        println!("MATRIX address selection consumers: {counts:?}");
        assert_eq!((counts.cells, counts.wrong, counts.false_refusal, counts.wrong_reason, counts.failures), (9, 0, 0, 0, 0));
    } else {
        counts.finish("address");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn address_matrix_by_id_and_refused_by_point_name_or_selection() {
    address_cells(false).await;
}

// Each consumer is planned after its selector; the frozen apply cells remain mandatory.
#[tokio::test(flavor = "multi_thread")]
async fn address_matrix_selection_consumers_are_refused() {
    address_cells(true).await;
}

// Other source: move, delete, geometry, off, locked; then an unrelated entity move.
// review: JOIN/PEDIT joined-away source / locked follows the owner
// policy; the engine transaction enforces it.
const DERIVED: &[(&str, &str)] = &[
    ("object.trim", "CDCCAA"),
    ("object.extend", "CDCCAA"),
    ("object.fillet", "CDCACA"),
    ("object.chamfer", "CDCACA"),
    ("object.offset", "CDCAAA"),
    ("hatch-handles", "CDCAAA"),
    ("hatch-point", "CDCRAA"),
    ("dimension-object", "CDCAAA"),
    ("dimension-snap", "RDCAAA"),
    ("object.arrayPath", "CDCAAA"),
    ("array-dispatch", "CDCAAA"),
    ("object.join", "CDCACA"),
    ("pedit-join", "CDCACA"),
];
fn derived(row: &str) -> (CadDocument, Value, Value, Value) {
    let mut d = CadDocument::create(FILE, 420, 297).unwrap();
    run(&mut d, "layer.add", json!({"name":"Source"}));
    let far = line(&mut d, [0, 100], [10, 100], "0");
    let a = line(&mut d, [0, 0], [10, 0], "0");
    let source = match row {
        "object.trim" => line(&mut d, [5, -10], [5, 10], "Source"),
        "object.extend" => line(&mut d, [15, -10], [15, 10], "Source"),
        "object.fillet" | "object.chamfer" => line(&mut d, [10, 0], [10, 10], "Source"),
        "object.join" | "pedit-join" => line(&mut d, [10, 0], [20, 0], "Source"),
        "hatch-handles" | "hatch-point" => shape(&mut d, 20, "Source"),
        _ => line(&mut d, [30, 0], [40, 0], "Source"),
    };
    let (command, params) = match row {
        "object.trim" | "object.extend" => (row, json!({"id":a,"pick":[9,0],"edges":[source]})),
        "object.fillet" => (row, json!({"id1":a,"id2":source,"radius":1,"p1":[5,0],"p2":[10,5]})),
        "object.chamfer" => (row, json!({"id1":a,"id2":source,"d1":1,"d2":1,"p1":[5,0],"p2":[10,5]})),
        "object.offset" => (row, json!({"id":source,"distance":2,"side":[35,5]})),
        "hatch-handles" => ("hatch.add", json!({"ids":[source],"pattern":"SOLID"})),
        "hatch-point" => ("hatch.add", json!({"points":[[5,25]],"pattern":"SOLID"})),
        "dimension-object" => ("dimension.addLinear", json!({"source":source,"at":[35,5]})),
        "dimension-snap" => ("dimension.addLinear", json!({"p1":[30,0],"p2":[40,0],"at":[35,5]})),
        "object.arrayPath" => (row, json!({"ids":[a],"path":source,"count":3})),
        "array-dispatch" => ("object.array", json!({"kind":"path","ids":[a],"path":source,"count":3})),
        "object.join" => (row, json!({"ids":[a,source]})),
        "pedit-join" => ("polyline.edit", json!({"id":a,"option":"join","joinIds":[source]})),
        _ => panic!("unknown derived row"),
    };
    (d, json!([{"command":command,"params":params}]), source, far)
}
#[tokio::test(flavor = "multi_thread")]
async fn derived_geometry_matrix_of_kept_writes_and_refused_constructions() {
    let mut counts = Counts::default();
    for &(row, expected) in DERIVED {
        for (index, change) in ["move", "delete", "geometry", "off", "locked", "unrelated"].into_iter().enumerate() {
            let (mut d, steps, source, far) = derived(row);
            let f = Fixture::new(&mut d);
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            f.colleague(|d| match change {
                "move" | "unrelated" => {
                    run(d, "object.move", json!({"ids":[if change == "move" {&source} else {&far}],"delta":[1,0]}));
                }
                "delete" => {
                    run(d, "object.delete", json!({"ids":[source]}));
                }
                "geometry" => raw(d, |d| {
                    d.modify_entity(h(&source), |e| match &mut e.kind {
                        EntityKind::Line(l) => l.b.x += 2.0,
                        EntityKind::LwPolyline(p) => {
                            p.vertices.get_mut(1).unwrap().p.x += 2.0;
                        }
                        _ => panic!("source kind"),
                    })
                    .unwrap();
                }),
                "off" | "locked" => {
                    run(d, "layer.set", if change == "off" { json!({"name":"Source","on":false}) } else { json!({"name":"Source","locked":true}) });
                }
                _ => panic!("unknown change"),
            });
            counts.cell(&f, row, change, steps, expected.chars().nth(index).unwrap(), basis).await;
            f.kits.shutdown().await;
        }
    }
    counts.finish("derived");
}

#[tokio::test(flavor = "multi_thread")]
async fn stored_settings_matrix_of_drawing_settings_and_refused_current_properties() {
    // The last field: the setting is each person's own (the current colour, lineweight, text
    // style and linetype: kdm_model::CURRENT_VARS), so a colleague's is theirs and mine applies
    // (the saved file carries mine); the others are the drawing's, shared, and replacing one
    // holds the value I observed.
    let rows = [
        ("property.color", json!({"color":{"index":1}}), json!({"color":{"index":5}}), true),
        ("property.lineweight", json!({"lineweight":{"kind":"byLayer"}}), json!({"lineweight":{"kind":"byBlock"}}), true),
        ("property.linetypeScale", json!({"scale":2}), json!({"scale":3}), false),
        ("file.setUnits", json!({"luprec":2}), json!({"luprec":3}), false),
        ("file.setLimits", json!({"min":[0,0],"max":[100,100]}), json!({"min":[0,0],"max":[200,200]}), false),
        ("point.style", json!({"pdmode":2}), json!({"pdmode":3}), false),
        ("textStyle.setCurrent", json!({"name":"S"}), json!({"name":"T"}), true),
        ("property.linetype", json!({"current":"ByBlock"}), json!({"current":"Continuous"}), true),
    ];
    let mut counts = Counts::default();
    for (command, mine, theirs, own) in rows {
        for relevant in [true, false] {
            let (mut d, ids) = drawing("unrelated");
            run(&mut d, "textStyle.open", json!({"name":"T","current":false}));
            let f = Fixture::new(&mut d);
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            f.colleague(|d| {
                if relevant {
                    run(d, command, theirs.clone());
                } else {
                    run(d, "object.move", json!({"ids":[ids.b],"delta":[1,0]}));
                }
            });
            counts
                .cell(
                    &f,
                    command,
                    if relevant { "same" } else { "unrelated" },
                    json!([{"command":command,"params":mine}]),
                    if relevant && !own { 'C' } else { 'A' }, // same-field decision for shared settings
                    basis,
                )
                .await;
            f.kits.shutdown().await;
        }
    }
    counts.finish("settings");
}

#[tokio::test(flavor = "multi_thread")]
async fn current_style_matrix_is_refused_to_an_agent() {
    // The last field: the colleague changed their own current text or dimension style or their
    // own dimension settings (TEXTSTYLE, DIMSTYLE, the DIM* variables but DIMSCALE: each person's
    // own, kdm_model::is_current_var): my STYLE or DIMSTYLE, which makes the style my current one
    // and sets my DIM* variables to it, applies, and the saved file carries mine.
    let rows = [
        ("textStyle.open", json!({"name":"S"}), "textStyle.setCurrent", json!({"name":"T"}), true),
        ("dimensionStyle.open", json!({"name":"ISO-25"}), "dimensionStyle.setCurrent", json!({"name":"Standard"}), true),
        ("dimensionStyle.openManager", json!({"name":"ISO-25"}), "dimensionStyle.setCurrent", json!({"name":"Standard"}), true),
        ("dimensionStyle.setCurrent", json!({"name":"ISO-25"}), "dimensionStyle.setCurrent", json!({"name":"Standard"}), true),
        ("dimensionStyle.setCurrent", json!({"name":"ISO-25"}), "variable.set", json!({"name":"DIMASZ","value":3}), true),
    ];
    let mut counts = Counts::default();
    for (command, mine, other_command, theirs, own) in rows {
        for relevant in [true, false] {
            let (mut d, ids) = drawing("unrelated");
            run(&mut d, "textStyle.open", json!({"name":"T","current":false}));
            let f = Fixture::new(&mut d);
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            f.colleague(|d| {
                if relevant {
                    run(d, other_command, theirs.clone());
                } else {
                    run(d, "object.move", json!({"ids":[ids.b],"delta":[1,0]}));
                }
            });
            counts
                .cell(
                    &f,
                    command,
                    if relevant { other_command } else { "unrelated" },
                    json!([{"command":command,"params":mine}]),
                    if relevant && !own { 'C' } else { 'A' }, // same-field decision for shared settings
                    basis,
                )
                .await;
            f.kits.shutdown().await;
        }
    }
    counts.finish("current-styles");
}

#[tokio::test(flavor = "multi_thread")]
async fn library_matrix_of_linetype_loads_and_refused_base_or_current() {
    let mut counts = Counts::default();
    for row in ["base", "linetype-units", "linetype-loaded", "linetype-current"] {
        for relevant in [true, false] {
            let (mut d, ids) = drawing("unrelated");
            let f = Fixture::new(&mut d);
            let basis = f.call("inspect", json!({})).await.unwrap()["revision"].clone();
            f.colleague(|d| {
                if !relevant {
                    if row == "linetype-current" {
                        raw(d, |d| {
                            d.linetypes.iter_mut().find(|t| t.name == "Continuous").unwrap().description = "Colleague".into();
                        });
                    } else {
                        run(d, "object.move", json!({"ids":[ids.b],"delta":[1,0]}));
                    }
                } else {
                    match row {
                        "base" => {
                            run(d, "block.setBase", json!({"at":[2,2]}));
                        }
                        "linetype-units" => {
                            run(d, "variable.set", json!({"name":"MEASUREMENT","value":0}));
                        }
                        "linetype-loaded" => {
                            run(d, "property.linetype", json!({"load":"DASHED"}));
                        }
                        "linetype-current" => {
                            run(d, "property.linetype", json!({"current":"ByBlock"}));
                        }
                        _ => panic!("library row"),
                    }
                }
            });
            let (command, params) = match row {
                "base" => ("block.setBase", json!({"at":[1,1]})),
                "linetype-current" => ("property.linetype", json!({"current":"Continuous"})),
                _ => ("property.linetype", json!({"load":"DASHED"})),
            };
            counts
                .cell(
                    &f,
                    row,
                    if relevant { "same" } else { "unrelated" },
                    json!([{"command":command,"params":params}]),
                    // same-field decision: BASE replaces its observed setting. The current
                    // linetype is each person's own: a colleague's is theirs, mine applies.
                    if relevant && row != "linetype-current" { 'C' } else { 'A' },
                    basis,
                )
                .await;
            f.kits.shutdown().await;
        }
    }
    counts.finish("library-base");
}
