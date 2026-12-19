//! `template.instantiate` (`KitTemplates 1.0`, the kits' engine row of section 12) on the CAD kit,
//! as a host calls it: kition-headless's conformance check (`template_ready`) with sample drawings.
//! A `.kcad` embeds its KDM state, so a new drawing made from one is a fork under a new internal id
//! with no history (TI1, `CadDocument::fork_file`), its comment threads left out by default and
//! kept on request (TI4); a `.dxf` has no place for Kition data (document data D2), so a new
//! drawing made from one is the template's bytes, with no Kition id; a file of another format and
//! a package of another kit's document are refused, and an existing target is never replaced (TI6).
//! The engine's own `fork_file` and `instantiate_format`, the editor's steps, are checked on the
//! same samples (`check_with_page`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;

use kition_cad::CadFiles;
use kition_cad_kit::CadDocument;
use kition_headless::template_ready::{self, Page, Template, TemplateProbe};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");

/// The comments a drawing holds: `Comment` objects in a `.kcad`'s embedded KDM state (a `.dxf`
/// holds none).
struct Probe;

impl TemplateProbe for Probe {
    fn comments(&self, file: &[u8], _format: &str) -> Result<usize, String> {
        template_ready::kdm_comments(&CadFiles, file)
    }
}

/// A title block: two rules, saved in `name`'s format (`.kcad` or `.dxf`).
fn title_block(name: &str) -> Vec<u8> {
    let mut doc = CadDocument::create(name, 420, 297).unwrap();
    doc.execute("line.add", json!({ "points": [[0, 0], [180, 0]] })).unwrap();
    doc.execute("line.add", json!({ "points": [[0, 20], [180, 20]] })).unwrap();
    doc.save(Some(name)).unwrap()
}

/// A plan with a wall that carries one comment.
fn reviewed() -> Vec<u8> {
    let mut doc = CadDocument::create("Review.kcad", 420, 297).unwrap();
    let wall = doc.execute("line.add", json!({ "points": [[0, 0], [100, 0]] })).unwrap()["ids"][0].clone();
    doc.execute("comment.add", json!({ "anchor": { "ids": [wall] }, "body": "Set the wall's length for the site." })).unwrap();
    doc.save(Some("Review.kcad")).unwrap()
}

#[test]
fn drawings_instantiate_as_templates_by_the_rules() {
    let templates = [
        Template::new("title-block.kcad", title_block("title-block.kcad")),
        Template::new("review.kcad", reviewed()).comments(1),
        Template::new("title-block.dxf", title_block("title-block.dxf")),
    ];
    let kit = || {
        let info = KitInfo::from_manifest(MANIFEST, &[], kition_cad_kit::EDITOR_STATE).unwrap();
        Headless::<CadDocument>::with_kdm_state_port(info).with_file_identity(FileIdentity::Embedded(Arc::new(CadFiles)))
    };
    if let Err(failures) = template_ready::check_with_page(MANIFEST, &templates, &Probe, Page::of::<CadDocument>(), kit) {
        panic!("template.instantiate breaks the rules:\n{}", failures.join("\n"));
    }
}
