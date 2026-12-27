//! The seven comment commands as an agent runs them, in every kit alike (KitCommon CM-C2a), through
//! kition-sdk's shared contract (`kition_headless::comments_ready`) against the backend `kition-cad`
//! serves: a thread on an entity of model space, moved to another, and `orphaned` once its entity is
//! gone (case `cad.review.comments/agent`). A `.kcad` keeps its threads; a `.dxf` has none, and they
//! are kept beside it.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use kition_cad_kit::CadDocument;
use kition_headless::comments_ready::{self, CommentPlace, CommentPlaces, Comments, Orphan, Selection};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use kition_kit::comments::CommentMembers;
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

/// Two lines of model space, by the handles they have in both files.
const LINE: &str = "100";
const OTHER: &str = "101";

fn kit() -> Headless<CadDocument> {
    let info = KitInfo::from_manifest(MANIFEST, &[], kition_cad_kit::EDITOR_STATE).unwrap();
    Headless::<CadDocument>::with_kdm_state_port(info)
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(Arc::new(kition_cad::CadFiles)))
}

/// A comment on the entity `handle`: an agent names it by its typed id, the editor by its handle, and
/// the drawing adds the space it is in.
fn on(handle: &str, label: &str) -> CommentPlace {
    let id = format!("entity:{handle}");
    CommentPlace {
        listed: json!({ "ids": [id], "page": "layout:model", "label": label }),
        editor: Some(json!({ "ids": [handle], "label": label })),
        ..CommentPlace::new(json!({ "ids": [id], "label": label }))
    }
}

fn places() -> CommentPlaces {
    CommentPlaces {
        anchor: on(LINE, "The edge"),
        elsewhere: on(OTHER, "The other edge"),
        orphan: Orphan::After(vec![("edit.delete".to_owned(), json!({ "ids": [format!("entity:{LINE}")] }))]),
    }
}

/// Selects the entities an anchor is on as the person does.
fn select(doc: &mut CadDocument, anchor: &Value) -> Result<(), String> {
    doc.execute("select.set", json!({ "ids": anchor["ids"] })).map(|_| ())
}

fn check(file: &'static str) {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    kition_cad_kit::agent_face::serve_agents();
    let comments = Comments {
        file,
        places: |_| Ok(places()),
        select: Selection::By(select),
        role: |doc: &mut CadDocument, role| doc.set_comment_role(role),
        // A comment is one transaction beside the drawing, never a step of anyone's undo.
        undoes: false,
    };
    if let Err(failures) = comments_ready::check(MANIFEST, repo, kit, comments) {
        panic!("{failures:#?}");
    }
}

#[test]
fn an_agents_comments_are_as_in_every_kit() {
    check("basic.kcad");
}

#[test]
fn an_agents_comments_on_a_dxf_are_as_in_every_kit() {
    check("basic.dxf");
}
