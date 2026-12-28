//! ZOOM inside a layout viewport (MSPACE) works on that viewport: Extents and
//! Window fit the viewport, nX keeps its centre, nXP sets its scale.

use kition_cad_doc::{EntityKind, Viewport};
use kition_cad_engine::Session;
use serde_json::json;

fn viewport(s: &Session, h: &str) -> Viewport {
    let d = s.doc().unwrap();
    let e = d.layout("Layout1").unwrap().entities.iter().find(|e| e.handle.hex() == h).unwrap();
    match &e.kind {
        EntityKind::Viewport(v) => v.clone(),
        _ => panic!("not a viewport"),
    }
}

/// A 1000 × 500 model and a 100 × 80 viewport on Layout1, entered with MSPACE.
fn session() -> (Session, String) {
    let mut s = Session::new();
    s.new_drawing(true);
    s.viewport_px = (1600.0, 900.0);
    s.execute("line.add", &json!({"points": [[0, 0], [1000, 0]]})).unwrap();
    s.execute("line.add", &json!({"points": [[0, 0], [0, 500]]})).unwrap();
    s.execute("layout.set", &json!({"name": "Layout1"})).unwrap();
    let r = s.execute("viewport.add", &json!({"p1": [20, 20], "p2": [120, 100]})).unwrap();
    let h = r["viewports"][0].as_str().unwrap().to_string();
    s.execute("viewport.set", &json!({"id": h, "scale": 1, "center": [0, 0]})).unwrap();
    s.execute("viewport.modelSpace", &json!({"id": h})).unwrap();
    (s, h)
}

#[test]
fn zoom_inside_a_viewport_acts_on_the_viewport() {
    let (mut s, h) = session();
    let paper = s.state().unwrap().paper_view();

    // Extents fit the viewport (aspect 1.25): 1000 wide needs a view height of 800.
    s.cmdline("zoom e").unwrap();
    let v = viewport(&s, &h);
    assert!(v.view_center.near(kition_cad_geom::Vec2::new(500.0, 250.0), 1e-6), "{:?}", v.view_center);
    assert!(v.view_height >= 800.0 && v.view_height < 900.0, "{}", v.view_height);

    // nX zooms about the viewport centre.
    s.cmdline("zoom 2x").unwrap();
    let v2 = viewport(&s, &h);
    assert!(v2.view_center.near(v.view_center, 1e-6), "{:?}", v2.view_center);
    assert!((v2.view_height - v.view_height / 2.0).abs() < 1e-9);

    // nXP sets the scale (paper units per model unit), whatever the zoom before.
    for (t, scale) in [("zoom 0.1xp", 0.1), ("zoom 1/50xp", 0.02), ("zoom 1/50xp", 0.02)] {
        s.cmdline(t).unwrap();
        let v = viewport(&s, &h);
        assert!((v.height / v.view_height - scale).abs() < 1e-12, "{t}: {}", v.height / v.view_height);
        assert!(v.view_center.near(kition_cad_geom::Vec2::new(500.0, 250.0), 1e-6), "{t}: {:?}", v.view_center);
    }

    // A window fills the viewport: 200 × 100 at aspect 1.25 → height 160.
    s.cmdline("zoom w 400,200 600,300").unwrap();
    let v = viewport(&s, &h);
    assert!(v.view_center.near(kition_cad_geom::Vec2::new(500.0, 250.0), 1e-6), "{:?}", v.view_center);
    assert!((v.view_height - 160.0).abs() < 1e-9, "{}", v.view_height);

    // The JSON form agrees, and the sheet itself never moves.
    s.execute("view.zoomRealtime", &json!({"mode": "scale", "factor": 0.25, "xp": true})).unwrap();
    assert!((viewport(&s, &h).view_height - 320.0).abs() < 1e-9);
    assert_eq!(s.state().unwrap().paper_view(), paper);
}

