//! Command-level round trips: a realistic drawing made only with commands survives SAVEAS and
//! OPEN of DXF, the kit's native format, through the real reader and writer (`kition-cad-io`).
//! (DWG is not round-tripped here; its losses are listed in `cad.file.drawings`.) The whole
//! drawing is compared in its id-blind canonical form (`kdm_model::canonical`: constraint ids
//! renumbered and the next handle zeroed), so any entity, table or property the file drops fails
//! the test.
//!
//! The first save adds what the writer derives from the drawing, which [`as_saved`] sets aside:
//! the file's own header values (`ACADVER`: the writer writes R2000, `AC1015`; `DWGCODEPAGE`,
//! `EXTMIN`/`EXTMAX`, `HANDSEED`), each dimension's drawn geometry as an anonymous `*D` block
//! (kept as the dimension's `block` until an edit regenerates it), the text position of a
//! dimension whose text the user did not move (`text_mid` is authoritative only with
//! `user_text_pos`). The LAYERP command's previous-layer snapshot (`KITION_CAD_LAYERP`) is one
//! person's editing state, not drawing content: each person's own (`kdm_model::CURRENT_VARS`, which
//! `canonical` leaves out), and the writer does not write it (LAYERP's history is kept for
//! the session only, and the DXF Reference has no header variable for it). Saving the reopened drawing again
//! must then reproduce it exactly, apart from the header values every save computes afresh.

use kition_cad_engine::Session;
use kition_cad_engine::cmd::file::{IoHooks, set_io};
use serde_json::{Value, json};

fn real_files() {
    set_io(IoHooks {
        read: |bytes, name| kition_cad_io::read(bytes, name).map_err(|e| e.to_string()),
        write: |d, name| kition_cad_io::write(d, name).map_err(|e| e.to_string()),
    });
}

fn ok(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
}

fn handle(r: &Value) -> Value {
    r.get("id").cloned().unwrap_or_else(|| r["ids"][0].clone())
}

/// The first JSON pointer at which two drawings differ, for a readable failure.
fn first_difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => x
            .keys()
            .chain(y.keys())
            .find_map(|k| first_difference(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{at}/{k}"))),
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().find_map(|(i, (u, v))| first_difference(u, v, &format!("{at}/{i}")))
        }
        _ if a == b => None,
        _ => Some(format!("{at}: {a} != {b}")),
    }
}

/// Header values the writer computes for the file it writes (see the module comment).
const FILE_HEADER: &[&str] = &["ACADVER", "DWGCODEPAGE", "EXTMIN", "EXTMAX", "HANDSEED"];

/// `canonical` without the header values the writer computes afresh on every save.
fn without_file_header(mut v: Value) -> Value {
    if let Some(vars) = v.pointer_mut("/header/vars").and_then(Value::as_object_mut) {
        vars.retain(|k, _| !FILE_HEADER.contains(&k.as_str()));
    }
    v
}

/// `canonical` without what the first save derives from the drawing (see the module comment).
fn as_saved(v: Value) -> Value {
    let mut v = without_file_header(v);
    if let Some(blocks) = v.get_mut("blocks").and_then(Value::as_object_mut) {
        blocks.retain(|name, b| !(name.starts_with("*D") && b.pointer("/block/anonymous") == Some(&json!(true))));
    }
    fn dimensions(v: &mut Value) {
        match v {
            Value::Object(o) => {
                if o.get("kind") == Some(&json!("dimension")) && o.contains_key("userTextPos") {
                    o.remove("block");
                    if o.get("userTextPos") == Some(&json!(false)) {
                        o.remove("textMid");
                    }
                }
                o.values_mut().for_each(dimensions);
            }
            Value::Array(a) => a.iter_mut().for_each(dimensions),
            _ => {}
        }
    }
    dimensions(&mut v);
    v
}

fn reopen(s: &mut Session, path: &str) -> Session {
    ok(s, "file.saveAs", json!({ "path": path }));
    let mut reopened = Session::empty();
    ok(&mut reopened, "file.open", json!({ "path": path }));
    reopened
}

/// SAVEAS the drawing as DXF, OPEN it in a fresh session, and compare; then save the reopened
/// drawing again and require it to come back exactly.
fn survives_save_and_reopen(s: &mut Session, name: &str) {
    real_files();
    let before = as_saved(kdm_model::canonical(s.doc().unwrap()));
    let dir = std::env::temp_dir().join(format!("kition-cad-roundtrip-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ext = "dxf";
    let first = dir.join(format!("{name}.{ext}")).to_string_lossy().into_owned();
    let mut reopened = reopen(s, &first);
    let after = kdm_model::canonical(reopened.doc().unwrap());
    if let Some(d) = first_difference(&before, &as_saved(after.clone()), "") {
        panic!("saving as .{ext} and opening it again changed the drawing at {d}");
    }
    let second = dir.join(format!("{name}-again.{ext}")).to_string_lossy().into_owned();
    let again = kdm_model::canonical(reopen(&mut reopened, &second).doc().unwrap());
    if let Some(d) = first_difference(&without_file_header(after), &without_file_header(again), "") {
        panic!("saving the reopened .{ext} drawing again changed it at {d}");
    }

    std::fs::remove_dir_all(&dir).ok();
}

fn kinds(s: &Session) -> Vec<String> {
    s.doc().unwrap().model.iter().map(|e| format!("{:?}", e.kind).split(['(', ' ', '{']).next().unwrap().to_string()).collect()
}

#[test]
fn lines_curves_and_polylines_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "line.add", json!({ "points": [[0, 0], [100, 0], [100, 50]] }));
    ok(&mut s, "circle.add", json!({ "center": [20, 20], "radius": 7.5 }));
    ok(&mut s, "arc.add", json!({ "center": [60, 20], "radius": 10, "start": 0, "end": 135 }));
    ok(&mut s, "polyline.add", json!({ "vertices": [[0, 60], [30, 60], [30, 90], [0, 90]], "closed": true }));
    ok(&mut s, "rectangle.add", json!({ "p1": [50, 60], "p2": [80, 80] }));
    let k = kinds(&s);
    assert_eq!(k.iter().filter(|k| *k == "Line").count(), 2, "{k:?}");
    assert!(["Circle", "Arc", "LwPolyline"].iter().all(|w| k.iter().any(|k| k == w)), "{k:?}");
    survives_save_and_reopen(&mut s, "geometry");
}

