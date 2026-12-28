//! regressions/issue-dxf-exact-current-color: the exact colour set for new objects is there again
//! when the DXF is opened again. `$CECOLOR` has a place for a colour number alone, so the file had the
//! nearest one, and the next line was drawn in that.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_color::{Color, Rgb, nearest_aci};
use kition_cad_engine::Session;
use kition_cad_engine::cmd::file::{IoHooks, set_io};
use serde_json::json;

const SET: Rgb = Rgb(0x33, 0x66, 0x99);

/// A drawing whose new objects are `color`, saved as a DXF.
fn saved(color: serde_json::Value) -> String {
    let mut s = Session::new();
    s.execute("property.color", &json!({ "color": color })).unwrap();
    kition_cad_io::write_dxf(s.doc().unwrap())
}

/// The colour of a line drawn after `dxf` is opened.
fn drawn_after_opening(dxf: &str, name: &str) -> Color {
    set_io(IoHooks {
        read: |bytes, name| kition_cad_io::read_file(bytes, name).map_err(|e| e.to_string()),
        write: |d, name| kition_cad_io::write(d, name).map_err(|e| e.to_string()),
    });
    let dir = std::env::temp_dir().join(format!("kition-cad-current-color-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plan.dxf");
    std::fs::write(&path, dxf).unwrap();
    let mut s = Session::empty();
    s.execute("file.open", &json!({ "path": path.to_string_lossy() })).unwrap();
    s.execute("line.add", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    s.doc().unwrap().model.iter().next().unwrap().common.color
}

#[test]
fn the_exact_color_for_new_objects_outlives_a_save() {
    let dxf = saved(json!({ "rgb": "#336699" }));
    // Other programs draw in the nearest number, as the format has it.
    assert!(dxf.contains(&format!("$CECOLOR\r\n 62\r\n{}\r\n", nearest_aci(SET))));
    assert_eq!(drawn_after_opening(&dxf, "exact"), Color::True(SET));
}

#[test]
fn a_color_number_is_saved_as_a_number_alone() {
    let dxf = saved(json!({ "index": 3 }));
    assert!(!dxf.contains("KITION_CAD_CURRENTCOLOR"));
    assert_eq!(drawn_after_opening(&dxf, "number"), Color::Index(3));
}

/// Another program that sets the colour for new objects writes `$CECOLOR` and may keep a record it does
/// not know: what it set is the colour.
#[test]
fn a_color_another_program_set_since_is_the_color() {
    let dxf = saved(json!({ "rgb": "#336699" }));
    let variable = |number: u8| format!("$CECOLOR\r\n 62\r\n{number}\r\n");
    let edited = dxf.replace(&variable(nearest_aci(SET)), &variable(1));
    assert_ne!(edited, dxf);
    assert_eq!(drawn_after_opening(&edited, "since"), Color::Index(1));
}
