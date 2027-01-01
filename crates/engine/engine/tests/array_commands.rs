//! ARRAY, ARRAYRECT and ARRAYPOLAR at the command line: the type prompt and the edit-array
//! option loops. Each input is its own `cmdline` call (one typed line each).

use kition_cad_engine::Session;
use kition_cad_engine::doc::EntityKind;
use kition_cad_engine::geom::Vec2;
use serde_json::json;

fn typed(s: &mut Session, inputs: &[&str]) {
    for t in inputs {
        s.cmdline(t).unwrap();
    }
}

fn circle_centers(s: &Session) -> Vec<Vec2> {
    s.doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Circle(c) => Some(c.center.xy()),
            _ => None,
        })
        .collect()
}

fn has(pts: &[Vec2], x: f64, y: f64) -> bool {
    pts.iter().any(|p| p.near(Vec2::new(x, y), 1e-6))
}

fn prompt(s: &Session) -> String {
    s.prompt_text()
}

#[test]
fn array_asks_for_the_type_and_continues_as_that_array() {
    // ARRAY ▸ POlar.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [10, 0], "radius": 1})).unwrap();
    typed(&mut s, &["array", "l", ""]);
    assert!(prompt(&s).contains("Enter array type or [Rectangular/PAth/POlar] <Rectangular>"), "{}", prompt(&s));
    typed(&mut s, &["po", "0,0", "i", "4", "x"]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    let c = circle_centers(&s);
    assert_eq!(c.len(), 4);
    assert!(has(&c, 0.0, 10.0) && has(&c, -10.0, 0.0) && has(&c, 0.0, -10.0));

    // AR (alias), Enter takes the default Rectangular.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 0], "radius": 1})).unwrap();
    typed(&mut s, &["ar", "l", "", ""]);
    assert!(prompt(&s).contains("COUnt"), "{}", prompt(&s));
    typed(&mut s, &["cou", "2", "1", "s", "5", "5", ""]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    let c = circle_centers(&s);
    assert_eq!(c.len(), 2);
    assert!(has(&c, 5.0, 0.0));

    // ARRAY ▸ PAth continues at the path prompt with the selected objects.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 1], "radius": 0.25})).unwrap();
    s.execute("line.add", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    typed(&mut s, &["array", "0.25,1", "", "pa", "5,0", "3"]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    assert_eq!(circle_centers(&s).len(), 3);

    // The JSON form dispatches on `type`.
    let mut s = Session::new();
    let r = s.execute("circle.add", &json!({"center": [10, 0], "radius": 1})).unwrap();
    let h = r["id"].clone();
    let r = s.execute("object.array", &json!({"kind": "polar", "ids": [h], "center": [0, 0], "count": 3})).unwrap();
    assert_eq!(r["created"], 2);
    assert!(s.execute("object.array", &json!({"kind": "spiral", "ids": [h]})).is_err());
}

#[test]
fn arrayrect_edits_the_array_in_a_loop_until_exit() {
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 0], "radius": 0.5})).unwrap();
    typed(&mut s, &["arrayrect", "l", ""]);
    let p = prompt(&s);
    assert!(p.contains("Select grip to edit array or [ASsociative/Base point/COUnt/Spacing/COLumns/Rows/Levels/eXit] <eXit>"), "{p}");
    // Nothing is created before eXit.
    assert_eq!(circle_centers(&s).len(), 1);
    typed(&mut s, &["cou", "2", "3", "s", "10", "20"]);
    // Unavailable options report and return to the loop without taking the next input.
    typed(&mut s, &["as", "l", "cou", "2", "3"]);
    assert!(prompt(&s).contains("Select grip to edit array"), "{}", prompt(&s));
    typed(&mut s, &["x"]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    let c = circle_centers(&s);
    assert_eq!(c.len(), 6, "{c:?}");
    for (x, y) in [(10.0, 0.0), (0.0, 20.0), (10.0, 40.0)] {
        assert!(has(&c, x, y), "{c:?}");
    }

    // COLumns with a Total distance, Rows with spacing and elevation.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 0], "radius": 0.5})).unwrap();
    typed(&mut s, &["arrayrect", "l", "", "col", "3", "t", "20", "r", "2", "5", "0", "x"]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    let c = circle_centers(&s);
    assert_eq!(c.len(), 6, "{c:?}");
    assert!(has(&c, 20.0, 0.0) && has(&c, 10.0, 5.0), "{c:?}");

    // Invalid counts re-prompt.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 0], "radius": 0.5})).unwrap();
    typed(&mut s, &["arrayrect", "l", "", "cou", "0"]);
    assert!(prompt(&s).contains("number of columns"), "{}", prompt(&s));
    typed(&mut s, &["2", "1", "x"]);
    assert_eq!(circle_centers(&s).len(), 2);

    // The JSON form is unchanged.
    let mut s = Session::new();
    let r = s.execute("circle.add", &json!({"center": [0, 0], "radius": 0.5})).unwrap();
    let r = s.execute("object.arrayRectangular", &json!({"ids": [r["id"]], "rows": 2, "cols": 3, "rowSpacing": 4, "colSpacing": 2})).unwrap();
    assert_eq!(r["created"], 5);
    assert!(has(&circle_centers(&s), 4.0, 4.0));
}

#[test]
fn arraypolar_asks_for_the_center_then_edits_items_and_angles() {
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [10, 0], "radius": 1})).unwrap();
    typed(&mut s, &["arraypolar", "l", ""]);
    assert!(prompt(&s).contains("Specify center point of array or [Base point/Axis of rotation]"), "{}", prompt(&s));
    typed(&mut s, &["0,0"]);
    let p = prompt(&s);
    assert!(
        p.contains("Select grip to edit array or [ASsociative/Base point/Items/Angle between/Fill angle/ROWs/Levels/ROTate items/eXit] <eXit>"),
        "{p}"
    );
    typed(&mut s, &["i", "4", "x"]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    // X ended ARRAYPOLAR; it did not start EXPLODE.
    assert!(!s.log.iter().any(|l| l.contains("EXPLODE")));
    let c = circle_centers(&s);
    assert_eq!(c.len(), 4);
    assert!(has(&c, 0.0, 10.0) && has(&c, -10.0, 0.0) && has(&c, 0.0, -10.0));

    // Angle between with 4 items: 30° apart, filling 90°.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [10, 0], "radius": 1})).unwrap();
    s.script("ARRAYPOLAR L\n\n0,0 I 4 A 30 X\n").unwrap();
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    let c = circle_centers(&s);
    assert_eq!(c.len(), 4);
    assert!(has(&c, 0.0, 10.0) && !has(&c, -10.0, 0.0), "{c:?}");

    // Fill angle 180 with 3 items, items not rotated: the copies only move.
    let mut s = Session::new();
    s.execute("line.add", &json!({"points": [[10, 0], [12, 0]]})).unwrap();
    typed(&mut s, &["arraypolar", "l", "", "0,0", "i", "3", "f", "180", "rot", "n", "x"]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    let lines: Vec<(Vec2, Vec2)> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((l.a.xy(), l.b.xy())),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 3);
    // The middle copy: the line's centre (11,0) moved to (0,11), still horizontal.
    assert!(lines.iter().any(|(a, b)| a.near(Vec2::new(-1.0, 11.0), 1e-6) && b.near(Vec2::new(1.0, 11.0), 1e-6)), "{lines:?}");
}

