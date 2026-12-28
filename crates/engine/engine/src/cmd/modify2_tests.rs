use kition_cad_doc::{EntityKind, Handle, Space};
use kition_cad_geom::{Arc, Line, Polyline, Segment, Vec2};
use serde_json::{Value, json};

use super::{TRIM_ROOM, curves, hits_beside, trim_other};
use crate::Session;

fn last(s: &Session) -> EntityKind {
    s.doc().unwrap().model.last().unwrap().kind.clone()
}

fn kind(s: &Session, h: &str) -> EntityKind {
    s.doc().unwrap().entity(Handle::parse_hex(h).unwrap()).unwrap().kind.clone()
}

fn h(r: &Value) -> String {
    r["id"].as_str().or_else(|| r["ids"][0].as_str()).unwrap().to_string()
}

fn near(a: Vec2, x: f64, y: f64) -> bool {
    a.near(Vec2::new(x, y), 1e-6)
}

fn pline(s: &mut Session, pts: Value, closed: bool) -> String {
    h(&s.execute("polyline.add", &json!({"vertices": pts, "closed": closed})).unwrap())
}

fn poly(k: &EntityKind) -> kition_cad_doc::LwPolyline {
    match k {
        EntityKind::LwPolyline(p) => p.clone(),
        k => panic!("not a polyline: {k:?}"),
    }
}

fn arc_of(k: &EntityKind) -> Arc {
    match k {
        EntityKind::Arc(a) => Arc::new(a.center.xy(), a.radius, a.start, a.end),
        k => panic!("not an arc: {k:?}"),
    }
}

// ---------------- PEDIT ----------------

#[test]
fn pedit_json_options() {
    let mut s = Session::new();
    let p = pline(&mut s, json!([[0, 0], [10, 0], [10, 10], [0, 10]]), false);
    s.execute("polyline.edit", &json!({"id": p, "option": "close"})).unwrap();
    assert!(poly(&kind(&s, &p)).closed);
    s.execute("polyline.edit", &json!({"id": p, "option": "open"})).unwrap();
    assert!(!poly(&kind(&s, &p)).closed);
    s.execute("polyline.edit", &json!({"id": p, "option": "width", "width": 0.5})).unwrap();
    assert_eq!(poly(&kind(&s, &p)).const_width, 0.5);
    s.execute("polyline.edit", &json!({"id": p, "option": "fit"})).unwrap();
    let f = poly(&kind(&s, &p));
    assert_eq!(f.vertices.len(), 7);
    assert!(f.vertices.iter().take(6).all(|v| v.bulge.abs() > 1e-6), "fit curve is all arcs");
    // Tangent continuity at an original vertex.
    let segs = Polyline { vertices: f.vertices.clone(), closed: false }.segments();
    assert!(segs[1].tangent(1.0).near(segs[2].tangent(0.0), 1e-6));
    assert!(near(f.vertices[2].p, 10.0, 0.0), "original vertices are kept");
    s.execute("polyline.edit", &json!({"id": p, "option": "decurve"})).unwrap();
    assert!(poly(&kind(&s, &p)).vertices.iter().all(|v| v.bulge == 0.0));
    let q = pline(&mut s, json!([[0, 20], [10, 20], [10, 30], [0, 30]]), false);
    s.execute("polyline.edit", &json!({"id": q, "option": "spline"})).unwrap();
    let sp = poly(&kind(&s, &q));
    assert_eq!(sp.vertices.len(), 25);
    assert!(near(sp.vertices[0].p, 0.0, 20.0) && near(sp.vertices[24].p, 0.0, 30.0));
    s.execute("polyline.edit", &json!({"id": q, "option": "reverse"})).unwrap();
    assert!(near(poly(&kind(&s, &q)).vertices[0].p, 0.0, 30.0));
    s.execute("polyline.edit", &json!({"id": q, "option": "ltypegen"})).unwrap();
    assert!(poly(&kind(&s, &q)).plinegen);
    // Vertex editing.
    let r = pline(&mut s, json!([[0, 50], [5, 50], [10, 50]]), false);
    s.execute("polyline.edit", &json!({"id": r, "option": "vertex", "action": "move", "index": 1, "to": [5, 55]})).unwrap();
    assert!(near(poly(&kind(&s, &r)).vertices[1].p, 5.0, 55.0));
    s.execute("polyline.edit", &json!({"id": r, "option": "vertex", "action": "insert", "index": 0, "to": [2, 52]})).unwrap();
    assert_eq!(poly(&kind(&s, &r)).vertices.len(), 4);
    s.execute("polyline.edit", &json!({"id": r, "option": "vertex", "action": "width", "index": 0, "startWidth": 1, "endWidth": 0})).unwrap();
    assert_eq!(poly(&kind(&s, &r)).vertices[0].start_width, 1.0);
    assert!(s.execute("polyline.edit", &json!({"id": r, "option": "vertex", "index": 99, "to": [0, 0]})).is_err());
    assert!(s.execute("polyline.edit", &json!({"id": r, "option": "bogus"})).is_err());
    // A line is converted, then joined with a touching arc and polyline.
    let l = h(&s.execute("line.add", &json!({"points": [[0, 100], [10, 100]]})).unwrap());
    let a = h(&s.execute("arc.add", &json!({"center": [10, 105], "radius": 5, "start": -90, "end": 90})).unwrap());
    let far = h(&s.execute("line.add", &json!({"points": [[50, 50], [60, 60]]})).unwrap());
    let tail = pline(&mut s, json!([[10, 110], [0, 110]]), false);
    let r = s.execute("polyline.edit", &json!({"id": l, "option": "join", "joinIds": [a, tail, far]})).unwrap();
    assert_eq!(r["joined"], 2);
    let j = poly(&kind(&s, &l));
    assert_eq!(j.vertices.len(), 4);
    assert!(j.vertices[1].bulge > 0.9);
    assert!(s.doc().unwrap().entity(Handle::parse_hex(&far).unwrap()).is_some(), "unconnected objects stay");
    let c = h(&s.execute("circle.add", &json!({"center": [0, 0], "radius": 1})).unwrap());
    assert!(s.execute("polyline.edit", &json!({"id": c, "option": "close"})).is_err());
}

