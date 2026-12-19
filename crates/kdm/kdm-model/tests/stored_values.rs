//! The values a drawing's `content.json` holds follow the stored-value rules (`KitModel` M28 to
//! M30, KitLinks LR-S1): lower camelCase member names and words, a `kind` member on a value of
//! several shapes, no `null`, ratios as fractions, file paths as stored links. A drawing holding
//! every entity kind, a block and an external reference, a layout with a viewport, dimensions with
//! associations, a hatch with a gradient, an image, constraints, a plot style table and a comment
//! is saved, and every value at any depth is scanned; then a line, a polyline with widths, a
//! dimension, a hatch with a gradient and a layer with a lineweight are compared with their JSON
//! as the file holds it.
//!
//! What a KDM state stores also has the shapes its schema describes (`KitModel` M31), checked with
//! `kition_kdm::testing::conformance` (the schema describes every value, every type it names
//! resolves, and the content holds what it describes): that drawing with what it leaves out added
//! (styles, a layer state, a coordinate system, parameters, dimension overrides, more constraints
//! and header variables) and comments, after an edit and as a `.kcad` opened again; a label an
//! older drawing keeps inside its geometry, typed into; and every DXF the repository commits,
//! opened. The minimal file `docs/format.md` shows is what the kit stores for a drawing holding
//! layer 0 and one line.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use kdm_model::CadSession;
use kdm_model::comments::{self, Caller};
use kdm_model::kition_kit::comments::Role;
use kition_cad_doc::color::{Color, Rgb};
use kition_cad_doc::geom::{Vec2, Vec3};
use kition_cad_doc::{
    AssocSnap, Block, Common, Constraint, ConstraintKind, DashElement, DimAssoc, DimKind, DimStyle, DistAxis, Drawing, EndStyle, EntityKind,
    FillStyle, GeomRef, Group, HVal, Handle, Header, JoinStyle, Layer, LayerState, Linetype, Lineweight, MLeaderStyle, NamedView, Parameter,
    PlotStyle, PlotStyleTable, Space, Sub, TableStyle, TextStyle, Transparency, Ucs,
};
use kition_kit::kdm::link::{Link, LinkKind};
use kition_kit::kdm::testing::conformance;
use kition_kit::kdm::{KdmState, Origin};
use kition_kit::session::{KitSession, MemoryBlobs};
use std::collections::BTreeMap;