#[test]
fn text_and_mtext_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "text.add", json!({ "at": [5, 5], "text": "Plan A", "height": 2.5, "align": "left", "verticalAlign": "top" }));
    ok(
        &mut s,
        "multilineText.add",
        json!({ "at": [5, 20], "text": "Line one\nLine two", "attach": "bottomRight", "lineSpacing": 1.25, "lineSpacingExact": true }),
    );
    let k = kinds(&s);
    assert!(k.contains(&"Text".to_string()) && k.contains(&"MText".to_string()), "{k:?}");
    survives_save_and_reopen(&mut s, "text");
}

#[test]
fn layers_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "layer.add", json!({ "name": "Walls", "color": {"index": 1}, "current": true }));
    ok(&mut s, "line.add", json!({ "points": [[0, 0], [50, 0]] }));
    ok(&mut s, "layer.add", json!({ "name": "Furniture" }));
    ok(&mut s, "layer.set", json!({ "name": "Furniture", "frozen": true, "color": {"index": 3} }));
    ok(&mut s, "layer.setCurrent", json!({ "name": "0" }));
    ok(&mut s, "circle.add", json!({ "center": [10, 10], "radius": 2 }));
    let d = s.doc().unwrap();
    assert!(d.model.iter().any(|e| e.common.layer == "Walls"));
    survives_save_and_reopen(&mut s, "layers");
}

#[test]
fn blocks_and_inserts_survive_save_and_reopen() {
    let mut s = Session::new();
    let a = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 0], [10, 0]] })));
    let b = handle(&ok(&mut s, "circle.add", json!({ "center": [5, 5], "radius": 3 })));
    ok(&mut s, "block.addDialog", json!({ "name": "Washer", "base": [0, 0], "ids": [a, b], "keep": "convert" }));
    ok(&mut s, "block.insert", json!({ "name": "Washer", "at": [100, 0] }));
    ok(&mut s, "block.insert", json!({ "name": "Washer", "at": [200, 50] }));
    // The originals became an insert too (`keep: convert`).
    assert_eq!(kinds(&s).iter().filter(|k| *k == "Insert").count(), 3, "{:?}", kinds(&s));
    survives_save_and_reopen(&mut s, "blocks");
}

#[test]
fn dimensions_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "line.add", json!({ "points": [[0, 0], [40, 0]] }));
    ok(&mut s, "dimension.addLinear", json!({ "p1": [0, 0], "p2": [40, 0], "at": [20, -6] }));
    ok(&mut s, "dimension.addAligned", json!({ "p1": [0, 10], "p2": [30, 30], "at": [10, 30] }));
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [80, 20], "radius": 10 })));
    ok(&mut s, "dimension.addRadius", json!({ "id": c, "at": [95, 25] }));
    assert_eq!(kinds(&s).iter().filter(|k| *k == "Dimension").count(), 3, "{:?}", kinds(&s));
    survives_save_and_reopen(&mut s, "dimensions");
}

#[test]
fn modified_and_arrayed_objects_survive_save_and_reopen() {
    let mut s = Session::new();
    let l = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 0], [10, 0]] })));
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [20, 0], "radius": 2 })));
    ok(&mut s, "object.move", json!({ "ids": [l], "delta": [3, 2] }));
    ok(&mut s, "object.rotate", json!({ "ids": [l], "base": [0, 0], "angle": 30 }));
    ok(&mut s, "object.scale", json!({ "ids": [c], "base": [20, 0], "factor": 2 }));
    ok(&mut s, "object.copy", json!({ "ids": [c], "delta": [0, 30] }));
    ok(&mut s, "object.mirror", json!({ "ids": [l], "p1": [-1, 0], "p2": [-1, 1] }));
    ok(&mut s, "object.array", json!({ "kind": "polar", "ids": [c], "center": [0, 0], "count": 3 }));
    let r = handle(&ok(&mut s, "rectangle.add", json!({ "p1": [40, 40], "p2": [60, 60] })));
    ok(&mut s, "hatch.add", json!({ "ids": [r] }));
    assert!(kinds(&s).iter().any(|k| k == "Hatch"), "{:?}", kinds(&s));
    survives_save_and_reopen(&mut s, "modify");
}

