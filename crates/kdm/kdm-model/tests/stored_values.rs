//! The values a drawing's `content.json` holds follow the stored-value rules (`KitModel` M28 to
//! M30, KitLinks LR-S1): lower camelCase member names and words, a `kind` member on a value of
//! several shapes, no `null`, ratios as fractions, file paths as stored links. A drawing holding
//! every entity kind, a block and an external reference, a layout with a viewport, dimensions with
//! associations, a hatch with a gradient, an image, constraints, a plot style table and a comment
//! is saved, and every value at any depth is scanned; then a line, a polyline with widths, a
//! dimension, a hatch with a gradient and a layer with a lineweight are compared with their JSON
//! as the file holds it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kdm_model::CadSession;
use kdm_model::comments::{self, Caller};
use kition_cad_doc::color::{Color, Rgb};
use kition_cad_doc::geom::{Vec2, Vec3};
use kition_cad_doc::{
    AssocSnap, Block, Common, Constraint, ConstraintKind, DashElement, DimAssoc, DistAxis, Drawing, EntityKind, GeomRef, Group, HVal, Handle, Layer,
    Linetype, Lineweight, NamedView, PlotStyle, PlotStyleTable, Space, Transparency,
};
use kition_kit::kdm::link::{Link, LinkKind};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use serde_json::{Value, json};

fn kind(v: Value) -> EntityKind {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}"))
}

fn add(d: &mut Drawing, space: &Space, common: Common, v: Value) -> Handle {
    d.add(space, common, kind(v)).unwrap()
}

fn on(layer: &str) -> Common {
    Common { layer: layer.into(), ..Common::default() }
}

const O: [f64; 3] = [0.0, 0.0, 0.0];