use std::path::{Path, PathBuf};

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
        json!({"kind": "arc", "center": O, "radius": 5.0, "start": 0.0, "end": 90.0}),
        json!({"kind": "ellipse", "center": O, "major": [10.0, 0.0, 0.0], "ratio": 0.5, "start": 0.0, "end": 360.0}),
        json!({"kind": "polyline3d", "points": [O, [1.0, 1.0, 1.0]], "closed": false}),
        json!({"kind": "spline", "degree": 3, "knots": [], "control": [], "fit": [[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]],
            "fitOpts": {"knots": "sqrtChord", "startTangent": [1.0, 0.0]}}),
        json!({"kind": "ray", "base": O, "dir": [1.0, 0.0, 0.0]}),
        json!({"kind": "xLine", "base": O, "dir": [0.0, 1.0, 0.0]}),
        json!({"kind": "text", "insert": O, "alignPt": [5.0, 0.0, 0.0], "height": 2.5, "value": "Plan", "align": "center"}),
        json!({"kind": "mText", "insert": [0.0, 10.0, 0.0], "height": 2.5, "contents": "Two\\Plines"}),
        json!({"kind": "attDef", "tag": "NO", "text": {"insert": O, "height": 2.5, "value": "1"}, "prompt": "Number"}),
        json!({"kind": "leader", "vertices": [O, [5.0, 5.0, 0.0]]}),
        json!({"kind": "mLeader", "leaders": [[O, [5.0, 5.0, 0.0]]], "landing": [10.0, 5.0, 0.0], "dogleg": 2.0,
            "text": {"insert": [11.0, 5.0, 0.0], "height": 2.5, "contents": "Note"}}),
        json!({"kind": "solid", "corners": {"first": O, "second": [1.0, 0.0, 0.0], "third": [0.0, 1.0, 0.0], "fourth": [1.0, 1.0, 0.0]}}),
        json!({"kind": "trace", "corners": {"first": O, "second": [1.0, 0.0, 0.0], "third": [0.0, 1.0, 0.0], "fourth": [1.0, 1.0, 0.0]}}),
        json!({"kind": "face3d", "corners": {"first": O, "second": [1.0, 0.0, 0.0], "third": [1.0, 1.0, 0.0], "fourth": [0.0, 1.0, 0.0]}, "hiddenEdges": ["second"]}),
        json!({"kind": "image", "insert": O, "u": [0.1, 0.0, 0.0], "v": [0.0, 0.1, 0.0], "size": [640.0, 480.0],
            "file": {"kind": "media", "target": {"path": "images/site.png"}}, "brightness": 0.6, "contrast": 0.4, "fade": 0.1}),
        json!({"kind": "wipeout", "boundary": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]}),
        json!({"kind": "table", "insert": [50.0, 50.0, 0.0], "columnWidths": [10.0, 10.0], "rowHeights": [5.0],
            "cells": [[{"text": "A", "merged": {"rowSpan": 1, "columnSpan": 2}}, {"text": ""}]]}),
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
            "attribs": [{"tag": "NO", "text": {"insert": [150.0, 20.0, 0.0], "height": 2.5, "value": "7"}, "props": {"color": {"index": 2}}}]}),
    );
    add(&mut d, &Space::Model, on("0"), json!({"kind": "insert", "block": "Site", "insert": O}));
    // Dimensions: one as the file holds it (below), one associated with the line and the circle.
    add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "dimension", "dimensionType": {"kind": "linear", "rotation": 90.0},
            "defpt": [10.0, 20.0, 0.0], "textMid": [10.0, 10.0, 0.0], "p13": O, "p14": [0.0, 20.0, 0.0]}),
    );
    let mut dim = kind(json!({"kind": "dimension", "dimensionType": {"kind": "ordinate", "xType": true},
        "defpt": O, "textMid": [5.0, 5.0, 0.0], "overrides": {"arrowSize": 1.5}}));
    if let EntityKind::Dimension(dm) = &mut dim {
        dm.assoc = vec![
            DimAssoc { point: "p13".into(), handle: line, snap: AssocSnap::Intersection { other: pline } },
            DimAssoc { point: "p14".into(), handle: circle, snap: AssocSnap::OnCircle { angle: 0.5f64.to_radians() } },
            DimAssoc { point: "defpt".into(), handle: pline, snap: AssocSnap::Vertex { index: 1 } },
        ];
    }
    d.add(&Space::Model, on("0"), dim).unwrap();
    add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "hatch", "pattern": "SOLID", "solid": true, "loops": [{"vertices": [{"p": [0.0, 0.0]}, {"p": [10.0, 0.0]}, {"p": [10.0, 10.0]}], "outer": true}],
            "gradient": {"name": "LINEAR", "color1": {"index": 5}, "color2": {"rgb": "#FFCC00"}, "angle": 45.0}}),
    );
    // A layout: a viewport with a layer colour, a saved view.
    let paper = Space::Paper("Layout1".into());
    let mut viewport = kind(
        json!({"kind": "viewport", "center": [100.0, 100.0, 0.0], "width": 50.0, "height": 40.0, "viewCenter": [0.0, 0.0], "viewHeight": 100.0, "number": 2}),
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
    let caller = Caller { principal: "user:ann".into(), person: true, now: "2026-12-05T00:00:00Z".into(), name: None, role: Role::Edit };
    session
        .write_comments("user:ann", |model, tx| {
            comments::write(model, tx, "comment.add", &json!({"anchor": {"ids": [on.hex()]}, "body": "Check the wall"}), &caller)
        })
        .unwrap();
    serde_json::from_slice(&session.kdm_state().content_snapshot().unwrap()).unwrap()
}

fn objects<'a>(content: &'a Value, ty: &str) -> Vec<&'a Value> {
    content["objects"].as_object().unwrap().values().filter(|o| o["$type"] == ty).collect()
}