#[test]
fn join_keeps_selected_objects_outside_the_chain() {
    let mut s = Session::new();
    let a = h(&s.execute("line.add", &json!({"points": [[0, 0], [5, 0]]})).unwrap());
    let b = h(&s.execute("line.add", &json!({"points": [[5, 0], [5, 5]]})).unwrap());
    let far = h(&s.execute("line.add", &json!({"points": [[50, 50], [60, 60]]})).unwrap());
    let c = h(&s.execute("circle.add", &json!({"center": [50, 50], "radius": 2})).unwrap());
    let r = s.execute("object.join", &json!({"ids": [a, b, far, c]})).unwrap();
    let joined = r["id"].as_str().unwrap().to_string();
    assert_eq!(poly(&kind(&s, &joined)).vertices.len(), 3);
    let d = s.doc().unwrap();
    assert!(d.entity(Handle::parse_hex(&a).unwrap()).is_none());
    assert!(d.entity(Handle::parse_hex(&b).unwrap()).is_none());
    assert!(d.entity(Handle::parse_hex(&far).unwrap()).is_some(), "unconnected line stays");
    assert!(d.entity(Handle::parse_hex(&c).unwrap()).is_some(), "unrelated circle stays");
}

#[test]
fn pedit_command_line() {
    let mut s = Session::new();
    pline(&mut s, json!([[0, 0], [10, 0], [10, 10]]), false);
    s.cmdline("pedit 5,0 c").unwrap();
    assert!(poly(&last(&s)).closed);
    s.cmdline("w 0.25").unwrap();
    s.cmdline("f").unwrap();
    assert!(poly(&last(&s)).vertices.len() > 3);
    s.cmdline("d").unwrap();
    assert_eq!(poly(&last(&s)).vertices.len(), 3, "decurve restores the frame");
    s.cmdline("u").unwrap();
    assert!(poly(&last(&s)).vertices.len() > 3, "undo the decurve");
    s.cmdline("u u").unwrap();
    s.cmdline("o").unwrap();
    assert!(!poly(&last(&s)).closed);
    s.cmdline("e n m 10,-5 x").unwrap();
    assert!(near(poly(&last(&s)).vertices[1].p, 10.0, -5.0));
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.state().unwrap().undo.len(), 2, "one undo step for the PEDIT session");
    // Line conversion and join.
    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[0, 0], [5, 0]]})).unwrap();
    s.execute("line.add", &json!({"points": [[5, 0], [5, 5]]})).unwrap();
    s.cmdline("pedit 2,0 y j 5,3").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(s.doc().unwrap().model.len(), 1);
    assert_eq!(poly(&last(&s)).vertices.len(), 3);
}

// ---------------- SPLINEDIT ----------------

#[test]
fn splinedit_json_and_command_line() {
    let mut s = Session::new();
    let sp = h(&s.execute("spline.add", &json!({"fit": [[0, 0], [2, 2], [4, 0], [6, 2]]})).unwrap());
    s.execute("spline.edit", &json!({"id": sp, "option": "close"})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if x.closed && x.is_periodic() && x.fit.len() == 4));
    s.execute("spline.edit", &json!({"id": sp, "option": "open"})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if !x.closed && x.fit.len() == 4));
    s.execute("spline.edit", &json!({"id": sp, "option": "reverse"})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if near(x.fit[0], 6.0, 2.0)));
    s.execute("spline.edit", &json!({"id": sp, "option": "move", "index": 0, "to": [7, 3]})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if near(x.fit[0], 7.0, 3.0)));
    s.execute("spline.edit", &json!({"id": sp, "option": "refit", "fit": [[0, 0], [1, 1], [2, 0]]})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if x.fit.len() == 3));
    s.execute("spline.edit", &json!({"id": sp, "option": "purge"})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if x.fit.is_empty()));
    assert!(s.execute("spline.edit", &json!({"id": sp, "option": "refit"})).is_err());
    s.execute("spline.edit", &json!({"id": sp, "option": "move", "index": 1, "to": [1, 5]})).unwrap();
    s.execute("spline.edit", &json!({"id": sp, "option": "polyline", "precision": 4})).unwrap();
    assert!(matches!(kind(&s, &sp), EntityKind::LwPolyline(p) if p.vertices.len() > 4));
    assert!(s.execute("spline.edit", &json!({"id": sp, "option": "close"})).is_err());

    let mut s = Session::new();
    s.execute("spline.add", &json!({"control": [[0, 0], [2, 3], [4, 0], [6, 3]]})).unwrap();
    s.cmdline("splinedit 0,0 c").unwrap();
    assert!(matches!(last(&s), EntityKind::Spline(x) if x.closed));
    s.cmdline("o r u").unwrap();
    assert!(matches!(last(&s), EntityKind::Spline(x) if !x.closed && near(x.control[0], 0.0, 0.0)));
    s.cmdline("f p p").unwrap();
    assert!(s.running.is_none());
    assert!(matches!(last(&s), EntityKind::LwPolyline(_)));
}

// ---------------- LENGTHEN ----------------

