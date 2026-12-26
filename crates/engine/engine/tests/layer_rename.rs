//! A renamed layer keeps its name everywhere the drawing uses it: also in the lists of a layout
//! viewport (frozen and coloured layers), on attributes, in saved layer states and in the layers
//! Layer Previous and Unisolate go back to.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_engine::Session;
use kition_cad_engine::doc::color::Color;
use kition_cad_engine::doc::{Drawing, EntityKind, Handle, LayerState, Space, Viewport};
use serde_json::json;

/// A drawing with the layers Walls and Doors and a layout whose viewport, on `on`, freezes Walls
/// and colours it.
fn drawing(on: &str) -> (Session, Handle) {
    let mut s = Session::new();
    for name in ["Walls", "Doors", "Views"] {
        s.execute("layer.add", &json!({ "name": name })).unwrap();
    }
    s.execute("layer.setCurrent", &json!({ "name": "Walls" })).unwrap();
    s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    s.execute("layer.setCurrent", &json!({ "name": "0" })).unwrap();
    s.execute("layout.add", &json!({ "name": "Sheet", "viewport": true })).unwrap();
    let viewport = {
        let d = s.doc_mut().unwrap();
        let layout = d.layouts.iter().find(|l| l.name == "Sheet").unwrap();
        let viewport = layout.entities.iter().filter(|e| matches!(e.kind, EntityKind::Viewport(_))).last().unwrap().handle;
        d.modify_entity(viewport, |e| {
            e.common.layer = on.to_owned();
            if let EntityKind::Viewport(v) = &mut e.kind {
                v.frozen_layers = vec!["walls".into(), "Doors".into()];
                v.layer_colors = vec![("Walls".into(), Color::Index(1)), ("Doors".into(), Color::Index(2))];
            }
        })
        .unwrap();
        viewport
    };
    // A command takes the lists into its step, so that Undo of the next one leaves them.
    s.execute("layer.add", &json!({ "name": "Roof" })).unwrap();
    (s, viewport)
}