/// Every entity kind, in model space unless a layout or block is named.
fn drawing() -> (Drawing, Handle) {
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { color: Color::Index(3), lineweight: Lineweight::Mm100(50), transparency: 30, ..Layer::new("Walls") });
    d.linetypes.push(Linetype {
        name: "Fence".into(),
        description: "Fence with text".into(),
        pattern: vec![DashElement::dash(5.0), DashElement { text: Some("X".into()), style: Some("Standard".into()), ..DashElement::dash(-2.0) }],
    });
    let line_common = Common {
        layer: "Walls".into(),
        color: Color::Index(1),
        lineweight: Lineweight::Mm100(35),
        transparency: Transparency::Percent(25),
        ..Common::default()
    };
    let line = add(&mut d, &Space::Model, line_common, json!({"kind": "line", "a": O, "b": [100.0, 50.0, 0.0]}));
    let circle = add(&mut d, &Space::Model, on("0"), json!({"kind": "circle", "center": [200.0, 0.0, 0.0], "radius": 25.0}));
    let pline = add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "lwPolyline", "closed": false, "vertices": [
            {"p": [0.0, 0.0], "startWidth": 1.0, "endWidth": 2.0},
            {"p": [10.0, 0.0], "bulge": 0.5, "startWidth": 2.0},
            {"p": [20.0, 5.0]}
        ]}),
    );
    for v in [
        json!({"kind": "point", "p": [1.0, 2.0, 0.0]}),
        json!({"kind": "arc", "center": O, "radius": 5.0, "start": 0.0, "end": FRAC_PI_2}),
        json!({"kind": "ellipse", "center": O, "major": [10.0, 0.0, 0.0], "ratio": 0.5, "start": 0.0, "end": TAU}),
        json!({"kind": "polyline3d", "points": [O, [1.0, 1.0, 1.0]], "closed": false}),
        json!({"kind": "spline", "degree": 3, "knots": [], "control": [], "fit": [[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]],
            "fitOpts": {"knots": "sqrtChord", "startTangent": [1.0, 0.0]}}),
        json!({"kind": "ray", "base": O, "dir": [1.0, 0.0, 0.0]}),
        json!({"kind": "xLine", "base": O, "dir": [0.0, 1.0, 0.0]}),
        json!({"kind": "text", "insert": O, "alignPt": [5.0, 0.0, 0.0], "height": 2.5, "value": "Plan", "halign": "center"}),
        json!({"kind": "mText", "insert": [0.0, 10.0, 0.0], "height": 2.5, "contents": "Two\\Plines"}),
        json!({"kind": "attDef", "tag": "NO", "text": {"insert": O, "height": 2.5, "value": "1"}, "prompt": "Number"}),
        json!({"kind": "leader", "vertices": [O, [5.0, 5.0, 0.0]]}),
        json!({"kind": "mLeader", "leaders": [[O, [5.0, 5.0, 0.0]]], "landing": [10.0, 5.0, 0.0], "dogleg": 2.0,
            "text": {"insert": [11.0, 5.0, 0.0], "height": 2.5, "contents": "Note"}}),
        json!({"kind": "solid", "corners": [O, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]}),
        json!({"kind": "trace", "corners": [O, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]}),
        json!({"kind": "face3d", "corners": [O, [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], "hiddenEdges": 2}),
        json!({"kind": "image", "insert": O, "u": [0.1, 0.0, 0.0], "v": [0.0, 0.1, 0.0], "size": [640.0, 480.0],
            "file": {"kind": "media", "target": {"path": "images/site.png"}}, "brightness": 0.6, "contrast": 0.4, "fade": 0.1}),
        json!({"kind": "wipeout", "boundary": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]}),
        json!({"kind": "table", "insert": [50.0, 50.0, 0.0], "colWidths": [10.0, 10.0], "rowHeights": [5.0],
            "cells": [[{"text": "A", "merged": [1, 2]}, {"text": ""}]]}),
        json!({"kind": "unknown", "dxfType": "MLINE", "tags": [{"code": 2, "value": "STANDARD"}]}),
    ] {
        add(&mut d, &Space::Model, on("0"), v);
    }
    // A block, its reference with an attribute, and an external reference.
    let mut door = Block::new("Door");
    door.description = "A door".into();
    door.entities.push(kition_cad_doc::Entity::new(Handle(d.handseed), kind(json!({"kind": "line", "a": O, "b": [0.0, 9.0, 0.0]}))));
    d.handseed += 1;
    d.blocks.insert("Door".into(), std::sync::Arc::new(door));
    let site = Block { xref_path: Some("refs/site.dxf".into()), ..Block::new("Site") };
    d.blocks.insert("Site".into(), std::sync::Arc::new(site));
    add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "insert", "block": "Door", "insert": [150.0, 20.0, 0.0],
            "attribs": [{"tag": "NO", "text": {"insert": [150.0, 20.0, 0.0], "height": 2.5, "value": "7"}, "props": {"color": {"kind": "index", "index": 2}}}]}),
    );
    add(&mut d, &Space::Model, on("0"), json!({"kind": "insert", "block": "Site", "insert": O}));
    // Dimensions: one as the file holds it (below), one associated with the line and the circle.
    add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "dimension", "dimensionType": {"kind": "linear", "rotation": FRAC_PI_2},
            "defpt": [10.0, 20.0, 0.0], "textMid": [10.0, 10.0, 0.0], "p13": O, "p14": [0.0, 20.0, 0.0]}),
    );
    let mut dim = kind(json!({"kind": "dimension", "dimensionType": {"kind": "ordinate", "xType": true},
        "defpt": O, "textMid": [5.0, 5.0, 0.0], "overrides": {"arrowSize": 1.5}}));
    if let EntityKind::Dimension(dm) = &mut dim {
        dm.assoc = vec![
            DimAssoc { point: "p13".into(), handle: line, snap: AssocSnap::Intersection { other: pline } },
            DimAssoc { point: "p14".into(), handle: circle, snap: AssocSnap::OnCircle { angle: 0.5 } },
            DimAssoc { point: "defpt".into(), handle: pline, snap: AssocSnap::Vertex { index: 1 } },
        ];
    }
    d.add(&Space::Model, on("0"), dim).unwrap();
    add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "hatch", "pattern": "SOLID", "solid": true, "loops": [{"vertices": [{"p": [0.0, 0.0]}, {"p": [10.0, 0.0]}, {"p": [10.0, 10.0]}], "outer": true}],
            "gradient": {"name": "LINEAR", "color1": {"kind": "index", "index": 5}, "color2": {"kind": "rgb", "rgb": "#ffcc00"}, "angle": FRAC_PI_4}}),
    );
    // A layout: a viewport with a layer colour, a saved view.
    let paper = Space::Paper("Layout1".into());
    let mut viewport = kind(
        json!({"kind": "viewport", "center": [100.0, 100.0, 0.0], "width": 50.0, "height": 40.0, "viewCenter": [0.0, 0.0], "viewHeight": 100.0, "id": 2}),
    );
    if let EntityKind::Viewport(v) = &mut viewport {
        v.layer_colors = vec![("Walls".into(), Color::True(Rgb(255, 0, 0)))];
    }
    d.add(&paper, on("0"), viewport).unwrap();
    if let Some(layout) = d.layouts.iter_mut().find(|l| l.name == "Layout1") {
        layout.view = Some((Vec2::new(100.0, 100.0), 200.0));
    }
    d.views.push(NamedView { name: "Front".into(), center: Vec2::new(0.0, 0.0), height: 10.0, width: 20.0, layer_state: None });
    d.groups.push(Group { name: "Pair".into(), description: String::new(), selectable: true, members: vec![line, circle] });
    d.constraints.push(Constraint {
        id: 1,
        kind: ConstraintKind::Horizontal,
        refs: vec![GeomRef::whole(line)],
        name: String::new(),
        expr: String::new(),
    });
    d.constraints.push(Constraint {
        id: 2,
        kind: ConstraintKind::Distance(DistAxis::Horizontal),
        refs: vec![GeomRef::whole(line)],
        name: "d1".into(),
        expr: "100".into(),
    });
    d.plot_style_tables.push(PlotStyleTable::named(
        "office.stb",
        "",
        vec![PlotStyle { name: "Half".into(), screening: 50, ..PlotStyle::object("Half") }],
    ));
    d.header.set_f64("LTSCALE", 2.5);
    d.header.set_i64("INSUNITS", 4);
    d.header.set("INSBASE", HVal::Point(Vec3::new(1.0, 2.0, 0.0)));
    d.header.set_str("PROJECTNAME", "Plan");
    (d, line)
}