#[test]
fn lengthen_json() {
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap());
    assert_eq!(s.execute("object.lengthen", &json!({"id": l})).unwrap()["length"], 10.0);
    s.execute("object.lengthen", &json!({"id": l, "delta": 2})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if (x.b.x - 12.0).abs() < 1e-9));
    s.execute("object.lengthen", &json!({"id": l, "delta": -2, "pick": [0, 0]})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if (x.a.x - 2.0).abs() < 1e-9));
    s.execute("object.lengthen", &json!({"id": l, "factor": 0.5})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if (x.b.x - 7.0).abs() < 1e-9));
    s.execute("object.lengthen", &json!({"id": l, "total": 3})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if (x.b.x - 5.0).abs() < 1e-9));
    s.execute("object.lengthen", &json!({"id": l, "to": [9, 4]})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if (x.b.x - 9.0).abs() < 1e-9 && x.b.y == 0.0));
    assert!(s.execute("object.lengthen", &json!({"id": l, "delta": -100})).is_err());
    assert!(s.execute("object.lengthen", &json!({"id": l, "deltaAngle": 10})).is_err());
    let a = h(&s.execute("arc.add", &json!({"center": [0, 0], "radius": 1, "start": 0, "end": 90})).unwrap());
    s.execute("object.lengthen", &json!({"id": a, "deltaAngle": 90})).unwrap();
    assert!((arc_of(&kind(&s, &a)).sweep() - std::f64::consts::PI).abs() < 1e-9);
    s.execute("object.lengthen", &json!({"id": a, "totalAngle": 45, "pick": [1, 0]})).unwrap();
    let g = arc_of(&kind(&s, &a));
    assert!((g.sweep() - std::f64::consts::FRAC_PI_4).abs() < 1e-9 && near(g.end_point(), -1.0, 0.0));
    s.execute("object.lengthen", &json!({"id": a, "total": std::f64::consts::FRAC_PI_2})).unwrap();
    assert!((arc_of(&kind(&s, &a)).sweep() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert!(s.execute("object.lengthen", &json!({"id": a, "factor": 10})).is_err());
    let p = pline(&mut s, json!([[0, 10], [5, 10], [5, 15]]), false);
    s.execute("object.lengthen", &json!({"id": p, "delta": 5})).unwrap();
    assert!(near(poly(&kind(&s, &p)).vertices[2].p, 5.0, 20.0));
    s.execute("object.lengthen", &json!({"id": p, "total": 20, "pick": [0, 10]})).unwrap();
    assert!(near(poly(&kind(&s, &p)).vertices[0].p, -5.0, 10.0));
}

#[test]
fn lengthen_command_line() {
    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    s.cmdline("lengthen 5,0").unwrap();
    assert!(s.log.iter().any(|l| l.contains("Current length: 10.0000")));
    s.cmdline("de 2 9,0 9,0 u").unwrap();
    assert!(matches!(last(&s), EntityKind::Line(x) if (x.b.x - 12.0).abs() < 1e-9));
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    s.cmdline("lengthen t 4 1,0").unwrap();
    s.cmdline("").unwrap();
    assert!(matches!(last(&s), EntityKind::Line(x) if (x.a.x - 8.0).abs() < 1e-9));
    s.cmdline("lengthen p 50 11,0").unwrap();
    s.cmdline("").unwrap();
    assert!(matches!(last(&s), EntityKind::Line(x) if (x.b.x - 10.0).abs() < 1e-9));
    s.cmdline("lengthen dy 9.5,0 20,3").unwrap();
    s.cmdline("").unwrap();
    assert!(matches!(last(&s), EntityKind::Line(x) if (x.b.x - 20.0).abs() < 1e-9));
    s.execute("arc.add", &json!({"center": [50, 0], "radius": 1, "start": 0, "end": 90})).unwrap();
    s.cmdline("lengthen de a 90 50,1").unwrap();
    s.cmdline("").unwrap();
    assert!((arc_of(&last(&s)).sweep() - std::f64::consts::PI).abs() < 1e-9);
}

// ---------------- ALIGN / BLEND / REVERSE ----------------

#[test]
fn align_json_and_command_line() {
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[0, 0], [2, 0]]})).unwrap());
    s.execute("object.align", &json!({"ids": [l], "s1": [0, 0], "d1": [5, 5], "s2": [2, 0], "d2": [5, 9], "scale": true})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if near(x.a.xy(), 5.0, 5.0) && near(x.b.xy(), 5.0, 9.0)));
    s.execute("object.align", &json!({"ids": [l], "s1": [5, 5], "d1": [0, 0]})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if near(x.a.xy(), 0.0, 0.0) && near(x.b.xy(), 0.0, 4.0)));

    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[0, 0], [2, 0]]})).unwrap();
    s.cmdline("align 1,0").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("0,0 10,10 2,0 10,11").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert!(matches!(last(&s), EntityKind::Line(x) if near(x.a.xy(), 10.0, 10.0) && near(x.b.xy(), 10.0, 12.0)));
    // One pair only: a move.
    s.cmdline("align 10,11").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("10,10 0,0").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert!(matches!(last(&s), EntityKind::Line(x) if near(x.a.xy(), 0.0, 0.0)));
}

#[test]
fn blend_json_and_command_line() {
    let mut s = Session::new();
    let a = h(&s.execute("line.add", &json!({"points": [[0, 0], [5, 0]]})).unwrap());
    let b = h(&s.execute("line.add", &json!({"points": [[10, 3], [15, 3]]})).unwrap());
    let r = s.execute("object.blend", &json!({"id1": a, "p1": [4, 0], "id2": b, "p2": [11, 3]})).unwrap();
    match kind(&s, &h(&r)) {
        EntityKind::Spline(sp) => {
            assert_eq!(sp.degree, 3);
            assert!(near(sp.control[0], 5.0, 0.0) && near(sp.control[3], 10.0, 3.0));
            assert!(sp.control[1].y.abs() < 1e-9 && sp.control[1].x > 5.0, "tangent to the first line");
            assert!((sp.control[2].y - 3.0).abs() < 1e-9 && sp.control[2].x < 10.0, "tangent to the second line");
        }
        k => panic!("{k:?}"),
    }
    let r = s.execute("object.blend", &json!({"id1": a, "p1": [1, 0], "id2": b, "p2": [14, 3], "continuity": "smooth"})).unwrap();
    assert!(matches!(kind(&s, &h(&r)), EntityKind::Spline(sp) if sp.degree == 5 && near(sp.control[0], 0.0, 0.0)));
    let c = h(&s.execute("circle.add", &json!({"center": [30, 0], "radius": 1})).unwrap());
    assert!(s.execute("object.blend", &json!({"id1": a, "p1": [1, 0], "id2": c, "p2": [31, 0]})).is_err());

    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[0, 0], [5, 0]]})).unwrap();
    s.execute("arc.add", &json!({"center": [10, 0], "radius": 2, "start": 90, "end": 180})).unwrap();
    s.cmdline("blend con s 4,0 8,0").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert!(matches!(last(&s), EntityKind::Spline(sp) if sp.degree == 5 && near(*sp.control.last().unwrap(), 8.0, 0.0)));
}

#[test]
fn reverse_json_and_command_line() {
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[0, 0], [5, 0]]})).unwrap());
    let p = pline(&mut s, json!([{"p": [0, 5], "bulge": 1}, [2, 5], [4, 6]]), false);
    let sp = h(&s.execute("spline.add", &json!({"control": [[0, 10], [1, 12], [3, 12], [4, 10]]})).unwrap());
    let p3 = h(&s.execute("polyline.add3d", &json!({"points": [[0, 20, 0], [1, 20, 1]]})).unwrap());
    let c = h(&s.execute("circle.add", &json!({"center": [0, 30], "radius": 1})).unwrap());
    let before = Polyline { vertices: poly(&kind(&s, &p)).vertices, closed: false }.tessellate(1e-3);
    let r = s.execute("object.reverse", &json!({"ids": [l, p, sp, p3, c]})).unwrap();
    assert_eq!(r["reversed"], 4);
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if near(x.a.xy(), 5.0, 0.0)));
    let after = Polyline { vertices: poly(&kind(&s, &p)).vertices, closed: false }.tessellate(1e-3);
    assert!(after.first().unwrap().near(*before.last().unwrap(), 1e-9));
    let mid_b = before[before.len() / 2];
    assert!(after.iter().any(|q| q.near(mid_b, 1e-2)), "same shape");
    assert!(matches!(kind(&s, &sp), EntityKind::Spline(x) if near(x.eval(x.domain().0), 4.0, 10.0)));
    assert!(matches!(kind(&s, &p3), EntityKind::Polyline3d(x) if x.points[0].z == 1.0));

    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[0, 0], [5, 0]]})).unwrap();
    s.cmdline("reverse 2,0").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert!(matches!(last(&s), EntityKind::Line(x) if near(x.a.xy(), 5.0, 0.0)));
}