#[test]
fn a_typed_zoom_during_trim() {
    let (mut s, h) = session();
    s.execute("line.add", &json!({"points":[[500,-100],[500,100]]})).unwrap();
    s.cmdline("zoom e").unwrap();
    let before = viewport(&s, &h);
    let model = s.doc().unwrap().model.iter().cloned().collect::<Vec<_>>();
    s.cmdline("trim 700,0").unwrap();
    assert_ne!(s.doc().unwrap().model.iter().cloned().collect::<Vec<_>>(), model);
    let prompt = s.prompt_text();
    s.cmdline("'zoom 2x").unwrap();
    let zoomed = viewport(&s, &h);
    assert!((zoomed.view_height - before.view_height / 2.0).abs() < 1e-9);
    assert_eq!(s.prompt_text(), prompt);
    s.cmdline("u").unwrap();
    assert_eq!(s.doc().unwrap().model.iter().cloned().collect::<Vec<_>>(), model);
    assert_eq!(viewport(&s, &h), zoomed);
    s.cancel();
    assert!(s.kdm().unwrap().holds(s.doc().unwrap()).unwrap());
}

#[test]
fn zoom_in_a_locked_viewport_or_on_the_model_tab_is_unchanged() {
    // A locked viewport keeps its view: ZOOM moves the sheet instead.
    let (mut s, h) = session();
    s.execute("viewport.set", &json!({"id": h, "locked": true})).unwrap();
    let before = viewport(&s, &h);
    let paper = s.state().unwrap().paper_view();
    s.cmdline("zoom e").unwrap();
    s.cmdline("zoom 0.1xp").unwrap();
    assert_eq!(viewport(&s, &h), before);
    assert_ne!(s.state().unwrap().paper_view(), paper);

    // The Model tab still fits the drawing window; nXP there acts like nX.
    let mut s = Session::new();
    s.new_drawing(true);
    s.viewport_px = (1600.0, 900.0);
    s.execute("line.add", &json!({"points": [[0, 0], [1000, 0]]})).unwrap();
    s.cmdline("zoom e").unwrap();
    let v = s.state().unwrap().view();
    assert!((v.height - 1000.0 / (1600.0 / 900.0) * 1.05).abs() < 1e-6, "{}", v.height);
    s.cmdline("zoom 2xp").unwrap();
    assert!((s.state().unwrap().view().height - v.height / 2.0).abs() < 1e-9);
}

/// ZOOM and the mouse wheel change the viewport, which is an object of the drawing, also in the
/// middle of a command. The command's Undo option takes back what the command did and not the view:
/// the person looks at the place they zoomed in on.
#[test]
fn a_zoom_in_the_middle_of_a_command_stays_when_its_step_is_undone() {
    let command: fn(&mut Session) = |s| {
        s.execute("view.zoomIn", &json!({})).unwrap();
    };
    let wheel: fn(&mut Session) = |s| {
        let state = s.state_mut().unwrap();
        let view = state.view();
        state.set_view_quiet(kition_cad_engine::View { height: view.height / 2.0, ..view });
        s.sync_kdm();
    };
    for (how, zoom) in [("a command", command), ("the wheel", wheel)] {
        for typed in ["trim 700,0", "offset 20 700,0 700,50", "fillet R 10 M 700,0 0,300"] {
            let what = format!("{typed}, zoomed by {how}");
            let (mut s, h) = session();
            s.execute("line.add", &json!({ "points": [[500, -100], [500, 100]] })).unwrap();
            s.cmdline("zoom e").unwrap();
            let drawn = kdm_model::canonical(s.doc().unwrap());
            let objects = |s: &Session| s.doc().unwrap().model.iter().map(|e| (**e).clone()).collect::<Vec<_>>();
            let (model, was) = (objects(&s), viewport(&s, &h));
            s.cmdline(typed).unwrap();
            assert_ne!(objects(&s), model, "{what}: {:?}", s.log);
            zoom(&mut s);
            let zoomed = viewport(&s, &h);
            assert!((zoomed.view_height - was.view_height / 2.0).abs() < 1e-9, "{what}: {zoomed:?}");
            s.cmdline("u").unwrap();
            assert_eq!(objects(&s), model, "{what}: the step is taken back, {:?}", s.log);
            assert_eq!(viewport(&s, &h), zoomed, "{what}: and the view stays");
            s.cancel();
            assert!(s.running.is_none(), "{what}: {}", s.prompt_text());
            let held = kdm_model::read_document(s.kdm().unwrap().kdm_state()).unwrap().0;
            assert_eq!(kdm_model::canonical(s.doc().unwrap()), kdm_model::canonical(&held), "{what}");
            assert_ne!(kdm_model::canonical(&held), drawn, "{what}: the view is in the drawing");
        }
    }
}