/// The drawing `s` saved as DXF and opened again in a fresh session, to compare what a read
/// command answers after the reopen with what it answered before the save.
fn reopened(s: &mut Session, name: &str) -> Session {
    real_files();
    let dir = std::env::temp_dir().join(format!("kition-cad-reads-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let again = reopen(s, &dir.join(format!("{name}.dxf")).to_string_lossy());
    std::fs::remove_dir_all(&dir).ok();
    again
}

/// The stored form of the object a command answered with (`id`).
fn entity(s: &Session, id: &Value) -> kition_cad_doc::EntityKind {
    let h = id.as_str().and_then(kition_cad_doc::Handle::parse_hex).unwrap_or_else(|| panic!("{id} is not an object id"));
    s.doc().unwrap().entity(h).unwrap_or_else(|| panic!("no object {id}")).kind.clone()
}

fn dimension(s: &Session, id: &Value) -> kition_cad_doc::Dimension {
    match entity(s, id) {
        kition_cad_doc::EntityKind::Dimension(d) => d,
        k => panic!("{id} is not a dimension: {k:?}"),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The names in a style list's `styles`, whether each is a name or a style with a `name`.
fn style_names(list: &Value) -> Vec<String> {
    list["styles"].as_array().unwrap().iter().map(|st| st.get("name").unwrap_or(st).as_str().unwrap().to_string()).collect()
}

#[test]
fn text_styles_and_edited_text_survive_save_and_reopen() {
    use kition_cad_doc::EntityKind;
    let mut s = Session::new();
    ok(&mut s, "textStyle.open", json!({ "name": "Notes", "fontFamily": "romans.shx", "widthFactor": 0.8, "oblique": 15 }));
    ok(&mut s, "textStyle.open", json!({ "name": "Draft", "height": 3.5, "current": false }));
    ok(&mut s, "textStyle.rename", json!({ "from": "Draft", "to": "Titles" }));
    ok(&mut s, "textStyle.open", json!({ "name": "Scratch", "current": false }));
    ok(&mut s, "textStyle.delete", json!({ "name": "Scratch" }));
    let t = handle(&ok(&mut s, "text.add", json!({ "at": [0, 0], "text": "Room 101", "height": 2.5, "rotation": 30, "align": "center" })));
    let m = handle(&ok(
        &mut s,
        "multilineText.add",
        json!({ "at": [0, 20], "text": "Kitchen\nPantry", "height": 2, "width": 40, "attach": "center", "rotation": 15, "style": "Titles", "lineSpacing": 1.5 }),
    ));
    ok(&mut s, "text.edit", json!({ "id": t, "text": "Room 102" }));
    ok(&mut s, "text.edit", json!({ "id": m, "text": "Kitchen\nStore" }));
    ok(&mut s, "textStyle.setCurrent", json!({ "name": "Titles" }));
    let styles = ok(&mut s, "textStyle.list", json!({}));
    assert_eq!(styles["current"], "Titles", "{styles}");
    assert_eq!(style_names(&styles), ["Standard", "Notes", "Titles"], "{styles}");
    let notes = &styles["styles"][1];
    assert!(notes["fontFamily"] == "romans.shx" && near(notes["widthFactor"].as_f64().unwrap(), 0.8), "{notes}");
    assert!(near(styles["styles"][2]["height"].as_f64().unwrap(), 3.5), "{styles}");
    match entity(&s, &t) {
        EntityKind::Text(x) => assert!(x.value == "Room 102" && x.style == "Notes" && near(x.rotation, 30f64.to_radians()), "{x:?}"),
        k => panic!("{k:?}"),
    }
    match entity(&s, &m) {
        EntityKind::MText(x) => assert!(x.contents == "Kitchen\\PStore" && x.style == "Titles" && x.attach == 5, "{x:?}"),
        k => panic!("{k:?}"),
    }
    survives_save_and_reopen(&mut s, "text-styles");
    assert_eq!(ok(&mut reopened(&mut s, "text-styles"), "textStyle.list", json!({})), styles);
}

#[test]
fn hatches_gradients_boundaries_and_regions_survive_save_and_reopen() {
    use kition_cad_doc::EntityKind;
    use kition_cad_doc::color::{Color, Rgb};
    let mut s = Session::new();
    ok(&mut s, "rectangle.add", json!({ "p1": [0, 0], "p2": [20, 20] }));
    let picked = handle(&ok(&mut s, "hatch.add", json!({ "points": [[5, 5]], "pattern": "ANSI31", "scale": 2, "angle": 45 })));
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [40, 10], "radius": 8 })));
    // Not here: a gradient's `angle`; the hatch keeps it as its angle, which comes back from DXF as 0.
    let g = handle(&ok(&mut s, "hatch.addGradient", json!({ "ids": [c], "color1": {"index": 1}, "color2": {"rgb": "#0040C0"} })));
    let r = handle(&ok(&mut s, "rectangle.add", json!({ "p1": [60, 0], "p2": [80, 20] })));
    let solid = handle(&ok(&mut s, "hatch.add", json!({ "ids": [r], "pattern": "SOLID" })));
    ok(&mut s, "hatch.edit", json!({ "ids": [picked], "pattern": "ANSI37", "scale": 3, "angle": 15 }));
    let b = ok(&mut s, "boundary.add", json!({ "points": [[70, 10]] }));
    let round = handle(&ok(&mut s, "circle.add", json!({ "center": [100, 10], "radius": 5 })));
    ok(&mut s, "region.add", json!({ "ids": [round] }));
    match entity(&s, &picked) {
        EntityKind::Hatch(h) => assert!(h.pattern == "ANSI37" && near(h.scale, 3.0) && near(h.angle, 15f64.to_radians()), "{h:?}"),
        k => panic!("{k:?}"),
    }
    match entity(&s, &g) {
        EntityKind::Hatch(h) => {
            let gr = h.gradient.as_ref().unwrap_or_else(|| panic!("{h:?}"));
            assert!(gr.color1 == Color::Index(1) && gr.color2 == Color::True(Rgb(0x00, 0x40, 0xC0)), "{h:?}");
        }
        k => panic!("{k:?}"),
    }
    assert!(matches!(entity(&s, &solid), EntityKind::Hatch(h) if h.solid));
    assert_eq!(b["ids"].as_array().map(Vec::len), Some(1), "{b}");
    assert!(matches!(entity(&s, &b["ids"][0]), EntityKind::LwPolyline(_)));
    assert!(matches!(entity(&s, &round), EntityKind::LwPolyline(_)));
    assert_eq!(kinds(&s).iter().filter(|k| *k == "Hatch").count(), 3, "{:?}", kinds(&s));
    survives_save_and_reopen(&mut s, "hatches");
}