// ---------------- NCOPY / CHSPACE / FLATTEN ----------------

fn make_block(s: &mut Session) -> String {
    let a = h(&s.execute("line.add", &json!({"points": [[0, 0], [1, 0]]})).unwrap());
    let c = h(&s.execute("circle.add", &json!({"center": [3, 0], "radius": 0.5})).unwrap());
    s.execute("block.addDialog", &json!({"name": "PART", "base": [0, 0], "ids": [a, c], "keep": "delete"})).unwrap();
    h(&s.execute("block.insert", &json!({"name": "PART", "at": [10, 10], "rotation": 90})).unwrap())
}

#[test]
fn ncopy_json_and_command_line() {
    let mut s = Session::new();
    let ins = make_block(&mut s);
    let r = s.execute("object.copyNested", &json!({"id": ins, "pick": [10, 13]})).unwrap();
    assert_eq!(r["ids"].as_array().unwrap().len(), 1);
    assert!(matches!(last(&s), EntityKind::Circle(c) if near(c.center.xy(), 10.0, 13.0)));
    let r = s.execute("object.copyNested", &json!({"id": ins, "delta": [5, 0]})).unwrap();
    assert_eq!(r["ids"].as_array().unwrap().len(), 2);
    assert!(matches!(last(&s), EntityKind::Circle(c) if near(c.center.xy(), 15.0, 13.0)));
    let line = h(&s.execute("line.add", &json!({"points": [[50, 50], [51, 50]]})).unwrap());
    assert!(s.execute("object.copyNested", &json!({"id": line})).is_err());

    let mut s = Session::new();
    make_block(&mut s);
    s.cmdline("ncopy 10,10.5").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("0,0 20,0").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert!(matches!(last(&s), EntityKind::Line(l) if near(l.a.xy(), 30.0, 10.0) && near(l.b.xy(), 30.0, 11.0)));
}

#[test]
fn chspace_json_and_command_line() {
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap());
    // A viewport on Layout1 showing model (0,0) at paper (5,5) at scale 1:2.
    let vp = kition_cad_doc::Viewport {
        center: kition_cad_geom::Vec3::new(5.0, 5.0, 0.0),
        width: 8.0,
        height: 6.0,
        view_center: Vec2::ZERO,
        view_height: 12.0,
        id: 2,
        locked: false,
        frozen_layers: Vec::new(),
        layer_colors: Vec::new(),
    };
    s.doc_mut().unwrap().add(&Space::Paper("Layout1".into()), Default::default(), EntityKind::Viewport(vp)).unwrap();
    let r = s.execute("object.changeSpace", &json!({"ids": [l]})).unwrap();
    assert_eq!(r["moved"], 1);
    assert_eq!(r["to"], "Layout1");
    let hh = Handle::parse_hex(&l).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.space_of(hh), Some(Space::Paper("Layout1".into())));
    assert!(matches!(&d.entity(hh).unwrap().kind, EntityKind::Line(x) if near(x.a.xy(), 5.0, 5.0) && near(x.b.xy(), 10.0, 5.0)));
    // Back to model space from the layout.
    s.state_mut().unwrap().space = Space::Paper("Layout1".into());
    s.execute("object.changeSpace", &json!({"ids": [l]})).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.space_of(hh), Some(Space::Model));
    assert!(matches!(&d.entity(hh).unwrap().kind, EntityKind::Line(x) if near(x.b.xy(), 10.0, 0.0)));
    s.state_mut().unwrap().space = Space::Model;
    assert!(s.execute("object.changeSpace", &json!({"ids": [l], "to": "Nope"})).is_err());

    s.cmdline("chspace 5,0").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert_eq!(s.doc().unwrap().space_of(hh), Some(Space::Paper("Layout1".into())));
    assert!(s.log.iter().any(|l| l.contains("changed from MODEL space to PAPER space")));
}

#[test]
fn flatten_json_and_command_line() {
    let mut s = Session::new();
    let p3 = h(&s.execute("polyline.add3d", &json!({"points": [[0, 0, 5], [1, 0, 6], [1, 1, 7]]})).unwrap());
    let l = h(&s.execute("line.add", &json!({"points": [[0, 5], [3, 5]]})).unwrap());
    s.doc_mut()
        .unwrap()
        .modify_entity(Handle::parse_hex(&l).unwrap(), |e| {
            if let EntityKind::Line(x) = &mut e.kind {
                x.a.z = 4.0;
            }
            e.common.thickness = 2.0;
        })
        .unwrap();
    let r = s.execute("object.flatten", &json!({"ids": [p3, l]})).unwrap();
    assert_eq!(r["flattened"], 2);
    assert!(matches!(kind(&s, &p3), EntityKind::LwPolyline(p) if p.vertices.len() == 3));
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if x.a.z == 0.0));
    assert_eq!(s.doc().unwrap().entity(Handle::parse_hex(&l).unwrap()).unwrap().common.thickness, 0.0);

    let mut s = Session::new();
    s.execute("polyline.add3d", &json!({"points": [[0, 0, 5], [4, 0, 6]]})).unwrap();
    s.cmdline("flatten 2,0").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert!(matches!(last(&s), EntityKind::LwPolyline(_)));
}

// ---------------- FILLET extensions ----------------