#[test]
fn arrays_over_maxarray_are_refused_not_shrunk() {
    // JSON: a million × a million rows/cols (or items) is refused up front, nothing is created.
    let mut s = Session::new();
    let c = s.execute("circle.add", &json!({"center": [0, 0], "radius": 1})).unwrap();
    let h = c["id"].clone();
    let before = s.doc().unwrap().model.iter().count();
    let e = s.execute("object.arrayRectangular", &json!({"ids": [h], "rows": 1_000_000, "cols": 1_000_000})).unwrap_err();
    assert!(e.to_string().contains("MAXARRAY"), "{e}");
    assert!(s.execute("object.arrayPolar", &json!({"ids": [h], "center": [5, 5], "count": 200_000})).unwrap_err().to_string().contains("MAXARRAY"));
    let path = s.execute("line.add", &json!({"points": [[0, 5], [100, 5]]})).unwrap()["ids"][0].clone();
    let e = s.execute("object.arrayPath", &json!({"ids": [h], "path": path, "spacing": 1e-6})).unwrap_err();
    assert!(e.to_string().contains("MAXARRAY"), "{e}");
    assert_eq!(s.doc().unwrap().model.iter().count(), before + 1);

    // The limit counts every selected object, and MAXARRAY is a settable system variable.
    s.execute("variable.set", &json!({"name": "MAXARRAY", "value": 100})).unwrap();
    let h2 = s.execute("circle.add", &json!({"center": [3, 0], "radius": 1})).unwrap()["id"].clone();
    assert!(s.execute("object.arrayRectangular", &json!({"ids": [h, h2], "rows": 10, "cols": 6})).is_err());
    assert_eq!(s.execute("object.arrayRectangular", &json!({"ids": [h, h2], "rows": 10, "cols": 5})).unwrap()["created"], 98);

    // Interactive: a count over the limit is rejected at its prompt and the loop keeps going.
    let mut s = Session::new();
    s.execute("circle.add", &json!({"center": [0, 0], "radius": 1})).unwrap();
    typed(&mut s, &["arrayrect", "l", "", "cou", "1000", "1000"]);
    assert!(s.log.iter().any(|l| l.contains("MAXARRAY")), "{:?}", s.log);
    assert!(prompt(&s).contains("rows"), "{}", prompt(&s));
    typed(&mut s, &["2", ""]);
    assert!(s.current_prompt().is_none(), "{}", prompt(&s));
    assert_eq!(circle_centers(&s).len(), 2000);
}