#[test]
fn tables_and_table_styles_survive_save_and_reopen() {
    use kition_cad_doc::EntityKind;
    let mut s = Session::new();
    let styles = ok(&mut s, "tableStyle.open", json!({ "name": "Schedule", "textHeight": 3, "margin": 1.5, "title": true, "header": true }));
    assert_eq!(styles["current"], "Schedule", "{styles}");
    let t = handle(&ok(
        &mut s,
        "table.add",
        json!({
            "at": [0, 0], "rows": 3, "cols": 3, "colWidth": 30, "title": "Doors", "header": ["Mark", "Width", "Height"],
            "cells": [["D1", "900", "2100"], ["D2", "800", "2100"], ["D3", "700", "2000"]],
        }),
    ));
    // Rows: the title, the header, then D1, D2, D3.
    ok(&mut s, "table.set", json!({ "id": t, "row": 2, "col": 1, "text": "910" }));
    ok(&mut s, "table.insertRow", json!({ "id": t, "row": 5, "height": 9 }));
    ok(&mut s, "table.set", json!({ "id": t, "row": 5, "col": 0, "text": "D4" }));
    ok(&mut s, "table.deleteRow", json!({ "id": t, "row": 3 }));
    ok(&mut s, "table.insertColumn", json!({ "id": t, "col": 1, "width": 20 }));
    ok(&mut s, "table.set", json!({ "id": t, "row": 1, "col": 1, "text": "Type" }));
    ok(&mut s, "table.deleteColumn", json!({ "id": t, "col": 3 }));
    ok(&mut s, "table.merge", json!({ "id": t, "row": 2, "col": 1, "rows": 2, "cols": 1 }));
    ok(&mut s, "table.merge", json!({ "id": t, "row": 4, "col": 1, "rows": 1, "cols": 2 }));
    ok(&mut s, "table.unmerge", json!({ "id": t, "row": 4, "col": 2 }));
    let EntityKind::Table(table) = entity(&s, &t) else { panic!("{t} is not a table") };
    let texts: Vec<Vec<&str>> = table.cells.iter().map(|row| row.iter().map(|c| c.text.as_str()).collect()).collect();
    assert_eq!(texts, [vec!["Doors", "", ""], vec!["Mark", "Type", "Width"], vec!["D1", "", "910"], vec!["D3", "", "700"], vec!["D4", "", ""]]);
    let merged: Vec<_> = table.cells.iter().map(|row| row.iter().map(|c| c.merged).collect::<Vec<_>>()).collect();
    assert_eq!(merged[0][0], Some((1, 3)), "{merged:?}");
    assert_eq!(merged[2][1], Some((2, 1)), "{merged:?}");
    assert_eq!(merged[4][1], None, "{merged:?}");
    // The columns are 30, 20 and 30 wide.
    let width = ok(&mut s, "object.properties", json!({ "ids": [t] }))["objects"][0]["extents"]["width"].as_f64();
    assert!(width.is_some_and(|w| near(w, 80.0)), "{width:?}");
    assert!(table.row_heights.len() == 5 && near(table.row_heights[4], 9.0), "{:?}", table.row_heights);
    assert!(table.style == "Schedule" && near(table.text_height, 3.0), "{table:?}");
    survives_save_and_reopen(&mut s, "tables");
}