fn lower_camel(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && word.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Members whose values are words (M28(b)), at any depth: `kind` and the enumerated members.
const WORDS: &[&str] = &["kind", "align", "verticalAlign", "knots", "axis", "end", "join", "fill"];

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
            "layer": "Walls", "color": {"index": 1}, "linetype": "ByLayer", "lineweight": {"kind": "width", "width": 35},
            "ltscale": 1, "opacity": {"kind": "amount", "amount": 0.75}, "hidden": false, "thickness": 0,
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
            "kind": "dimension", "dimensionType": {"kind": "linear", "rotation": 90},
            "defpt": {"x": 10, "y": 20, "z": 0}, "textMid": {"x": 10, "y": 10, "z": 0},
            "p13": zero, "p14": {"x": 0, "y": 20, "z": 0}, "p15": zero, "p16": zero,
            "style": "Standard", "measurement": 0, "textRotation": 0, "userTextPosition": false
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
            "scale": 1, "angle": 0, "associative": false, "style": "normal", "elevation": 0, "origin": {"x": 0, "y": 0},
            "gradient": {"name": "LINEAR", "color1": {"index": 5}, "color2": {"rgb": "#FFCC00"},
                "angle": 45, "centered": false}
        })
    );

    let walls = objects(&content, "Layer").into_iter().find(|l| l["data"]["name"] == "Walls").unwrap();
    assert_eq!(
        walls["data"],
        json!({
            "name": "Walls", "color": {"index": 3}, "linetype": "Continuous", "lineweight": {"kind": "width", "width": 50},
            "on": true, "frozen": false, "locked": false, "plot": true, "opacity": 0.7, "description": "", "plotStyle": "Normal",
            "vpFreezeNew": false
        })
    );
    let header = &objects(&content, "Drawing")[0]["header"];
    assert_eq!(header["LTSCALE"], json!({"kind": "real", "value": 2.5}));
    assert_eq!(header["INSUNITS"], json!({"kind": "integer", "value": 4}));
    assert_eq!(header["INSBASE"], json!({"kind": "point", "value": {"x": 1, "y": 2, "z": 0}}));
    assert_eq!(header["PROJECTNAME"], json!({"kind": "string", "value": "Plan"}));
    let constraints = objects(&content, "Constraint");
    let distance = constraints.iter().find(|c| c["id"] == 2).unwrap();
    assert_eq!(distance["kind"], json!({"kind": "distance", "axis": "horizontal"}));
}

/// Asserts that `kdm_state`'s content conforms to the schema (`KitModel` M31): the schema describes
/// every value, every type it names resolves, and the content holds what it describes.
fn assert_conforms(what: &str, kdm_state: &KdmState) {
    let report = conformance(kdm_state).unwrap_or_else(|error| panic!("{what}: {error}"));
    assert!(report.is_clean(), "{what}:\n{report}");
}