/// A saved drawing's `content.json`, with a comment on `on`.
fn content(d: &Drawing, on: Handle) -> Value {
    let mut session = CadSession::create(d).unwrap();
    let caller = Caller { principal: "user:ann", local: true, now: "2026-12-05T00:00:00Z" };
    session
        .write_comments("user:ann", |model, tx| {
            comments::write(model, tx, "comment.add", &json!({"anchor": {"ids": [on.hex()]}, "body": "Check the wall"}), &caller)
        })
        .unwrap();
    serde_json::from_slice(&session.replica().content_snapshot().unwrap()).unwrap()
}

fn objects<'a>(content: &'a Value, ty: &str) -> Vec<&'a Value> {
    content["objects"].as_object().unwrap().values().filter(|o| o["$type"] == ty).collect()
}

fn lower_camel(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && word.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Members whose values are words (M28(b)), at any depth: `kind` and the enumerated members.
const WORDS: &[&str] = &["kind", "halign", "valign", "knots", "axis", "end", "join", "fill"];

/// Every problem in `v` at `path`. Keys of map fields and of maps inside values are names the
/// drawing gives (object ids, layer names, header variable names such as `LTSCALE`, table cell
/// indices), not member names, and are not checked; their values are. `maps` is how many levels of
/// maps `v` is (a table's `cells` are rows of columns: two).
fn scan(v: &Value, path: &str, maps: usize, out: &mut Vec<String>) {
    let map = maps > 0;
    match v {
        Value::Null => out.push(format!("{path}: null")),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, item)| scan(item, &format!("{path}[{i}]"), 0, out)),
        Value::Object(members) => {
            for (key, value) in members {
                let at = format!("{path}.{key}");
                if !map && key != "$type" && !lower_camel(key) {
                    out.push(format!("{at}: member name is not lower camelCase"));
                }
                if !map
                    && WORDS.contains(&key.as_str())
                    && let Some(word) = value.as_str()
                    && !lower_camel(word)
                {
                    out.push(format!("{at}: word {word:?} is not lower camelCase"));
                }
                scan(value, &at, if maps > 1 { maps - 1 } else { maps_inside(key) }, out);
            }
        }
        _ => {}
    }
}