#[test]
fn dimensions_of_every_kind_survive_save_and_reopen() {
    use kition_cad_doc::DimKind;
    let mut s = Session::new();
    let l = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 0], [40, 0]] })));
    let mut ids = vec![handle(&ok(&mut s, "dimension.addLinear", json!({ "source": l, "at": [20, -8] })))];
    ids.extend(ok(&mut s, "dimension.addContinue", json!({ "points": [[70, 0]] }))["ids"].as_array().unwrap().iter().cloned());
    ids.extend(ok(&mut s, "dimension.addBaseline", json!({ "points": [[90, 0]] }))["ids"].as_array().unwrap().iter().cloned());
    ids.push(handle(&ok(&mut s, "dimension.add", json!({ "p1": [0, 0], "p2": [0, 30], "at": [-10, 15], "rotation": 90 }))));
    ids.push(handle(&ok(&mut s, "dimension.addAligned", json!({ "p1": [10, 10], "p2": [30, 30], "at": [15, 30] }))));
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [80, 40], "radius": 10 })));
    ids.push(handle(&ok(&mut s, "dimension.addRadius", json!({ "id": c, "at": [95, 45] }))));
    ids.push(handle(&ok(&mut s, "dimension.addDiameter", json!({ "id": c, "at": [65, 35] }))));
    let a = handle(&ok(&mut s, "arc.add", json!({ "center": [140, 20], "radius": 15, "start": 0, "end": 90 })));
    ids.push(handle(&ok(&mut s, "dimension.addArcLength", json!({ "id": a, "at": [155, 35] }))));
    ids.push(handle(&ok(&mut s, "dimension.addAngular", json!({ "arc": a, "at": [150, 30] }))));
    ids.push(handle(&ok(&mut s, "dimension.addAngular", json!({ "vertex": [0, 60], "p1": [20, 60], "p2": [0, 80], "at": [10, 70] }))));
    ids.push(handle(&ok(&mut s, "dimension.addOrdinate", json!({ "feature": [40, 0], "leader": [40, -20] }))));
    let q1 = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 100], [20, 100]] })));
    let q2 = handle(&ok(&mut s, "line.add", json!({ "points": [[30, 100], [50, 110]] })));
    ids.extend(ok(&mut s, "dimension.addQuick", json!({ "ids": [q1, q2], "at": [0, 90] }))["ids"].as_array().unwrap().iter().cloned());
    let kinds: Vec<&str> = ids
        .iter()
        .map(|id| match dimension(&s, id).kind {
            DimKind::Linear { .. } => "linear",
            DimKind::Aligned => "aligned",
            DimKind::Radius => "radius",
            DimKind::Diameter => "diameter",
            DimKind::ArcLength => "arcLength",
            DimKind::Angular3P => "angular",
            DimKind::Ordinate { .. } => "ordinate",
            DimKind::Angular => "angular2L",
        })
        .collect();
    assert_eq!(kinds[..4], ["linear"; 4]);
    assert_eq!(kinds[4..], ["aligned", "radius", "diameter", "arcLength", "angular", "angular", "ordinate", "linear", "linear", "linear"]);
    // The continued and the baseline dimension measure on from the first one's points.
    let (first, next, base) = (dimension(&s, &ids[0]), dimension(&s, &ids[1]), dimension(&s, &ids[2]));
    assert!(next.p13 == first.p14 && near(next.p14.x, 70.0) && near(base.p14.x, 90.0), "{next:?} {base:?}");
    assert!(!first.assoc.is_empty(), "{first:?}");
    survives_save_and_reopen(&mut s, "dimension-kinds");
}

#[test]
fn dimension_edits_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "line.add", json!({ "points": [[0, 0], [40, 0]] }));
    let mut dim = |y: f64| handle(&ok(&mut s, "dimension.addLinear", json!({ "p1": [0, 0], "p2": [40, 0], "at": [20, y] })));
    let (base, a, b, c, d, e, f) = (dim(-10.0), dim(-13.0), dim(-40.0), dim(-50.0), dim(-60.0), dim(-70.0), dim(-80.0));
    ok(&mut s, "dimension.space", json!({ "base": base, "ids": [a, b], "spacing": 10 }));
    ok(&mut s, "dimension.override", json!({ "ids": [a], "text": "<> typ." }));
    ok(&mut s, "dimension.override", json!({ "ids": [b], "arrowSize": 5, "decimals": 3 }));
    ok(&mut s, "dimension.textAngle", json!({ "ids": [a], "angle": 30 }));
    ok(&mut s, "dimension.textLeft", json!({ "ids": [b] }));
    ok(&mut s, "dimension.textRight", json!({ "ids": [c] }));
    ok(&mut s, "dimension.textCenter", json!({ "ids": [d] }));
    ok(&mut s, "dimension.editText", json!({ "ids": [e], "at": [30, -65] }));
    ok(&mut s, "dimension.editText", json!({ "ids": [f], "at": [10, -85], "mode": "right" }));
    ok(&mut s, "dimension.textAngle", json!({ "ids": [f], "angle": 45 }));
    ok(&mut s, "dimension.textHome", json!({ "ids": [f] }));
    ok(&mut s, "dimension.disassociate", json!({ "ids": [c] }));
    ok(&mut s, "dimension.disassociate", json!({ "ids": [d] }));
    ok(&mut s, "dimension.reassociate", json!({ "ids": [d] }));
    let (da, db) = (dimension(&s, &a), dimension(&s, &b));
    assert!(near(da.defpt.y, -20.0) && near(db.defpt.y, -30.0), "{da:?} {db:?}");
    assert!(da.text == "<> typ." && near(da.text_rotation, 30f64.to_radians()), "{da:?}");
    assert!(db.overrides["arrowSize"] == 5.0 && db.overrides["decimals"] == 3, "{db:?}");
    let just = |id: &Value| dimension(&s, id).overrides.get("textJust").cloned();
    assert_eq!(
        (just(&b), just(&c), just(&d)),
        (Some(json!("nearFirstExtensionLine")), Some(json!("nearSecondExtensionLine")), Some(json!("center")))
    );
    let de = dimension(&s, &e);
    assert!(near(de.text_mid.x, 30.0) && near(de.text_mid.y, -65.0), "{de:?}");
    let df = dimension(&s, &f);
    assert!(df.text_rotation == 0.0 && !df.overrides.contains_key("textJust"), "{df:?}");
    assert!(dimension(&s, &c).assoc.is_empty() && !dimension(&s, &d).assoc.is_empty());
    survives_save_and_reopen(&mut s, "dimension-edits");
}