/// [`drawing`] and what it leaves out: a linetype with a shape, a text style, a multileader style
/// and its multileader with block content, a table style, a layer state, a named coordinate
/// system, a view with a layer state, an anonymous group, a viewport with frozen layers, a clipped
/// image, a hatch with a background and a pattern of its own, a spline through tangents, an
/// attribute definition and a multileader with text, a block reference with an array, a dimension
/// with overrides of every kind of value (a colour, a switch, a count, a length, a word), user
/// parameters, constraints on a vertex and a segment with a dimensional one using a parameter,
/// the parametric settings' exceptions, and header variables of every kind.
fn every_feature() -> (Drawing, Handle) {
    let (mut d, line) = drawing();
    d.linetypes.push(Linetype {
        name: "Batting".into(),
        description: "Batting".into(),
        pattern: vec![DashElement { shape: Some(132), style: Some("ltypeshp.shx".into()), rotation: 0.5, absolute: true, ..DashElement::dash(-1.0) }],
    });
    d.text_styles.push(TextStyle { name: "Notes".into(), font: "Arial".into(), height: 3.5, oblique: 0.2, vertical: true, ..TextStyle::default() });
    d.mleader_styles.push(MLeaderStyle { name: "Callout".into(), ..MLeaderStyle::metric() });
    d.table_styles.push(TableStyle { name: "Schedule".into(), title: false, ..TableStyle::metric() });
    let walls = d.layer("Walls").cloned().unwrap();
    d.layer_states.push(LayerState { name: "Plan".into(), layers: vec![Layer::default(), Layer { frozen: true, ..walls }] });
    d.ucss.push(Ucs { name: "Tilted".into(), origin: Vec3::new(1.0, 2.0, 0.0), x_axis: Vec3::new(0.0, 1.0, 0.0), y_axis: Vec3::new(-1.0, 0.0, 0.0) });
    d.views.push(NamedView { name: "Plan".into(), center: Vec2::new(5.0, 5.0), height: 20.0, width: 30.0, layer_state: Some("Plan".into()) });
    let spline = add(
        &mut d,
        &Space::Model,
        on("0"),
        json!({"kind": "spline", "degree": 3, "knots": [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], "control": [[0.0, 0.0], [1.0, 2.0], [3.0, 2.0], [4.0, 0.0]],
            "weights": [1.0, 0.5, 0.5, 1.0], "fit": [], "closed": false, "fitOpts": {"knots": "uniform", "startTangent": [1.0, 0.0], "endTangent": [0.0, -1.0], "tolerance": 0.1}}),
    );
    d.groups.push(Group { name: "*A1".into(), description: String::new(), selectable: false, members: vec![spline] });
    for v in [
        json!({"kind": "attDef", "tag": "ROOM", "text": {"insert": O, "height": 2.5, "value": "101", "alignPt": [1.0, 0.0, 0.0], "align": "right", "verticalAlign": "top"},
            "prompt": "Room", "hidden": true, "constant": true}),
        json!({"kind": "mLeader", "leaders": [], "landing": [0.0, 0.0, 0.0], "dogleg": 2.0, "style": "Callout", "spline": true,
            "block": {"block": "Door", "insert": [0.0, 0.0, 0.0], "rotation": 0.5}}),
        json!({"kind": "insert", "block": "Door", "insert": [0.0, 50.0, 0.0], "scale": [2.0, 2.0, 1.0], "columns": 3, "rows": 2, "columnSpacing": 10.0, "rowSpacing": 12.0,
            "attribs": [{"tag": "NO", "text": {"insert": O, "height": 2.5, "value": "8"},
                "props": {"layer": "Walls", "linetype": "Fence", "lineweight": {"kind": "width", "width": 50}}}]}),
        json!({"kind": "hatch", "pattern": "BRICKS", "solid": false, "loops": [{"vertices": [{"p": [0.0, 0.0], "bulge": 0.3}, {"p": [10.0, 0.0]}, {"p": [10.0, 10.0]}]}],
            "scale": 2.0, "angle": 0.25, "associative": true, "style": "outer", "background": {"byLayer": true},
            "patternLines": [{"angle": 0.0, "origin": [0.0, 0.0], "delta": {"shift": 0.0, "spacing": 0.25}, "dashes": [0.5, -0.5]}, {"angle": 90.0, "origin": [0.0, 0.0], "delta": {"shift": 0.25, "spacing": 0.5}, "dashes": []}]}),
        json!({"kind": "image", "insert": O, "u": [0.1, 0.0, 0.0], "v": [0.0, 0.1, 0.0], "size": [64.0, 48.0], "name": "logo",
            "clip": [[0.0, 0.0], [32.0, 24.0]], "clipping": true, "display": ["shown", "shownWhenNotAligned", "clipped", "transparent"], "pixelSize": [0.5, 0.5], "resolutionUnits": "centimeters"}),
        json!({"kind": "point", "p": [5.0, 5.0, 0.0], "angle": 0.5}),
        json!({"kind": "leader", "vertices": [O, [5.0, 5.0, 0.0], [9.0, 5.0, 0.0]], "arrow": false, "spline": true}),
    ] {
        add(&mut d, &Space::Model, on("0"), v);
    }
    let mut dim = kind(json!({"kind": "dimension", "dimensionType": {"kind": "aligned"}, "defpt": [5.0, 5.0, 0.0], "textMid": [6.0, 6.0, 0.0],
        "p13": [1.0, 0.0, 0.0], "p14": [0.0, 1.0, 0.0], "p15": O, "style": "ISO-25", "userTextPosition": true, "textRotation": 0.1, "block": "*D1"}));
    if let EntityKind::Dimension(dm) = &mut dim {
        dm.kind = DimKind::Angular3P;
        let style = serde_json::to_value(DimStyle {
            text_color: Color::Index(1),
            suppress_ext1: true,
            decimals: 1,
            text_height: 3.0,
            decimal_separator: ",".into(),
            ..DimStyle::default()
        })
        .unwrap();
        for field in ["textColor", "suppressExt1", "decimals", "textHeight", "decimalSeparator"] {
            dm.overrides.insert(field.into(), style[field].clone());
        }
    }
    d.add(&Space::Model, on("0"), dim).unwrap();
    if let Some(EntityKind::Viewport(mut v)) =
        d.layouts.iter().find(|l| l.name == "Layout1").and_then(|l| l.entities.iter().next()).map(|e| e.kind.clone())
    {
        v.frozen_layers = vec!["Walls".into()];
        v.locked = true;
        v.id = 3;
        d.add(&Space::Paper("Layout1".into()), on("0"), EntityKind::Viewport(v)).unwrap();
    }
    let pline = d.model.iter().find(|e| matches!(e.kind, EntityKind::LwPolyline(_))).map(|e| e.handle).unwrap();
    d.constraints.push(Constraint {
        id: 3,
        kind: ConstraintKind::Coincident,
        refs: vec![GeomRef::new(pline, Sub::Vertex(1)), GeomRef::new(line, Sub::End)],
        name: String::new(),
        expr: String::new(),
    });
    d.constraints.push(Constraint {
        id: 4,
        kind: ConstraintKind::Distance(DistAxis::Aligned),
        refs: vec![GeomRef::new(pline, Sub::Segment(0))],
        name: "d2".into(),
        expr: "width/2+d1+missing".into(),
    });
    d.parametric.parameters.push(Parameter { name: "width".into(), expr: "40".into(), description: "The room's width".into() });
    d.parametric.settings.infer = true;
    d.parametric.settings.bars_visible = false;
    d.parametric.settings.bar_exceptions = vec![line];
    d.parametric.settings.dim_exceptions = vec![line, Handle(0xFFFF)];
    d.parametric.settings.auto_types = vec!["Coincident".into(), "HorizontalDistance".into()];
    d.plot_style_tables.push(PlotStyleTable::named(
        "full.stb",
        "Every setting",
        vec![PlotStyle {
            description: "Thick red".into(),
            color: Some(Rgb(255, 0, 0)),
            grayscale: true,
            linetype: Some("Dashed".into()),
            lineweight: Some(70),
            end: EndStyle::Round,
            join: JoinStyle::Bevel,
            fill: FillStyle::SlantLeft,
            ..PlotStyle::object("Thick")
        }],
    ));
    d.header.set_str("DWGCODEPAGE", "ANSI_1252");
    d.header.set_i64("USERI5", 1 << 60);
    (d, line)
}