/// How many levels of maps keyed by names the value of a member is: the KDM's map fields
/// (`header`, the named tables, `recordIdsUsed`, `tableCells`, `removedText`), a table entity's
/// `cells` (row indices, then column indices) and a constraint state's `providers` (parameter
/// names). A group's `data` map and a dimension's `overrides` are keyed by member names, and are
/// checked as such.
fn maps_inside(key: &str) -> usize {
    if key == "cells" {
        return 2;
    }
    usize::from(matches!(
        key,
        "objects"
            | "header"
            | "recordIdsUsed"
            | "layers"
            | "linetypes"
            | "textStyles"
            | "dimStyles"
            | "mleaderStyles"
            | "tableStyles"
            | "views"
            | "ucss"
            | "layerStates"
            | "groups"
            | "plotStyleTables"
            | "blocks"
            | "layouts"
            | "tableCells"
            | "removedText"
            | "providers"
    ))
}

#[test]
fn a_drawing_holds_no_null_no_snake_case_name_and_no_capitalised_word() {
    let (d, line) = drawing();
    let content = content(&d, line);
    let mut problems = Vec::new();
    for (id, object) in content["objects"].as_object().unwrap() {
        scan(object, id, 0, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
    // Every entity kind is there.
    let mut kinds: Vec<&str> = objects(&content, "Entity").iter().filter_map(|e| e["kind"]["kind"].as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), 26, "{kinds:?}");
    assert_eq!(objects(&content, "CommentThread").len(), 1);
}

#[test]
fn files_are_stored_links_and_ratios_fractions() {
    let (d, line) = drawing();
    let content = content(&d, line);
    let entities = objects(&content, "Entity");
    let image = entities.iter().find(|e| e["kind"]["kind"] == "image").unwrap();
    let link: Link = serde_json::from_value(image["kind"]["file"].clone()).unwrap();
    assert_eq!(link, Link::to_path(LinkKind::Media, "images/site.png"));
    assert_eq!((&image["kind"]["brightness"], &image["kind"]["contrast"], &image["kind"]["fade"]), (&json!(0.6), &json!(0.4), &json!(0.1)));
    let site = objects(&content, "Block").into_iter().find(|b| b["data"]["name"] == "Site").unwrap();
    let link: Link = serde_json::from_value(site["data"]["xref"].clone()).unwrap();
    assert_eq!(link, Link::to_path(LinkKind::Embed, "refs/site.dxf"));
    let door = objects(&content, "Block").into_iter().find(|b| b["data"]["name"] == "Door").unwrap();
    assert!(door["data"].get("xref").is_none(), "a block that names no file has no link");
    // The drawing reads back with the same files.
    let back = CadSession::open_snapshot(&CadSession::create(&d).unwrap().snapshot().unwrap()).unwrap();
    let image = back.drawing().model.iter().find_map(|e| if let EntityKind::Image(i) = &e.kind { Some(i.clone()) } else { None }).unwrap();
    assert_eq!((image.path.as_str(), image.brightness, image.contrast, image.fade), ("images/site.png", 60, 40, 10));
    assert_eq!(back.drawing().blocks["Site"].xref_path.as_deref(), Some("refs/site.dxf"));
}

#[test]
fn values_are_written_as_the_file_holds_them() {
    let (d, line) = drawing();
    let content = content(&d, line);
    let entities = objects(&content, "Entity");
    let by_kind = |k: &str| entities.iter().copied().filter(|e| e["kind"]["kind"] == k).collect::<Vec<_>>();
    let zero = json!({"x": 0, "y": 0, "z": 0});

    let the_line = by_kind("line").into_iter().find(|e| e["common"]["layer"] == "Walls").unwrap();
    assert_eq!(the_line["kind"], json!({"kind": "line", "a": zero, "b": {"x": 100, "y": 50, "z": 0}}));
    assert_eq!(
        the_line["common"],
        json!({
            "layer": "Walls", "color": {"kind": "index", "index": 1}, "linetype": "ByLayer", "lineweight": {"kind": "width", "width": 35},
            "ltscale": 1, "transparency": {"kind": "amount", "amount": 0.25}, "visible": true, "thickness": 0,
            "extrusion": {"x": 0, "y": 0, "z": 1}, "plotStyle": "ByLayer"
        })
    );

    assert_eq!(
        by_kind("lwPolyline")[0]["kind"],
        json!({"kind": "lwPolyline", "closed": false, "constWidth": 0, "elevation": 0, "plinegen": false, "vertices": [
            {"p": {"x": 0, "y": 0}, "bulge": 0, "startWidth": 1, "endWidth": 2},
            {"p": {"x": 10, "y": 0}, "bulge": 0.5, "startWidth": 2, "endWidth": 0},
            {"p": {"x": 20, "y": 5}, "bulge": 0, "startWidth": 0, "endWidth": 0}
        ]})
    );

    let linear = by_kind("dimension").into_iter().find(|e| e["kind"]["dimensionType"]["kind"] == "linear").unwrap();
    assert_eq!(
        linear["kind"],
        json!({
            "kind": "dimension", "dimensionType": {"kind": "linear", "rotation": FRAC_PI_2},
            "defpt": {"x": 10, "y": 20, "z": 0}, "textMid": {"x": 10, "y": 10, "z": 0},
            "p13": zero, "p14": {"x": 0, "y": 20, "z": 0}, "p15": zero, "p16": zero,
            "style": "Standard", "measurement": 0, "textRotation": 0, "userTextPos": false
        }),
        "the dimension's text is its entity's `text` field, not a member of the register"
    );
    let ordinate = by_kind("dimension").into_iter().find(|e| e["kind"]["dimensionType"]["kind"] == "ordinate").unwrap();
    assert_eq!(ordinate["kind"]["dimensionType"], json!({"kind": "ordinate", "xType": true}));
    let snaps: Vec<&Value> = ordinate["kind"]["assoc"].as_array().unwrap().iter().map(|a| &a["snap"]).collect();
    assert_eq!(snaps[1], &json!({"kind": "onCircle", "angle": 0.5}));
    assert_eq!(snaps[2], &json!({"kind": "vertex", "index": 1}));
    assert_eq!(snaps[0]["kind"], "intersection");

    assert_eq!(
        by_kind("hatch")[0]["kind"],
        json!({
            "kind": "hatch", "pattern": "SOLID", "solid": true,
            "loops": [{"outer": true, "vertices": [
                {"p": {"x": 0, "y": 0}, "bulge": 0, "startWidth": 0, "endWidth": 0},
                {"p": {"x": 10, "y": 0}, "bulge": 0, "startWidth": 0, "endWidth": 0},
                {"p": {"x": 10, "y": 10}, "bulge": 0, "startWidth": 0, "endWidth": 0}
            ]}],
            "scale": 1, "angle": 0, "associative": false, "style": 0, "elevation": 0, "origin": {"x": 0, "y": 0},
            "gradient": {"name": "LINEAR", "color1": {"kind": "index", "index": 5}, "color2": {"kind": "rgb", "rgb": "#ffcc00"},
                "angle": FRAC_PI_4, "centered": false}
        })
    );

    let walls = objects(&content, "Layer").into_iter().find(|l| l["data"]["name"] == "Walls").unwrap();
    assert_eq!(
        walls["data"],
        json!({
            "name": "Walls", "color": {"kind": "index", "index": 3}, "linetype": "Continuous", "lineweight": {"kind": "width", "width": 50},
            "on": true, "frozen": false, "locked": false, "plot": true, "transparency": 0.3, "description": "", "plotStyle": "Normal",
            "vpFreezeNew": false
        })
    );
    let header = &objects(&content, "Drawing")[0]["header"];
    assert_eq!(header["LTSCALE"], json!({"kind": "real", "value": 2.5}));
    assert_eq!(header["INSUNITS"], json!({"kind": "integer", "value": 4}));
    assert_eq!(header["INSBASE"], json!({"kind": "point", "value": [1, 2, 0]}));
    assert_eq!(header["PROJECTNAME"], json!({"kind": "string", "value": "Plan"}));
    let constraints = objects(&content, "Constraint");
    let distance = constraints.iter().find(|c| c["id"] == 2).unwrap();
    assert_eq!(distance["kind"], json!({"kind": "distance", "axis": "horizontal"}));
}