#[test]
fn dimension_styles_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "dimensionStyle.open", json!({ "name": "Architectural", "tickSize": 1.5, "textHeight": 3.5, "decimals": 0 }));
    ok(&mut s, "dimensionStyle.openManager", json!({ "name": "Draft", "arrowSize": 3, "decimals": 2, "current": false }));
    ok(&mut s, "dimensionStyle.rename", json!({ "from": "Draft", "to": "Mechanical" }));
    ok(&mut s, "dimensionStyle.open", json!({ "name": "Scratch", "current": false }));
    ok(&mut s, "dimensionStyle.delete", json!({ "name": "Scratch" }));
    let d1 = handle(&ok(&mut s, "dimension.addLinear", json!({ "p1": [0, 0], "p2": [40, 0], "at": [20, -8] })));
    let d2 = handle(&ok(&mut s, "dimension.addLinear", json!({ "p1": [0, 20], "p2": [40, 20], "at": [20, 28] })));
    ok(&mut s, "dimensionStyle.setCurrent", json!({ "name": "Mechanical" }));
    ok(&mut s, "dimension.updateStyle", json!({ "ids": [d2] }));
    ok(&mut s, "dimensionStyle.override", json!({ "ids": [d1], "textHeight": 5 }));
    let list = ok(&mut s, "dimensionStyle.list", json!({ "name": "Mechanical" }));
    assert_eq!(list["current"], "Mechanical", "{list}");
    assert_eq!(style_names(&list), ["Standard", "Architectural", "Mechanical"], "{list}");
    let st = &list["style"];
    assert!(st["arrowSize"] == 3.0 && st["decimals"] == 2 && st["tickSize"] == 1.5, "{st}");
    let (a, b) = (dimension(&s, &d1), dimension(&s, &d2));
    assert!(a.style == "Architectural" && a.overrides["textHeight"] == 5.0, "{a:?}");
    assert_eq!(b.style, "Mechanical");
    survives_save_and_reopen(&mut s, "dimension-styles");
    assert_eq!(ok(&mut reopened(&mut s, "dimension-styles"), "dimensionStyle.list", json!({ "name": "Mechanical" })), list);
}

#[test]
fn leaders_and_multileader_styles_survive_save_and_reopen() {
    use kition_cad_doc::EntityKind;
    let mut s = Session::new();
    let styles = ok(&mut s, "multileaderStyle.open", json!({ "name": "Callout", "arrowSize": 3, "textHeight": 2.5, "landingGap": 1, "dogleg": 4 }));
    assert_eq!(styles["current"], "Callout", "{styles}");
    let callout = &styles["styles"][1];
    assert!(callout["name"] == "Callout" && callout["arrowSize"] == 3.0 && callout["landingGap"] == 1.0 && callout["dogleg"] == 4.0, "{styles}");
    // Not here: multileader.add, whose multileader comes back from DXF as a leader and a paragraph of text.
    let r = ok(&mut s, "leader.add", json!({ "points": [[60, 0], [70, 10], [80, 10]], "text": "See detail A" }));
    assert_eq!(r["ids"].as_array().map(Vec::len), Some(2), "{r}");
    assert!(matches!(entity(&s, &r["ids"][0]), EntityKind::Leader(l) if l.vertices.len() == 3));
    assert!(matches!(entity(&s, &r["ids"][1]), EntityKind::MText(t) if t.contents == "See detail A"));
    survives_save_and_reopen(&mut s, "leaders");
}

/// `$EXTMIN`/`$EXTMAX` of a saved DXF: (x, y) pairs after the variable's name.
fn saved_extents(path: &str) -> [(f64, f64); 2] {
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = |name: &str| {
        let i = lines.iter().position(|l| *l == name).unwrap_or_else(|| panic!("no {name} in {path}"));
        // The variable's point follows as `10 x 20 y 30 z`.
        let value = |k: usize| lines[i + k].parse::<f64>().unwrap();
        assert_eq!((lines[i + 1], lines[i + 3]), ("10", "20"), "{name} in {path}");
        (value(2), value(4))
    };
    [at("$EXTMIN"), at("$EXTMAX")]
}