/// A session holding `d` with a comment thread on `on` and a reply.
fn with_comment(d: &Drawing, on: Handle) -> CadSession {
    let mut session = CadSession::create(d).unwrap();
    let caller = Caller { principal: "user:ann".into(), person: true, now: "2026-12-05T00:00:00Z".into(), name: None, role: Role::Edit };
    session
        .write_comments("user:ann", |model, tx| {
            let added = comments::write(
                model,
                tx,
                "comment.add",
                &json!({"anchor": {"ids": [on.hex()], "point": {"x": 1.0, "y": 2.0}, "label": "Wall"}, "body": "Check"}),
                &caller,
            )?;
            comments::write(model, tx, "comment.reply", &json!({"id": added["id"], "body": "Done", "name": "Ann"}), &caller)?;
            comments::write(model, tx, "comment.add", &json!({"anchor": {"page": "model", "point": {"x": 5.0, "y": 5.0}}, "body": "Here"}), &caller)
        })
        .unwrap();
    session
}

#[test]
fn a_drawing_with_every_feature_conforms_to_the_schema() {
    let (d, line) = every_feature();
    let mut session = with_comment(&d, line);
    assert_conforms("a drawing with every feature", session.kdm_state());
    // An edit in the session: entities moved, a group's members pruned, a layer renamed.
    let mut after = session.drawing().clone();
    let gone = after.model.iter().find(|e| matches!(e.kind, EntityKind::Circle(_))).map(|e| e.handle).unwrap();
    after.remove_entity(gone);
    for g in &mut after.groups {
        g.members.retain(|h| *h != gone);
    }
    if let Some(layer) = after.layer_mut("Walls") {
        layer.description = "Outer walls".into();
    }
    session.record(&Origin::person("user:ann"), &after).unwrap();
    assert_conforms("the drawing after an edit", session.kdm_state());
    // The drawing saved as a `.kcad` and opened again.
    let file = kdm_model::file::save_file(session.kdm_state(), None).unwrap();
    let opened = kdm_model::file::open_file(&file).unwrap();
    let reopened = CadSession::open_snapshot(&opened.content).unwrap();
    assert_conforms("the drawing's .kcad, opened", reopened.kdm_state());
}

