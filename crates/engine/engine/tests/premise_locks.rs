//! The decided lock policy applies to every entity mutation, including hooks.
use kition_cad_doc::{EntityKind, Handle};
use kition_cad_engine::Session;
use serde_json::{Value, json};

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap()
}
fn h(v: &Value) -> Handle {
    Handle::parse_hex(v.as_str().unwrap()).unwrap()
}

#[test]
fn locked_entity_writes_are_atomic_across_command_families() {
    let mut wrong = Vec::new();
    for case in [
        "object.breakAtPoint",
        "object.join",
        "polyline.edit",
        "pedit-secondary",
        "region.add",
        "revisionCloud.add",
        "wipeout.add",
        "block.addDialog",
        "block.add",
        "edit.replace",
        "purge-zero",
        "purge-text",
        "object.setProperties",
        "object.matchProperties",
        "dimension.override",
        "dimension.editText",
        "dimension.updateStyle",
        "dimension.disassociate",
        "dimension.reassociate",
        "layer.changeToCurrent",
        "layer.match",
        "table.set",
        "table.insertRow",
        "table.deleteRow",
        "table.insertColumn",
        "table.deleteColumn",
        "table.merge",
        "table.unmerge",
        "attribute.edit",
        "attribute.editGlobal",
        "attribute.sync",
        "constraint",
    ] {
        let mut s = Session::new();
        run(&mut s, "layer.add", json!({"name":"Locked"}));
        run(&mut s, "layer.setCurrent", json!({"name":"Locked"}));
        let a = run(&mut s, "line.add", json!({"points":[[0,0],[10,0]],"layer":"Locked"}))["handles"][0].clone();
        let b = run(&mut s, "line.add", json!({"points":[[10,0],[10,10]],"layer":"Locked"}))["handles"][0].clone();
        let circle = run(&mut s, "circle.add", json!({"center":[30,0],"radius":5,"layer":"Locked"}))["handle"].clone();
        let rect = run(&mut s, "rectangle.add", json!({"p1":[40,0],"p2":[50,10],"layer":"Locked"}))["handle"].clone();
        let text = run(&mut s, "text.add", json!({"at":[0,30],"text":"Before","height":2,"layer":"Locked"}))["handle"].clone();
        let dim = run(&mut s, "dimension.addLinear", json!({"object":a,"at":[5,-10],"layer":"Locked"}))["handle"].clone();
        let table = run(&mut s, "table.add", json!({"at":[0,50],"rows":3,"cols":3,"layer":"Locked"}))["handle"].clone();
        let att = run(&mut s, "attribute.define", json!({"at":[80,0],"tag":"CODE","default":"Before","height":2}))["handle"].clone();
        run(&mut s, "block.addDialog", json!({"name":"Attribute","base":[80,0],"handles":[att],"keep":"delete"}));
        let insert = run(&mut s, "block.insert", json!({"name":"Attribute","at":[80,0],"layer":"Locked"}))["handle"].clone();
        run(&mut s, "layer.setCurrent", json!({"name":"0"}));
        let source = run(&mut s, "line.add", json!({"points":[[90,0],[100,0]]}))["handles"][0].clone();
        if case == "pedit-secondary" {
            s.doc_mut().unwrap().modify_entity(h(&a), |e| e.common.layer = "0".into()).unwrap();
        }
        if case == "dimension.reassociate" {
            s.doc_mut()
                .unwrap()
                .modify_entity(h(&dim), |e| {
                    if let EntityKind::Dimension(dm) = &mut e.kind {
                        dm.assoc.clear();
                    }
                })
                .unwrap();
        }
        if case == "attribute.sync" {
            run(&mut s, "attribute.edit", json!({"handle":insert,"values":{"CODE":"Kept"}}));
            s.doc_mut()
                .unwrap()
                .modify_entity(h(&insert), |e| {
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.attribs.clear();
                    }
                })
                .unwrap();
        }
        if case == "purge-zero" {
            s.doc_mut()
                .unwrap()
                .modify_entity(h(&a), |e| {
                    if let EntityKind::Line(l) = &mut e.kind {
                        l.b = l.a;
                    }
                })
                .unwrap();
        }
        if case == "purge-text" {
            run(&mut s, "text.edit", json!({"handle":text,"text":""}));
        }
        if case == "table.unmerge" {
            run(&mut s, "table.merge", json!({"handle":table,"row":0,"col":0,"rows":2,"cols":2}));
        }
        if case == "dimension.updateStyle" {
            run(&mut s, "dimensionStyle.open", json!({"name":"Updated","textHeight":6}));
        }
        run(&mut s, "layer.set", json!({"name":"Locked","locked":true}));
        let (command, p) = match case {
            "object.breakAtPoint" => (case, json!({"handle":a,"at":[5,0]})),
            "object.join" => (case, json!({"handles":[a,b]})),
            "polyline.edit" | "pedit-secondary" => ("polyline.edit", json!({"handle":a,"option":"join","handles2":[b]})),
            "region.add" => (case, json!({"handles":[circle]})),
            "revisionCloud.add" => (case, json!({"handle":rect,"erase":true})),
            "wipeout.add" => (case, json!({"handle":rect,"erase":true})),
            "block.addDialog" | "block.add" => (case, json!({"name":"NewBlock","base":[0,0],"handles":[a],"keep":"delete"})),
            "edit.replace" => (case, json!({"text":"Before","replacement":"After","all":true})),
            "purge-zero" => ("file.purge", json!({"type":"zerolength"})),
            "purge-text" => ("file.purge", json!({"type":"emptytext"})),
            "object.setProperties" => (case, json!({"handles":[a],"color":"red"})),
            "object.matchProperties" => (case, json!({"source":source,"targets":[a]})),
            "dimension.override" => (case, json!({"handles":[dim],"DIMASZ":7})),
            "dimension.editText" => (case, json!({"handles":[dim],"mode":"left"})),
            "dimension.updateStyle" | "dimension.disassociate" | "dimension.reassociate" => (case, json!({"handles":[dim]})),
            "layer.changeToCurrent" => (case, json!({"handles":[a]})),
            "layer.match" => (case, json!({"handles":[a],"layer":"0"})),
            "table.set" => (case, json!({"handle":table,"row":0,"col":0,"text":"After"})),
            "table.insertRow" | "table.deleteRow" => (case, json!({"handle":table,"row":1})),
            "table.insertColumn" | "table.deleteColumn" => (case, json!({"handle":table,"col":1})),
            "table.merge" => (case, json!({"handle":table,"row":0,"col":0,"rows":2,"cols":2})),
            "table.unmerge" => (case, json!({"handle":table,"row":0,"col":0})),
            "attribute.edit" => (case, json!({"handle":insert,"values":{"CODE":"After"}})),
            "attribute.editGlobal" => (case, json!({"find":"Before","replace":"After"})),
            "attribute.sync" => (case, json!({"name":"Attribute"})),
            "constraint" => ("constraint.vertical", json!({"h1":a})),
            _ => unreachable!(),
        };
        let before = s.doc().unwrap().clone();
        let answer = s.execute(command, &p);
        if answer.is_ok() {
            wrong.push(case);
        } else {
            assert_eq!(s.doc().unwrap(), &before, "{case}: partial mutation");
        }
    }
    assert!(wrong.is_empty(), "locked writes applied: {wrong:?}");
}