#[test]
fn fillet_line_arc_and_arcs() {
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[-10, 0], [10, 0]]})).unwrap());
    let a = h(&s.execute("arc.add", &json!({"center": [0, 4], "radius": 3, "start": 180, "end": 360})).unwrap());
    // Arc bottom is at y=1; a fillet of radius 1 between the line (below) and the arc.
    let r = s.execute("object.fillet", &json!({"id1": l, "p1": [8, 0], "id2": a, "p2": [3, 4], "radius": 1})).unwrap();
    let fa = arc_of(&kind(&s, r["arc"].as_str().unwrap()));
    assert!((fa.radius - 1.0).abs() < 1e-9 && (fa.center.y - 1.0).abs() < 1e-9 && fa.center.x > 0.0, "{fa:?}");
    // Tangent points: the line now ends under the fillet centre; the arc ends where it touches.
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if (x.a.x - fa.center.x).abs() < 1e-9 && x.b.x == 10.0));
    let ga = arc_of(&kind(&s, &a));
    assert!((ga.start_point().dist(fa.center) - 1.0).abs() < 1e-6 || (ga.end_point().dist(fa.center) - 1.0).abs() < 1e-6);
    // Endpoints connect.
    assert!(fa.start_point().near(Vec2::new(fa.center.x, 0.0), 1e-6) || fa.end_point().near(Vec2::new(fa.center.x, 0.0), 1e-6));

    // Two arcs.
    let mut s = Session::new();
    let a1 = h(&s.execute("arc.add", &json!({"center": [0, 0], "radius": 2, "start": 0, "end": 90})).unwrap());
    let a2 = h(&s.execute("arc.add", &json!({"center": [5, 0], "radius": 2, "start": 90, "end": 180})).unwrap());
    let r = s.execute("object.fillet", &json!({"id1": a1, "p1": [1.4, 1.4], "id2": a2, "p2": [3.6, 1.4], "radius": 1})).unwrap();
    let fa = arc_of(&kind(&s, r["arc"].as_str().unwrap()));
    assert!((fa.center.x - 2.5).abs() < 1e-9 && fa.center.y > 0.0);
    let g1 = arc_of(&kind(&s, &a1));
    let g2 = arc_of(&kind(&s, &a2));
    assert!(
        fa.start_point().near(g1.start_point(), 1e-6) || fa.start_point().near(g1.end_point(), 1e-6) || fa.end_point().near(g1.end_point(), 1e-6)
    );
    assert!(
        fa.start_point().near(g2.start_point(), 1e-6) || fa.end_point().near(g2.start_point(), 1e-6) || fa.end_point().near(g2.end_point(), 1e-6)
    );
    // Zero radius: sharp corner between a line and an arc.
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[-10, 0], [-5, 0]]})).unwrap());
    let a = h(&s.execute("arc.add", &json!({"center": [0, 0], "radius": 3, "start": 90, "end": 150})).unwrap());
    s.execute("object.fillet", &json!({"id1": l, "p1": [-8, 0], "id2": a, "p2": [0, 3], "radius": 0})).unwrap();
    assert!(matches!(kind(&s, &l), EntityKind::Line(x) if near(x.b.xy(), -3.0, 0.0)));
    assert!(near(arc_of(&kind(&s, &a)).end_point(), -3.0, 0.0));
    // Unsupported pairs report an error.
    let t = h(&s.execute("text.add", &json!({"at": [0, 0], "text": "x"})).unwrap());
    assert!(s.execute("object.fillet", &json!({"id1": l, "p1": [-8, 0], "id2": t, "p2": [0, 0], "radius": 1})).is_err());
}

#[test]
fn fillet_polyline_json_and_command_line() {
    let mut s = Session::new();
    let p = pline(&mut s, json!([[0, 0], [10, 0], [10, 10], [0, 10]]), true);
    let r = s.execute("object.fillet", &json!({"id": p, "polyline": true, "radius": 1})).unwrap();
    assert_eq!(r["filleted"], 4);
    let pl = poly(&kind(&s, &p));
    assert_eq!(pl.vertices.len(), 8);
    let area = Polyline { vertices: pl.vertices.clone(), closed: true }.area();
    assert!((area - (100.0 - 4.0 + std::f64::consts::PI)).abs() < 1e-3, "{area}");
    // Too-large radius: corners that do not fit are skipped.
    let q = pline(&mut s, json!([[0, 20], [2, 20], [2, 22]]), false);
    assert_eq!(s.execute("object.fillet", &json!({"id": q, "polyline": true, "radius": 5})).unwrap()["filleted"], 0);

    let mut s = Session::new();
    pline(&mut s, json!([[0, 0], [10, 0], [10, 10]]), false);
    s.cmdline("fillet r 2").unwrap();
    s.cmdline("p 5,0").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(poly(&last(&s)).vertices.len(), 4);
    assert!(s.log.iter().any(|l| l.contains("1 lines were filleted")));
}

#[test]
fn fillet_command_line_line_and_arc() {
    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[-10, 0], [10, 0]]})).unwrap();
    s.execute("arc.add", &json!({"center": [0, 4], "radius": 3, "start": 180, "end": 360})).unwrap();
    s.cmdline("fillet r 1").unwrap();
    s.cmdline("8,0 3,4").unwrap();
    assert!(s.running.is_none());
    assert!(matches!(last(&s), EntityKind::Arc(a) if (a.radius - 1.0).abs() < 1e-9));
}

// ---------------- TRIM / EXTEND for ellipses and splines ----------------

#[test]
fn trim_and_extend_ellipse_and_spline() {
    let mut s = Session::new();
    let e = h(&s.execute("ellipse.add", &json!({"center": [0, 0], "major": [4, 0], "ratio": 0.5})).unwrap());
    s.execute("line.add", &json!({"points": [[0, -5], [0, 5]]})).unwrap();
    let r = s.execute("object.trim", &json!({"id": e, "pick": [4, 0]})).unwrap();
    let nh = r["ids"][0].as_str().unwrap().to_string();
    match kind(&s, &nh) {
        EntityKind::Ellipse(x) => {
            let ge = kition_cad_geom::Ellipse { center: x.center.xy(), major: x.major.xy(), ratio: x.ratio, start: x.start, end: x.end };
            assert!((ge.sweep() - std::f64::consts::PI).abs() < 1e-6);
            assert!(ge.at_param(ge.start + ge.sweep() / 2.0).x < 0.0, "the right half was removed");
        }
        k => panic!("{k:?}"),
    }
    // Extend the elliptical arc back to a new edge.
    s.execute("line.add", &json!({"points": [[3, -5], [3, 5]]})).unwrap();
    let mut s2 = Session::new();
    let ea = h(&s2.execute("ellipse.add", &json!({"center": [0, 0], "major": [4, 0], "ratio": 0.5, "start": 90, "end": 180})).unwrap());
    s2.execute("line.add", &json!({"points": [[2, -5], [2, 5]]})).unwrap();
    s2.execute("object.extend", &json!({"id": ea, "pick": [0, 2]})).unwrap();
    match kind(&s2, &ea) {
        EntityKind::Ellipse(x) => {
            let ge = kition_cad_geom::Ellipse { center: x.center.xy(), major: x.major.xy(), ratio: x.ratio, start: x.start, end: x.end };
            assert!((ge.at_param(ge.start).x - 2.0).abs() < 1e-6, "{:?}", ge.at_param(ge.start));
        }
        k => panic!("{k:?}"),
    }
    // Splines.
    let mut s = Session::new();
    let sp = h(&s.execute("spline.add", &json!({"control": [[0, 0], [3, 3], [6, -3], [9, 0]]})).unwrap());
    s.execute("line.add", &json!({"points": [[4.5, -5], [4.5, 5]]})).unwrap();
    let r = s.execute("object.trim", &json!({"id": sp, "pick": [8.9, 0.0]})).unwrap();
    let nh = r["ids"][0].as_str().unwrap().to_string();
    match kind(&s, &nh) {
        EntityKind::Spline(x) => {
            assert!(near(x.eval(x.domain().0), 0.0, 0.0));
            assert!((x.eval(x.domain().1).x - 4.5).abs() < 1e-6);
        }
        k => panic!("{k:?}"),
    }
    assert!(s.execute("object.extend", &json!({"id": nh, "pick": [4.5, 0]})).is_err());
}