/// A drawing's extents cover each dimension as drawn, text included, on the first save as on
/// every later one (the reference writes the extents of the drawn geometry): before, a new
/// dimension was bounded by its points plus a margin until a reopen gave it its `*D` block, so
/// saving the reopened drawing recorded larger extents.
#[test]
fn saved_extents_cover_dimensions_as_drawn_on_every_save() {
    real_files();
    let mut s = Session::new();
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [80, 20], "radius": 10 })));
    ok(&mut s, "dimension.addRadius", json!({ "id": c, "at": [95, 25] }));
    ok(&mut s, "dimension.addLinear", json!({ "p1": [0, 0], "p2": [40, 0], "at": [20, -6], "text": "Overall length of the bracket <>" }));
    let dir = std::env::temp_dir().join(format!("kition-cad-extents-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = dir.join("first.dxf").to_string_lossy().into_owned();
    let second = dir.join("second.dxf").to_string_lossy().into_owned();
    let mut reopened = reopen(&mut s, &first);
    ok(&mut reopened, "file.saveAs", json!({ "path": second }));
    let (a, b) = (saved_extents(&first), saved_extents(&second));
    for (p, q) in a.iter().zip(&b) {
        assert!((p.0 - q.0).abs() < 1e-6 && (p.1 - q.1).abs() < 1e-6, "first save {a:?}, after reopening {b:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn construction_lines_rays_3d_polylines_and_multilines_survive_save_and_reopen() {
    let mut s = Session::new();
    let x = handle(&ok(&mut s, "constructionLine.add", json!({ "base": [0, 0], "through": [10, 5] })));
    ok(&mut s, "constructionLine.add", json!({ "base": [0, 20], "angle": 30 }));
    ok(&mut s, "constructionLine.add", json!({ "base": [0, 40], "hor": true }));
    ok(&mut s, "constructionLine.add", json!({ "base": [50, 0], "ver": true }));
    ok(&mut s, "constructionLine.add", json!({ "vertex": [60, 60], "start": [70, 60], "end": [60, 70] }));
    ok(&mut s, "constructionLine.add", json!({ "id": x, "distance": 4, "side": [0, 10] }));
    ok(&mut s, "constructionLine.add", json!({ "id": x, "through": [5, 20] }));
    ok(&mut s, "ray.add", json!({ "base": [100, 0], "through": [110, 10] }));
    ok(&mut s, "polyline.add3d", json!({ "points": [[0, -20, 0], [20, -20, 5], [20, -40, 10]] }));
    ok(&mut s, "polyline.add3d", json!({ "points": [[30, -20, 0], [50, -20, 0], [40, -35, 8]], "closed": true }));
    ok(&mut s, "multiline.add", json!({ "points": [[0, 80], [40, 80], [40, 110]], "scale": 2, "justification": "zero" }));
    ok(&mut s, "multiline.add", json!({ "points": [[60, 80], [90, 80], [90, 100], [60, 100]], "scale": 3, "justification": "top", "closed": true }));
    let k = kinds(&s);
    let count = |w: &str| k.iter().filter(|k| *k == w).count();
    assert_eq!((count("XLine"), count("Ray"), count("Polyline3d"), count("LwPolyline")), (7, 1, 2, 4), "{k:?}");
    survives_save_and_reopen(&mut s, "lines");
}

#[test]
fn ellipses_splines_donuts_and_helices_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "ellipse.add", json!({ "center": [0, 0], "major": [10, 0], "ratio": 0.5 }));
    ok(&mut s, "ellipse.add", json!({ "center": [30, 0], "major": [6, 6], "ratio": 0.4, "start": 30, "end": 200 }));
    ok(&mut s, "ellipse.addAxisEnd", json!({ "p1": [50, 0], "p2": [70, 0], "distance": 4 }));
    ok(&mut s, "ellipse.addAxisEnd", json!({ "p1": [80, 0], "p2": [84, 0], "p3": [82, 7] }));
    ok(&mut s, "ellipse.addArc", json!({ "center": [0, 30], "major": [8, 0], "ratio": 0.5, "start": 0, "end": 270 }));
    ok(&mut s, "ellipse.addArc", json!({ "p1": [20, 30], "p2": [36, 30], "distance": 3, "start": 45, "end": 180 }));
    ok(&mut s, "spline.add", json!({ "fit": [[0, 60], [10, 70], [20, 60], [30, 72]] }));
    // Not here: `knots` other than chord, which comes back from DXF as chord.
    ok(&mut s, "spline.add", json!({ "fit": [[40, 60], [50, 70], [60, 60]], "startTangent": [1, 1], "endTangent": [1, -1] }));
    ok(&mut s, "spline.add", json!({ "fit": [[70, 60], [80, 70], [90, 60], [80, 50]], "closed": true }));
    ok(&mut s, "spline.add", json!({ "control": [[0, 90], [5, 100], [15, 100], [20, 90]], "degree": 3 }));
    let p = handle(&ok(&mut s, "polyline.add", json!({ "vertices": [[100, 60], [110, 70], [120, 60]] })));
    ok(&mut s, "spline.add", json!({ "convert": true, "ids": [p] }));
    ok(&mut s, "spline.addControlVertices", json!({ "control": [[30, 90], [35, 100], [45, 100], [50, 90]], "degree": 2 }));
    ok(&mut s, "spline.addControlVertices", json!({ "control": [[60, 90], [70, 100], [80, 90], [70, 80]], "closed": true }));
    ok(&mut s, "donut.add", json!({ "center": [0, 120], "inside": 2, "outside": 5 }));
    ok(&mut s, "donut.add", json!({ "center": [20, 120], "inside": 0, "outside": 4 }));
    ok(&mut s, "helix.add", json!({ "center": [50, 120], "baseRadius": 5, "topRadius": 2, "height": 10, "turns": 2.5 }));
    ok(&mut s, "helix.add", json!({ "center": [70, 120], "baseRadius": 3, "ccw": false }));
    let k = kinds(&s);
    let count = |w: &str| k.iter().filter(|k| *k == w).count();
    assert_eq!((count("Ellipse"), count("Spline"), count("LwPolyline"), count("Polyline3d")), (6, 7, 2, 2), "{k:?}");
    survives_save_and_reopen(&mut s, "curves");
}

#[test]
fn arc_variants_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "arc.addStartCenterEnd", json!({ "start": [10, 0], "center": [0, 0], "end": [0, 5] }));
    ok(&mut s, "arc.addStartCenterAngle", json!({ "start": [30, 0], "center": [20, 0], "angle": 120 }));
    ok(&mut s, "arc.addStartCenterLength", json!({ "start": [50, 0], "center": [40, 0], "length": 12 }));
    ok(&mut s, "arc.addStartEndAngle", json!({ "start": [70, 0], "end": [60, 10], "angle": 90 }));
    ok(&mut s, "arc.addStartEndDirection", json!({ "start": [90, 0], "end": [80, 10], "direction": 90 }));
    ok(&mut s, "arc.addStartEndRadius", json!({ "start": [110, 0], "end": [100, 10], "radius": 10 }));
    ok(&mut s, "arc.addCenterStartEnd", json!({ "center": [0, 30], "start": [10, 30], "end": [0, 45] }));
    ok(&mut s, "arc.addCenterStartAngle", json!({ "center": [20, 30], "start": [30, 30], "angle": 200 }));
    ok(&mut s, "arc.addCenterStartLength", json!({ "center": [40, 30], "start": [50, 30], "length": 8 }));
    ok(&mut s, "line.add", json!({ "points": [[60, 30], [70, 30]] }));
    ok(&mut s, "arc.addContinue", json!({ "end": [70, 40] }));
    ok(&mut s, "arc.addContinue", json!({ "start": [80, 30], "direction": [1, 1], "end": [90, 30] }));
    let k = kinds(&s);
    assert_eq!(k.iter().filter(|k| *k == "Arc").count(), 11, "{k:?}");
    survives_save_and_reopen(&mut s, "arc-variants");
}