fn viewport(s: &Session, h: Handle) -> Viewport {
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Viewport(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// A reference to a block with an attribute definition; its attribute is on Walls.
fn reference(s: &mut Session) -> Handle {
    let tag = s.execute("attribute.define", &json!({ "at": [80, 0], "tag": "CODE", "default": "A1", "height": 2 })).unwrap()["id"].clone();
    s.execute("block.addDialog", &json!({ "name": "Door", "base": [80, 0], "ids": [tag], "keep": "delete" })).unwrap();
    let insert = s.execute("block.insert", &json!({ "name": "Door", "at": [80, 0] })).unwrap()["id"].clone();
    let insert = Handle::parse_hex(insert.as_str().unwrap()).unwrap();
    s.doc_mut()
        .unwrap()
        .modify_entity(insert, |e| {
            let EntityKind::Insert(i) = &mut e.kind else { panic!("a reference") };
            i.attribs[0].props.layer = Some("Walls".into());
        })
        .unwrap();
    insert
}

#[test]
fn a_viewport_keeps_a_renamed_layer_frozen_and_coloured() {
    let (mut s, h) = drawing("Views");
    s.execute("layer.set", &json!({ "name": "Walls", "newName": "Outer walls" })).unwrap();
    let v = viewport(&s, h);
    assert_eq!(v.frozen_layers, vec!["Outer walls", "Doors"]);
    assert_eq!(v.layer_colors, vec![("Outer walls".to_owned(), Color::Index(1)), ("Doors".to_owned(), Color::Index(2))]);
    assert!(s.doc().unwrap().model.iter().all(|e| e.common.layer == "Outer walls"));
    // One step: Undo gives all of it the old name.
    s.undo().unwrap();
    assert_eq!(viewport(&s, h).frozen_layers, vec!["walls", "Doors"]);
}

/// A layer's new name is no change of the viewports that name it: they may be on a locked layer.
#[test]
fn a_viewport_on_a_locked_layer_follows_the_new_name() {
    let (mut s, h) = drawing("Views");
    s.execute("layer.set", &json!({ "name": "Views", "locked": true })).unwrap();
    s.execute("layer.set", &json!({ "name": "Walls", "newName": "Outer walls" })).unwrap();
    assert_eq!(viewport(&s, h).frozen_layers, vec!["Outer walls", "Doors"]);
}

#[test]
fn saved_layers_and_attributes_follow_the_new_name() {
    let (mut s, _) = drawing("Views");
    let insert = reference(&mut s);
    {
        let d = s.doc_mut().unwrap();
        let layers = d.layers.clone();
        d.layer_states.push(LayerState { name: "Survey".into(), layers });
    }
    s.execute("layer.setCurrent", &json!({ "name": "Walls" })).unwrap();
    s.execute("layer.set", &json!({ "name": "Walls", "newName": "Outer walls" })).unwrap();
    let d = s.doc().unwrap();
    let EntityKind::Insert(i) = &d.entity(insert).unwrap().kind else { panic!("a reference") };
    assert_eq!(i.attribs[0].props.layer.as_deref(), Some("Outer walls"));
    let saved: Vec<&str> = d.layer_states[0].layers.iter().map(|l| l.name.as_str()).collect();
    assert!(saved.contains(&"Outer walls") && !saved.contains(&"Walls"), "{saved:?}");
    assert_eq!(d.header.str("CLAYER", "0"), "Outer walls");
    assert_eq!(d.space_of(insert), Some(Space::Model));
    // Layer Previous goes back to the layers as they were, by the names they have.
    s.execute("layer.previous", &json!({})).unwrap();
    let names: Vec<&str> = s.doc().unwrap().layers.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Outer walls") && !names.contains(&"Walls"), "{names:?}");
}

/// Unisolate puts a whole list of layers back. That list had the old name, so what followed the new
/// one named a layer that was gone, here and in the saved file.
#[test]
fn a_layer_renamed_while_another_is_isolated_keeps_its_new_name() {
    let (mut s, _) = drawing("Views");
    reference(&mut s);
    s.execute("layer.setCurrent", &json!({ "name": "Doors" })).unwrap();
    let door = s.execute("line.add", &json!({ "points": [[0, 20], [10, 20]] })).unwrap()["ids"][0].clone();
    s.execute("layer.isolate", &json!({ "ids": [door] })).unwrap();
    assert!(!s.doc().unwrap().layer("Walls").unwrap().on);
    s.execute("layer.set", &json!({ "name": "Walls", "newName": "Outer walls" })).unwrap();
    s.execute("layer.unisolate", &json!({})).unwrap();
    let here = s.doc().unwrap();
    let file = kition_cad_io::read(&kition_cad_io::write(here, "plan.dxf").unwrap(), "plan.dxf").unwrap();
    for (d, which) in [(here, "here"), (&file, "in the file")] {
        assert!(d.layer("Outer walls").unwrap().on && d.layer("Walls").is_none(), "{which}: {:?}", d.layers);
        let (viewports, attributes) = names_used(d);
        for names in [&viewports, &attributes] {
            assert!(names.contains(&"Outer walls") && names.iter().all(|name| d.layer(name).is_some()), "{which}: {names:?}");
        }
    }
}

/// The layers a drawing's viewports freeze, and those its attributes are on.
fn names_used(d: &Drawing) -> (Vec<&str>, Vec<&str>) {
    let (mut viewports, mut attributes) = (Vec::new(), Vec::new());
    for e in d.model.iter().chain(d.layouts.iter().flat_map(|layout| layout.entities.iter())) {
        match &e.kind {
            EntityKind::Viewport(v) => viewports.extend(v.frozen_layers.iter().map(String::as_str)),
            EntityKind::Insert(i) => attributes.extend(i.attribs.iter().filter_map(|a| a.props.layer.as_deref())),
            _ => {}
        }
    }
    (viewports, attributes)
}
