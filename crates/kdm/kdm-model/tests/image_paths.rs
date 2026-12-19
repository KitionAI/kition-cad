//! A raster image's file in the KDM state (and so in a `.kcad`): only a path relative to the
//! workspace. An absolute path, often another computer's, stays only in the exchange file it was
//! read from: the engine's drawing keeps it, so saving that DXF writes it back, while the KDM state
//! and every peer and `.kcad` get none (owner, 2026-12-03, kit-data/cad.md K5).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kdm_model::{CadSession, workspace_path};
use kition_cad_doc::{Drawing, EntityKind, Image, Space};

fn with_images(paths: &[&str]) -> Drawing {
    let mut d = Drawing::new_metric();
    for path in paths {
        d.add(&Space::Model, Default::default(), EntityKind::Image(Image { path: (*path).to_owned(), ..Image::default() })).unwrap();
    }
    d
}

fn paths(d: &Drawing) -> Vec<String> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Image(i) => Some(i.path.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn only_workspace_paths_are_kept() {
    assert_eq!(workspace_path("images/logo.png").as_deref(), Some("images/logo.png"));
    assert_eq!(workspace_path("./images\\logo.png").as_deref(), Some("images/logo.png"));
    for absolute in [
        "/home/someone/logo.png",
        "C:\\Projects\\logo.png",
        "c:/x.png",
        "\\\\server\\share\\x.png",
        "https://example.com/x.png",
        "file:///x.png",
        "../outside.png",
        "",
        "   ",
    ] {
        assert_eq!(workspace_path(absolute), None, "{absolute:?}");
    }
}

#[test]
fn the_kdm_state_keeps_workspace_paths_and_drops_absolute_ones() {
    let d = with_images(&["images/logo.png", "C:\\Projects\\plan\\photo.jpg", "/Users/someone/site.png"]);
    let session = CadSession::create(&d).unwrap();
    assert_eq!(paths(session.drawing()), paths(&d), "the engine's drawing keeps the paths it was read with");
    assert!(session.holds(&d).unwrap(), "the KDM state holds the drawing as it keeps it");

    // A peer (or a .kcad, the KDM state's content) reads the KDM state: only the workspace path.
    let peer = CadSession::open_snapshot(&session.snapshot().unwrap()).unwrap();
    assert_eq!(paths(peer.drawing()), ["images/logo.png", "", ""]);

    // The exchange file written from the engine's drawing keeps the absolute paths as read.
    let dxf = kition_cad_io::read(&kition_cad_io::write(&d, "plan.dxf").unwrap(), "plan.dxf").unwrap();
    assert_eq!(paths(&dxf), paths(&d));
}