/// A straight way from (0, 0) to (50, 0) with a bump 45 high from x = 20 to x = 30, in the `width` from
/// `from` of a parameter range of 1.
fn bump(from: f64, width: f64) -> kition_cad_geom::Spline {
    let (a, b) = (from, from + width);
    let control = [(0, 0), (7, 0), (14, 0), (20, 0), (20, 60), (30, 60), (30, 0), (36, 0), (43, 0), (50, 0)];
    kition_cad_geom::Spline {
        degree: 3,
        knots: vec![0.0, 0.0, 0.0, 0.0, a, a, a, b, b, b, 1.0, 1.0, 1.0, 1.0],
        control: control.map(|(x, y)| Vec2::new(f64::from(x), f64::from(y))).to_vec(),
        ..Default::default()
    }
}

#[test]
fn a_polyline_keeps_a_splines_bump() {
    let mut s = Session::new();
    let curve = bump(0.301, 1e-9);
    let id = s.doc_mut().unwrap().add(&Space::Model, Default::default(), EntityKind::Spline(curve)).unwrap().hex();
    s.execute("spline.edit", &json!({"id": id, "option": "polyline", "precision": 4})).unwrap();
    let p = poly(&kind(&s, &id));
    assert!(p.vertices.len() <= 41);
    assert!(p.vertices.iter().any(|v| v.p.y > 44.0));
}

#[test]
fn polyline_trim_stops_at_nearby_crossings() {
    let mut s = Session::new();
    let points: Vec<_> = (0..=100).map(|i| [i % 2 * 2, i]).collect();
    let id = pline(&mut s, json!(points), false);
    let p = poly(&kind(&s, &id));
    let cuts: Vec<_> = (1..20)
        .map(|i| {
            let x = f64::from(i) / 10.0;
            Segment::Line(Line::new(Vec2::new(x, -1.0), Vec2::new(x, 101.0)))
        })
        .collect();
    let pick = Vec2::new(2.0, 51.0);
    // Enough to check three segments. Every segment crosses every edge.
    let pieces = super::super::modify::trim_polyline(&p, &cuts, pick, 3 * cuts.len()).unwrap();
    assert_eq!(pieces.len(), 2);
    assert!(near(poly(&pieces[0]).vertices.last().unwrap().p, 1.9, 50.95));
    assert!(near(poly(&pieces[1]).vertices[0].p, 1.9, 51.05));
    assert!(super::super::modify::trim_polyline(&p, &cuts, pick, 1).is_err());
}

#[test]
fn polyline_trim_across_the_start() {
    let mut s = Session::new();
    let id = pline(&mut s, json!([[0, 0], [10, 0], [10, 10], [0, 10]]), true);
    let p = poly(&kind(&s, &id));
    let cuts = [Segment::Line(Line::new(Vec2::new(4.0, -1.0), Vec2::new(4.0, 11.0)))];
    let pieces = super::super::modify::trim_polyline(&p, &cuts, Vec2::new(1.0, 0.0), TRIM_ROOM).unwrap();
    assert_eq!(pieces.len(), 1);
    let kept = poly(&pieces[0]);
    assert!(!kept.closed);
    assert!(near(kept.vertices[0].p, 4.0, 0.0));
    assert!(near(kept.vertices.last().unwrap().p, 4.0, 10.0));
    assert!(super::super::modify::trim_polyline(&p, &cuts, Vec2::new(4.0, 0.0), TRIM_ROOM).is_err());
}