/// A label an older drawing keeps inside its entity's `kind`, edited: the characters deleted from
/// it are in `removedText`, those typed in the `text` field marked with their place in it.
#[test]
fn a_label_kept_inside_the_geometry_conforms_after_typing() {
    let mut d = Drawing::new_metric();
    let text = add(&mut d, &Space::Model, on("0"), json!({"kind": "text", "insert": O, "height": 2.5, "value": "Plan"}));
    let (mut kdm_state, ids) = common::new_kdm_state(&d);
    let object = ids.entities.object(text).unwrap().clone();
    kdm_state
        .transact(&Origin::system("older"), |tx| {
            let mut register = tx.get(&object, "kind")?;
            register["value"] = json!("Plan");
            tx.set(&object, "kind", register)?;
            let length = tx.text_len(&object, "text")?;
            if length > 0 {
                tx.text_delete(&object, "text", 0, length)?;
            }
            Ok(())
        })
        .unwrap();
    let mut session = KitSession::from_kdm_state(kdm_state, Box::new(MemoryBlobs::default())).unwrap();
    common::edit(&mut session, |d| {
        d.modify_entity(text, |e| {
            if let EntityKind::Text(t) = &mut e.kind {
                t.value = "Pla!".into();
            }
        })
        .unwrap();
    });
    let content: Value = serde_json::from_slice(&session.kdm_state().content_snapshot().unwrap()).unwrap();
    let entity = &content["objects"][object.as_str()];
    assert_eq!(entity["removedText"], json!({"3": true}), "{entity}");
    assert_eq!(entity["text"][0]["attributes"]["originalOffset"], json!(3), "{entity}");
    assert_conforms("an older label after typing", session.kdm_state());
}

/// Every DXF the repository commits (the conformance files, the cases' inputs, the example and the
/// editor's sample) that the kit opens, written to a KDM state.
#[test]
fn every_committed_drawing_opens_as_content_that_conforms_to_the_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = Vec::new();
    let mut folders: Vec<PathBuf> = ["conformance", "cases", "examples", "web/public/sample"].iter().map(|f| root.join(f)).collect();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display())) {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")) {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut opened = Vec::new();
    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        // A file the kit refuses (a truncated one, one holding an infinite number) has no content.
        let Ok(d) = kdm_model::decode(&name, &bytes) else { continue };
        let Ok(session) = CadSession::create(&d) else { continue };
        assert_conforms(&path.display().to_string(), session.kdm_state());
        opened.push(name);
    }
    for name in ["apartment.dxf", "Sample.dxf", "basic.dxf"] {
        assert!(opened.iter().any(|o| o == name), "{name} opens: {opened:?}");
    }
}

/// The JSON block of `docs/format.md`'s "A minimal file" section.
fn minimal_file_on_the_format_page() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/format.md");
    let page = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let section = page.split_once("## A minimal file").map_or("", |(_, rest)| rest);
    let block = section.split_once("```json\n").and_then(|(_, rest)| rest.split_once("\n```")).map(|(block, _)| block);
    let block = block.unwrap_or_else(|| panic!("docs/format.md: no ```json block under \"A minimal file\""));
    serde_json::from_str(block).unwrap_or_else(|error| panic!("docs/format.md: the minimal file is not JSON: {error}"))
}

/// The ids of `content`'s objects by type, for the types that have exactly one object.
fn ids_by_type(content: &Value) -> BTreeMap<String, Option<String>> {
    let mut out = BTreeMap::new();
    for (id, object) in content.get("objects").and_then(Value::as_object).into_iter().flatten() {
        let ty = object.get("$type").and_then(Value::as_str).unwrap_or_default().to_owned();
        out.entry(ty).and_modify(|seen| *seen = None).or_insert_with(|| Some(id.clone()));
    }
    out
}