#[test]
fn path_array_spacing_visits_the_first_corner_only_once() {
    let mut s = Session::new();
    let path = s.execute("polyline.add", &json!({"vertices": [[0,0],[4,0],[4,4],[0,4]], "closed": true})).unwrap()["id"].clone();
    let dot = s.execute("circle.add", &json!({"center": [0,0], "radius": 0.25})).unwrap()["id"].clone();
    let params = json!({"ids": [dot], "path": path, "spacing": 4, "align": false});
    let copies = s.execute("object.arrayPath", &params).unwrap();
    assert_eq!(copies["ids"].as_array().unwrap().len(), 3);
    assert_eq!(circle_centers(&s), [Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(4.0, 4.0), Vec2::new(0.0, 4.0)]);
    s.undo().unwrap();
    assert_eq!(circle_centers(&s), [Vec2::ZERO]);
    s.settings.maxarray = 4;
    s.execute("object.arrayPath", &params).unwrap();
    s.execute("object.move", &json!({"ids": [dot], "delta": [1,1]})).unwrap();
    assert!(!has(&circle_centers(&s), 0.0, 0.0));
}

#[test]
fn path_array_spacing_keeps_distinct_endpoints() {
    // A closed square has perimeter 4 * side. Leave off the last side for an open path.
    for (side, closed, spacing, total) in [(4.0, true, 5.0, 4), (4.0, true, 16.0, 1), (4.0, false, 4.0, 4), (0.07, true, 0.04, 7)] {
        let mut s = Session::new();
        let vertices = [[0.0, 0.0], [side, 0.0], [side, side], [0.0, side]];
        let path = s.execute("polyline.add", &json!({"vertices": vertices, "closed": closed})).unwrap()["id"].clone();
        let dot = s.execute("circle.add", &json!({"center": [0,0], "radius": 0.01})).unwrap()["id"].clone();
        s.execute("object.array", &json!({"kind":"path", "ids": [dot], "path": path, "spacing": spacing})).unwrap();
        let centers = circle_centers(&s);
        assert_eq!(centers.len(), total, "{centers:?}");
        assert!(!has(&centers[1..], 0.0, 0.0));
    }
}