#[test]
fn circle_variants_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "circle.addCenterDiameter", json!({ "center": [0, 0], "diameter": 9 }));
    ok(&mut s, "circle.addTwoPoints", json!({ "p1": [20, 0], "p2": [30, 4] }));
    ok(&mut s, "circle.addThreePoints", json!({ "p1": [60, 0], "p2": [50, 10], "p3": [40, 0] }));
    let a = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 30], [20, 30]] })));
    let b = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 30], [0, 50]] })));
    ok(&mut s, "circle.addTanTanRadius", json!({ "id1": a, "p1": [6, 30], "id2": b, "p2": [0, 36], "radius": 3 }));
    let c = handle(&ok(&mut s, "line.add", json!({ "points": [[16, 30], [0, 42]] })));
    ok(&mut s, "circle.addTanTanTan", json!({ "id1": a, "p1": [8, 30], "id2": b, "p2": [0, 34], "id3": c, "p3": [8, 36] }));
    let k = kinds(&s);
    assert_eq!(k.iter().filter(|k| *k == "Circle").count(), 5, "{k:?}");
    survives_save_and_reopen(&mut s, "circle-variants");
}

#[test]
fn polygons_and_revision_clouds_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "polygon.add", json!({ "sides": 6, "center": [0, 0], "radius": 10 }));
    ok(&mut s, "polygon.add", json!({ "sides": 5, "center": [30, 0], "radius": 8, "inscribed": false, "angle": 18 }));
    ok(&mut s, "polygon.add", json!({ "sides": 4, "edge": [[50, 0], [60, 0]] }));
    ok(&mut s, "revisionCloud.add", json!({ "p1": [0, 30], "p2": [20, 40], "arcLength": 4 }));
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [40, 35], "radius": 5 })));
    ok(&mut s, "revisionCloud.add", json!({ "id": c, "arcLength": 3 }));
    ok(&mut s, "revisionCloud.addPolygonal", json!({ "points": [[60, 30], [80, 30], [70, 45]], "arcLength": 3, "reverse": true }));
    ok(&mut s, "revisionCloud.addFreehand", json!({ "freehand": [[0, 60], [20, 60], [20, 80], [0, 80]], "arcLength": 5, "style": "calligraphy" }));
    // Not here: wipeout.add, whose boundary comes back from DXF with its first vertex repeated at the end.
    let k = kinds(&s);
    let count = |w: &str| k.iter().filter(|k| *k == w).count();
    // The cloud made from the circle replaces it.
    assert_eq!((count("LwPolyline"), count("Circle")), (7, 0), "{k:?}");
    survives_save_and_reopen(&mut s, "shapes");
}

#[test]
fn points_divide_measure_and_point_style_survive_save_and_reopen() {
    let mut s = Session::new();
    ok(&mut s, "point.style", json!({ "pdmode": 35, "pdsize": 2.5 }));
    ok(&mut s, "point.add", json!({ "at": [0, 0] }));
    ok(&mut s, "point.add", json!({ "points": [[5, 0], [10, 0]] }));
    ok(&mut s, "point.addMultiple", json!({ "points": [[0, 10], [5, 10], [10, 10]] }));
    ok(&mut s, "point.addMultiple", json!({ "at": [15, 10] }));
    let l = handle(&ok(&mut s, "line.add", json!({ "points": [[0, 20], [30, 20]] })));
    ok(&mut s, "point.divide", json!({ "id": l, "segments": 5 }));
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [50, 20], "radius": 5 })));
    ok(&mut s, "point.divide", json!({ "id": c, "segments": 6 }));
    let p = handle(&ok(&mut s, "polyline.add", json!({ "vertices": [[0, 40], [20, 40], [20, 60]] })));
    ok(&mut s, "point.measure", json!({ "id": p, "length": 7 }));
    ok(&mut s, "point.measure", json!({ "id": l, "length": 4, "from": [30, 20] }));
    let k = kinds(&s);
    assert_eq!(k.iter().filter(|k| *k == "Point").count(), 29, "{k:?}");
    assert_eq!(s.doc().unwrap().header.i64("PDMODE", 0), 35);
    survives_save_and_reopen(&mut s, "points");
}

#[test]
fn center_marks_and_center_lines_survive_save_and_reopen() {
    let mut s = Session::new();
    let c = handle(&ok(&mut s, "circle.add", json!({ "center": [0, 0], "radius": 5 })));
    let a = handle(&ok(&mut s, "arc.add", json!({ "center": [20, 0], "radius": 4, "start": 0, "end": 180 })));
    ok(&mut s, "centerMark.add", json!({ "id": c }));
    ok(&mut s, "centerMark.add", json!({ "ids": [a] }));
    let l1 = handle(&ok(&mut s, "line.add", json!({ "points": [[40, 0], [60, 0]] })));
    let l2 = handle(&ok(&mut s, "line.add", json!({ "points": [[60, 6], [40, 6]] })));
    ok(&mut s, "centerLine.add", json!({ "id1": l1, "id2": l2 }));
    let k = kinds(&s);
    assert_eq!(k.iter().filter(|k| *k == "Line").count(), 7, "{k:?}");
    let d = s.doc().unwrap();
    assert_eq!(d.model.iter().filter(|e| e.common.linetype == "CENTER").count(), 5);
    assert!(d.linetype("CENTER").is_some());
    survives_save_and_reopen(&mut s, "centers");
}