#[test]
fn the_minimal_file_on_the_format_page_is_what_the_kit_stores() {
    // A drawing holding layer 0 and one line, in millimetres.
    let mut d = Drawing {
        layers: vec![Layer::default()],
        linetypes: Vec::new(),
        text_styles: Vec::new(),
        dim_styles: Vec::new(),
        mleader_styles: Vec::new(),
        table_styles: Vec::new(),
        layouts: Vec::new(),
        header: Header::default(),
        ..Drawing::new_metric()
    };
    d.header.set_i64("INSUNITS", 4);
    add(&mut d, &Space::Model, Common::default(), json!({"kind": "line", "a": O, "b": [100.0, 50.0, 0.0]}));
    let session = CadSession::create(&d).unwrap();
    let file = kdm_model::file::save_file(session.kdm_state(), None).unwrap();
    let opened = kdm_model::file::open_file(&file).unwrap();
    let stored: Value = serde_json::from_slice(&opened.content).unwrap();
    let page = minimal_file_on_the_format_page();
    // The kit mints new ids for every drawing: the page's stand for them, matched by type (each
    // type has one object here) and the document id by its member.
    let mut text = stored.to_string();
    let theirs = ids_by_type(&page);
    for (ty, ours) in ids_by_type(&stored) {
        if let (Some(ours), Some(Some(theirs))) = (ours, theirs.get(&ty))
            && ours != *theirs
        {
            text = text.replace(&ours, theirs);
        }
    }
    if let (Some(ours), Some(theirs)) = (stored["docId"].as_str(), page["docId"].as_str()) {
        text = text.replace(ours, theirs);
    }
    let stored: Value = serde_json::from_str(&text).unwrap();
    let pretty = serde_json::to_string_pretty(&stored).unwrap_or_default();
    assert!(stored == page, "docs/format.md's minimal file is not what the kit stores; the kit stores:\n{pretty}");
    assert_conforms("the minimal file", session.kdm_state());
}

#[test]
fn grid_columns_and_moved_dimension_text_are_stored_in_whole_words() {
    let mut d = Drawing::new_metric();
    let line = add(&mut d, &Space::Model, on("0"), json!({"kind": "line", "a": O, "b": [1.0, 0.0, 0.0]}));
    let mut door = Block::new("Door");
    door.entities.push(kition_cad_doc::Entity::new(Handle(d.handseed), kind(json!({"kind": "line", "a": O, "b": [0.0, 9.0, 0.0]}))));
    d.handseed += 1;
    d.blocks.insert("Door".into(), std::sync::Arc::new(door));
    let written = [
        json!({"kind": "insert", "block": "Door", "insert": O, "columns": 3, "rows": 2, "columnSpacing": 10.0, "rowSpacing": 12.0}),
        json!({"kind": "table", "insert": O, "columnWidths": [10.0, 20.0], "rowHeights": [5.0], "cells": [[{"text": "A"}, {"text": "B"}]]}),
        json!({"kind": "dimension", "dimensionType": {"kind": "aligned"}, "defpt": [5.0, 5.0, 0.0], "textMid": [6.0, 6.0, 0.0],
            "p13": [1.0, 0.0, 0.0], "p14": [0.0, 1.0, 0.0], "p15": O, "style": "Standard", "userTextPosition": true}),
    ];
    for v in &written {
        let read = kind(v.clone());
        assert_eq!(kind(serde_json::to_value(&read).unwrap()), read, "{v} reads back the same");
        add(&mut d, &Space::Model, on("0"), v.clone());
    }
    let content = content(&d, line);
    let entities = objects(&content, "Entity");
    let of = |k: &str| entities.iter().copied().find(|e| e["kind"]["kind"] == k).unwrap()["kind"].clone();
    let (insert, table, dimension) = (of("insert"), of("table"), of("dimension"));
    assert_eq!(
        (&insert["columns"], &insert["columnSpacing"], &insert["rows"], &insert["rowSpacing"]),
        (&json!(3), &json!(10), &json!(2), &json!(12))
    );
    assert_eq!(table["columnWidths"], json!([10, 20]));
    assert_eq!(dimension["userTextPosition"], json!(true));
    for (value, old) in [(&insert, "cols"), (&insert, "colSpacing"), (&table, "colWidths"), (&dimension, "userTextPos")] {
        assert!(value.get(old).is_none(), "`{old}` is not stored: {value}");
    }
    let EntityKind::Insert(i) = kind(json!({"kind": "insert", "block": "Door", "insert": O, "cols": 3, "colSpacing": 10.0})) else {
        panic!("an insert")
    };
    assert_eq!((i.columns, i.column_spacing), (1, 0.0), "the abbreviated names are not read");
}