#[test]
fn a_solver_cannot_move_a_locked_neighbour_of_an_unlocked_target() {
    let mut s = Session::new();
    run(&mut s, "layer.add", json!({"name":"Locked"}));
    let a = run(&mut s, "line.add", json!({"points":[[0,0],[10,0]]}))["handles"][0].clone();
    run(&mut s, "layer.setCurrent", json!({"name":"Locked"}));
    let b = run(&mut s, "line.add", json!({"points":[[10,0],[20,0]]}))["handles"][0].clone();
    run(&mut s, "constraint.coincident", json!({"h1":a,"p1":"end","h2":b,"p2":"start"}));
    run(&mut s, "layer.setCurrent", json!({"name":"0"}));
    run(&mut s, "layer.set", json!({"name":"Locked","locked":true}));
    let before = s.doc().unwrap().clone();
    assert!(s.execute("object.move", &json!({"handles":[a],"delta":[2,3]})).is_err());
    assert_eq!(s.doc().unwrap(), &before);
}

#[test]
fn an_idempotent_field_assignment_still_refuses_a_locked_target() {
    let mut s = Session::new();
    run(&mut s, "layer.add", json!({"name":"Locked"}));
    run(&mut s, "layer.setCurrent", json!({"name":"Locked"}));
    let a = run(&mut s, "line.add", json!({"points":[[0,0],[10,0]]}))["handles"][0].clone();
    run(&mut s, "layer.setCurrent", json!({"name":"0"}));
    run(&mut s, "layer.set", json!({"name":"Locked","locked":true}));
    let before = s.doc().unwrap().clone();
    assert!(s.execute("object.setProperties", &json!({"handles":[a],"color":"ByLayer"})).is_err());
    assert_eq!(s.doc().unwrap(), &before);
}