/// What is left of `spline` after a trim at `pick` with the line y = 20 as the cutting edge.
fn trimmed_at_20(spline: &kition_cad_geom::Spline, pick: [f64; 2]) -> std::result::Result<Vec<kition_cad_geom::Spline>, String> {
    let mut s = Session::new();
    let id = s.doc_mut().unwrap().add(&Space::Model, kition_cad_doc::Common::default(), EntityKind::Spline(spline.clone())).unwrap().hex();
    s.execute("line.add", &json!({"points": [[-10, 20], [60, 20]]})).unwrap();
    let answer = s.execute("object.trim", &json!({"id": id, "pick": pick}));
    let ids: Vec<String> = match &answer {
        Ok(answer) => answer["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect(),
        Err(_) => vec![id],
    };
    let left = ids.iter().map(|id| match kind(&s, id) {
        EntityKind::Spline(x) => x,
        k => panic!("{k:?}"),
    });
    let left: Vec<_> = left.collect();
    answer.map(|_| left.clone()).map_err(|why| {
        assert_eq!(left, std::slice::from_ref(spline), "a refused trim changes nothing");
        why.to_string()
    })
}

/// No even steps along the curve meet the bump, and its two crossings with the line are nearer in the
/// curve's parameter than any two that count as one elsewhere: they stay two, and nothing but the part
/// picked goes.
#[test]
fn trim_finds_what_a_spline_has_between_two_near_knots() {
    let ends = |x: &kition_cad_geom::Spline| (x.eval(x.domain().0), x.eval(x.domain().1));
    for width in [1e-6, 1e-9, 1e-12, 1e-13] {
        let bump = bump(0.3, width);
        // As near as the numbers of the parameter there are to each other.
        let tol = 1e-6 + 2e-14 / width;
        // The top of the bump goes, and both ways up to the line stay.
        let left = trimmed_at_20(&bump, [25.0, 45.0]).unwrap();
        let [before, after] = left.as_slice() else { panic!("{width}: {left:?}") };
        assert!(near(ends(before).0, 0.0, 0.0) && (ends(before).1.y - 20.0).abs() < tol, "{width}: {:?}", ends(before));
        assert!(near(ends(after).1, 50.0, 0.0) && (ends(after).0.y - 20.0).abs() < tol, "{width}: {:?}", ends(after));
        assert!(ends(before).1.x < 25.0 && ends(after).0.x > 25.0);
        assert!([before, after].iter().all(|x| x.bounds().max.y < 20.001 + tol), "{width}");
        // The way up to it goes, and the rest stays with the top.
        let left = trimmed_at_20(&bump, [5.0, 0.0]).unwrap();
        let [rest] = left.as_slice() else { panic!("{width}: {left:?}") };
        assert!((ends(rest).0.y - 20.0).abs() < tol && ends(rest).0.x < 25.0 && near(ends(rest).1, 50.0, 0.0), "{width}: {:?}", ends(rest));
        assert!((rest.bounds().max.y - 45.0).abs() < 1e-3);
    }
    // Narrower than the numbers can tell its sides apart, nothing is trimmed.
    let refused = trimmed_at_20(&bump(0.3, 3e-16), [25.0, 45.0]).unwrap_err();
    assert!(refused.contains("too near"), "{refused}");
}

/// A bump at the very start of the curve is not taken for the end of it.
#[test]
fn trim_keeps_a_bump_at_the_end_of_a_spline() {
    let control = [(0, 0), (5, 45), (10, 0), (50, 0), (50, 40)];
    let spike = kition_cad_geom::Spline {
        degree: 1,
        knots: vec![0.0, 0.0, 1e-10, 2e-10, 0.6, 1.0, 1.0],
        control: control.map(|(x, y)| Vec2::new(f64::from(x), f64::from(y))).to_vec(),
        ..Default::default()
    };
    let left = trimmed_at_20(&spike, [30.0, 0.0]).unwrap();
    let [first, last] = left.as_slice() else { panic!("{left:?}") };
    assert!(near(first.eval(first.domain().0), 0.0, 0.0) && (first.bounds().max.y - 45.0).abs() < 1e-3, "{first:?}");
    assert!((first.eval(first.domain().1).y - 20.0).abs() < 1e-3 && near(last.eval(last.domain().1), 50.0, 40.0), "{left:?}");
    // An edge through the end itself cuts nothing off there.
    let mut from_20 = spike;
    from_20.control[0].y = 20.0;
    from_20.knots = vec![0.0, 0.0, 0.2, 0.4, 0.6, 1.0, 1.0];
    for pick in [[2.5, 32.5], [0.0, 20.0]] {
        let left = trimmed_at_20(&from_20, pick).unwrap();
        let [rest] = left.as_slice() else { panic!("{left:?}") };
        assert!((rest.eval(rest.domain().0).y - 20.0).abs() < 1e-6 && near(rest.eval(rest.domain().1), 50.0, 40.0), "{rest:?}");
    }
}

/// A curve that goes to and fro across many cutting edges crosses them in more places than there is
/// memory for. Those next to the pick are what a trim needs, and no others are looked for.
#[test]
fn a_trim_looks_for_the_crossings_next_to_the_pick_alone() {
    const MANY: i32 = 3000;
    let control = (0..=MANY).map(|i| Vec2::new(f64::from(i % 2) * 2.0 - 1.0, f64::from(i))).collect();
    let zigzag = kition_cad_geom::Spline::from_control(control, 1);
    let lines: Vec<Segment> = (0..MANY)
        .map(|i| f64::from(i) / f64::from(MANY) * 1.8 - 0.9)
        .map(|x| Segment::Line(Line::new(Vec2::new(x, -1.0), Vec2::new(x, f64::from(MANY) + 1.0))))
        .collect();
    let pick = Vec2::new(1.0, 1501.0);
    let looked = std::cell::Cell::new(0_usize);
    let curve = zigzag.curve();
    let eval = |t: f64| {
        looked.set(looked.get() + 1);
        curve(t)
    };
    let params = curves::close_params(&zigzag);
    let tp = curves::spline_param_of(&zigzag, pick);
    let (before, after) = hits_beside(&eval, &params, &lines, tp, &|_| false, TRIM_ROOM).unwrap();
    let (before, after) = (before.unwrap(), after.unwrap());
    assert!((curve(before).x - 0.8994).abs() < 1e-6 && (curve(after).x - 0.8994).abs() < 1e-6, "{:?} {:?}", curve(before), curve(after));
    assert!(before < tp && tp < after && looked.get() < 500 * MANY as usize, "{} points looked at", looked.get());
    // More than it may look at is refused, not begun.
    let why = hits_beside(&eval, &params, &lines, tp, &|_| false, 1000).unwrap_err().to_string();
    assert!(why.contains("too many"), "{why}");
    let left = trim_other(&EntityKind::Spline(zigzag.clone()), &lines, pick).unwrap();
    assert_eq!(left.len(), 2);
}

#[test]
fn new_modify_commands_survive_garbage_input() {
    let ids = [
        "polyline.edit",
        "spline.edit",
        "object.lengthen",
        "object.align",
        "object.blend",
        "object.reverse",
        "object.copyNested",
        "object.changeSpace",
        "object.flatten",
        "object.fillet",
        "object.trim",
        "object.extend",
    ];
    let mut s = Session::new();
    let l = h(&s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap());
    let sp = h(&s.execute("spline.add", &json!({"control": [[0, 1], [1, 2], [2, 1]]})).unwrap());
    let e = h(&s.execute("ellipse.add", &json!({"center": [5, 5], "major": [1, 0], "ratio": 0.5})).unwrap());
    for id in ids {
        for p in [
            json!({"id": l, "option": "vertex", "action": "insert", "index": u64::MAX, "to": [1e308, 1e308]}),
            json!({"id": sp, "option": "move", "index": 1e10, "to": [0, 0]}),
            json!({"id": l, "delta": 1e308, "factor": -1, "to": [1e308, -1e308]}),
            json!({"ids": [l, sp, e], "s1": [0, 0], "d1": [0, 0], "s2": [0, 0], "d2": [1e308, 0], "scale": true}),
            json!({"id1": l, "p1": [0, 0], "id2": l, "p2": [0, 0], "radius": 1e308}),
            json!({"id": e, "pick": [1e308, 0], "polyline": true}),
            json!({"id": sp, "pick": [0, 0]}),
            json!({"ids": ["zz"], "to": ""}),
        ] {
            let _ = s.execute(id, &p);
        }
        s.start(id).unwrap();
        for t in ["5,0", "", "x", "1e999", "c", "e", "n", "m", "0,0", "5,5", "u", "x", "", ""] {
            if s.running.is_none() {
                break;
            }
            let _ = s.cmdline(t);
        }
        let _ = s.preview(Vec2::new(-1e300, 1e300));
        s.cancel();
    }
}

#[test]
fn arraypath_json_and_command_line() {
    let mut s = Session::new();
    let dot = h(&s.execute("circle.add", &json!({"center": [0, 1], "radius": 0.25})).unwrap());
    let path = h(&s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap());
    let r = s.execute("object.arrayPath", &json!({"ids": [dot], "path": path, "count": 6})).unwrap();
    assert_eq!(r["ids"].as_array().unwrap().len(), 5);
    assert!(matches!(last(&s), EntityKind::Circle(c) if near(c.center.xy(), 10.0, 1.0)));
    let r = s.execute("object.arrayPath", &json!({"ids": [dot], "path": path, "spacing": 4})).unwrap();
    assert_eq!(r["ids"].as_array().unwrap().len(), 2);
    // Aligned along an arc: the copy turns with the tangent.
    let arc = h(&s.execute("arc.add", &json!({"center": [0, 20], "radius": 5, "start": 0, "end": 180})).unwrap());
    let tick = h(&s.execute("line.add", &json!({"points": [[5, 20], [6, 20]]})).unwrap());
    s.execute("object.arrayPath", &json!({"ids": [tick], "path": arc, "count": 2})).unwrap();
    assert!(matches!(last(&s), EntityKind::Line(l) if near(l.a.xy(), -5.0, 20.0) && near(l.b.xy(), -6.0, 20.0)));
    assert!(s.execute("object.arrayPath", &json!({"ids": [dot], "path": dot})).is_err());

    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 1], "radius": 0.25})).unwrap();
    s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    s.cmdline("arraypath 0.25,1").unwrap();
    s.cmdline("").unwrap();
    s.cmdline("5,0 3").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(s.doc().unwrap().model.len(), 4);
}

#[test]
fn textedit_json_and_command_line() {
    let mut s = Session::new();
    let t = h(&s.execute("text.add", &json!({"at": [0, 0], "text": "old"})).unwrap());
    s.execute("text.edit", &json!({"id": t, "text": "new"})).unwrap();
    assert!(matches!(kind(&s, &t), EntityKind::Text(x) if x.value == "new"));
    let m = h(&s.execute("multilineText.add", &json!({"at": [0, 5], "text": "a"})).unwrap());
    s.execute("text.edit", &json!({"id": m, "text": "x\ny"})).unwrap();
    assert!(matches!(kind(&s, &m), EntityKind::MText(x) if x.contents == "x\\Py"));
    let l = h(&s.execute("line.add", &json!({"points": [[0, 10], [1, 10]]})).unwrap());
    assert!(s.execute("text.edit", &json!({"id": l, "text": "x"})).is_err());
    s.cmdline("textedit 0,0").unwrap();
    s.cmdline("hello world").unwrap();
    s.cmdline("").unwrap();
    assert!(s.running.is_none());
    assert!(matches!(kind(&s, &t), EntityKind::Text(x) if x.value == "hello world"));
}

#[test]
fn explode_polyline3d_keeps_elevations() {
    let mut s = Session::new();
    let p = h(&s.execute("polyline.add3d", &json!({"points": [[0, 0, 5], [1, 0, 6], [1, 1, 7]]})).unwrap());
    s.execute("object.explode", &json!({"ids": [p]})).unwrap();
    let lines: Vec<(f64, f64)> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((l.a.z, l.b.z)),
            _ => None,
        })
        .collect();
    assert_eq!(lines, vec![(5.0, 6.0), (6.0, 7.0)]);
}

/// Snapshot of every model entity, to prove a command left the drawing untouched.
fn model_dump(s: &Session) -> String {
    format!("{:?}", s.doc().unwrap().model.iter().map(|e| e.kind.clone()).collect::<Vec<_>>())
}

#[test]
fn editing_commands_leave_locked_layer_objects_alone() {
    let mut s = Session::new();
    let a = h(&s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap());
    let b = h(&s.execute("line.add", &json!({"points": [[5, -5], [5, 5]]})).unwrap());
    let c = h(&s.execute("line.add", &json!({"points": [[0, 0], [0, 10]]})).unwrap());
    let e = h(&s.execute("line.add", &json!({"points": [[0, 10], [3, 10]]})).unwrap());
    let r = h(&s.execute("rectangle.add", &json!({"p1": [20, 0], "p2": [25, 5]})).unwrap());
    let sp = h(&s.execute("spline.add", &json!({"control": [[0, 20], [2, 23], [4, 23], [6, 20]], "degree": 3})).unwrap());
    s.execute("layer.set", &json!({"name": "0", "locked": true})).unwrap();
    let before = model_dump(&s);
    // Commands that reject the request.
    assert!(s.execute("object.trim", &json!({"id": a, "pick": [2, 0], "edges": [b]})).is_err());
    assert!(s.execute("object.extend", &json!({"id": e, "pick": [3, 10], "edges": [b]})).is_err());
    assert!(s.execute("object.fillet", &json!({"id1": a, "p1": [8, 0], "id2": c, "p2": [0, 8], "radius": 2})).is_err());
    assert!(s.execute("spline.edit", &json!({"id": sp, "option": "move", "index": 1, "to": [2, 29]})).is_err());
    // Commands that skip the locked objects.
    s.execute("select.set", &json!({"ids": [a, r]})).unwrap();
    assert_eq!(s.execute("edit.delete", &json!({})).unwrap()["erased"], 0);
    assert_eq!(s.execute("edit.cut", &json!({"ids": [a]})).unwrap()["cut"], 0);
    assert_eq!(s.execute("object.stretch", &json!({"window": [[-1, -1], [11, 1]], "delta": [10, 0]})).unwrap()["stretched"], 0);
    s.execute("object.explode", &json!({"ids": [r]})).unwrap();
    // The interactive STRETCH (crossing window, base point, second point) too.
    s.start("stretch").unwrap();
    for (x, y) in [(-1.0, -1.0), (11.0, 1.0), (0.0, 0.0), (10.0, 0.0)] {
        s.input(crate::Input::Point(Vec2::new(x, y))).unwrap();
    }
    assert_eq!(model_dump(&s), before);
    // Unlocked, the same edits work.
    s.execute("layer.set", &json!({"name": "0", "locked": false})).unwrap();
    s.execute("object.trim", &json!({"id": a, "pick": [2, 0], "edges": [b]})).unwrap();
    s.execute("object.explode", &json!({"ids": [r]})).unwrap();
    assert_ne!(model_dump(&s), before);
}
