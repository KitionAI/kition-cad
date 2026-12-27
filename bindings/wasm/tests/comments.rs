//! Comment threads on a drawing (feature cad.review.comments, kition-sdk's comment commands with
//! the drawing's anchor, `kdm_model::comments`; `thread:…` and `comment:…` ids): threads on
//! entities (by handle or object id) or at a point of a space; replies, edits by their author only,
//! resolving, moving and deleting; where each shows (`space`, `at`), following its entity, and
//! orphaned when the entity is gone. Comments are not part of undo (owner, 2026-12-03): Undo after
//! a comment takes back the drawing change before it and leaves the comment, and Undo never takes
//! a comment back. A `.kcad` keeps the threads; a DXF has none; a peer gets them with the changes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kdm_model::CadSession;
use kdm_model::file::{open_file, save_file};
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kit::comments::CommentMembers;
use kition_kit::kdm::Origin;
use kition_kit::kdm::asset::sha256_hex;
use kition_kit::kdm::comments_part::{CommentsRole, KitionComments};
use serde_json::{Value, json};

fn run(doc: &mut CadDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn threads(doc: &mut CadDocument) -> Vec<Value> {
    run(doc, "comment.list", json!({}))["threads"].as_array().unwrap().clone()
}

fn entities(doc: &mut CadDocument) -> u64 {
    doc.inspect().unwrap()["entities"].as_u64().unwrap_or(0)
}

fn line(doc: &mut CadDocument, from: [f64; 2], to: [f64; 2]) -> String {
    run(doc, "line.add", json!({ "points": [from, to] }))["ids"][0].as_str().unwrap().to_owned()
}

#[test]
fn threads_on_entities_and_points_are_written_listed_and_followed() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    let added =
        run(&mut doc, "comment.add", json!({ "anchor": { "ids": [wall], "label": "Wall" }, "body": "Too thin?", "author": "ann", "name": "Ann" }));
    let thread = added["id"].as_str().unwrap().to_owned();
    let listed = threads(&mut doc);
    let first = listed[0]["comments"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["space"], "Model");
    assert_eq!(listed[0]["at"], json!([100.0, 0.0]), "on an entity without a point: its extents' upper-right corner");
    assert_eq!(listed[0]["comments"][0]["name"], "Ann");
    let stored = listed[0]["anchor"]["ids"][0].as_str().unwrap().to_owned();
    assert_ne!(stored, wall, "the anchor keeps the entity's object id, not its handle");

    // A reply, an edit by the author, none by someone else.
    run(&mut doc, "comment.reply", json!({ "id": thread, "body": "No, 200 is fine.", "author": "bob" }));
    run(&mut doc, "comment.edit", json!({ "id": first, "body": "Too thin at 100?", "author": "ann" }));
    let agent = doc.execute_as("comment.edit", json!({ "id": first, "body": "x" }), &Origin::agent("helper")).unwrap_err();
    assert!(agent.contains("only its author"), "{agent}");
    let listed = threads(&mut doc);
    assert_eq!(listed[0]["comments"].as_array().unwrap().len(), 2);
    assert_eq!(listed[0]["comments"][0]["body"], "Too thin at 100?");

    // The pin follows its entity.
    run(&mut doc, "object.move", json!({ "ids": [wall], "from": [0, 0], "to": [10, 5] }));
    assert_eq!(threads(&mut doc)[0]["at"], json!([110.0, 5.0]));

    // A point in a space, a move there, resolving, and the entity's deletion orphaning a thread.
    let at_point = run(&mut doc, "comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 50, "y": 50 } }, "body": "A door here" }));
    let point_thread = at_point["id"].as_str().unwrap().to_owned();
    run(&mut doc, "comment.move", json!({ "id": point_thread, "anchor": { "page": "model", "point": { "x": 60, "y": 40 } } }));
    run(&mut doc, "comment.resolve", json!({ "id": point_thread }));
    let listed = threads(&mut doc);
    let point = listed.iter().find(|t| t["id"] == point_thread).unwrap();
    assert_eq!((point["at"].clone(), point["resolved"].clone()), (json!([60.0, 40.0]), json!(true)));
    assert_eq!(run(&mut doc, "comment.list", json!({ "resolved": false }))["threads"].as_array().unwrap().len(), 1);
    run(&mut doc, "object.delete", json!({ "ids": [wall] }));
    let listed = threads(&mut doc);
    assert_eq!(listed.iter().find(|t| t["id"] == thread).unwrap()["orphaned"], true);

    // Deleting a comment, then the whole thread.
    run(&mut doc, "comment.delete", json!({ "id": first }));
    assert_eq!(threads(&mut doc).iter().find(|t| t["id"] == thread).unwrap()["comments"].as_array().unwrap().len(), 1);
    run(&mut doc, "comment.delete", json!({ "id": point_thread }));
    assert_eq!(threads(&mut doc).len(), 1);

    // Refused: an anchor in two places, no place, an unknown thread, an empty body.
    let other = line(&mut doc, [0.0, 10.0], [5.0, 10.0]);
    for (params, says) in [
        (json!({ "anchor": {}, "body": "x" }), "no entity and no space"),
        (json!({ "anchor": { "page": "Model" }, "body": "x" }), "point"),
        (json!({ "anchor": { "ids": [other], "page": "Layout1" }, "body": "x" }), "not the space"),
        (json!({ "anchor": { "ids": [other] }, "body": "  " }), "empty"),
    ] {
        let error = doc.execute("comment.add", params.clone()).unwrap_err();
        assert!(error.contains(says), "{params}: {error}");
    }
    assert!(doc.execute("comment.reply", json!({ "id": "thread:nothing", "body": "x" })).unwrap_err().starts_with("not-found"));
}

#[test]
fn a_thread_on_words_of_a_text_carries_them_as_its_quote() {
    // comments-by-hand-1216, H1: the person selected words of a text typed in place; the thread is
    // on the text and carries those words, and keeps them as the text moves and is saved.
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let text = run(&mut doc, "text.add", json!({ "at": [10, 80], "height": 5, "text": "Living room" }))["id"].as_str().unwrap().to_owned();
    let thread = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [text], "quote": "room", "label": "Text" }, "body": "Or lounge?" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let listed = threads(&mut doc);
    assert_eq!(listed[0]["anchor"]["quote"], "room");
    assert_eq!(listed[0]["anchor"]["label"], "Text");
    run(&mut doc, "object.move", json!({ "ids": [text], "from": [0, 0], "to": [5, 0] }));
    assert_eq!(threads(&mut doc)[0]["anchor"]["quote"], "room");
    let saved = doc.save(Some("Plan.kcad")).unwrap();
    let mut reopened = CadDocument::open("Plan.kcad", &saved).unwrap();
    assert_eq!(threads(&mut reopened)[0]["anchor"]["quote"], "room");
    // Moved to other entities, a thread takes the quote it is given (none: none).
    run(&mut doc, "comment.move", json!({ "id": thread, "anchor": { "ids": [text] } }));
    assert_eq!(threads(&mut doc)[0]["anchor"].get("quote"), None);
    // A quote is words of an entity's text: not at a point of a space, a string, not too long.
    for (anchor, says) in [
        // At a point the kit refuses it: since kition-sdk 0.2.11 an anchor that names its place by a
        // member of its own (a page's point) beside a `quote` is the kit's own, and its check reads it.
        (json!({ "page": "Model", "point": { "x": 0, "y": 0 }, "quote": "room" }), "it needs `anchor.ids`"),
        (json!({ "ids": [text], "quote": 7 }), "must be a string"),
        (json!({ "ids": [text], "quote": "x".repeat(2001) }), "longer than"),
    ] {
        let error = doc.execute("comment.add", json!({ "anchor": anchor, "body": "Here" })).unwrap_err();
        assert!(error.contains(says), "{anchor}: {error}");
    }
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [text], "quote": "  " }, "body": "Blank" }));
    let blank = threads(&mut doc).into_iter().find(|t| t["comments"][0]["body"] == "Blank").unwrap();
    assert_eq!(blank["anchor"].get("quote"), None);
}

#[test]
fn undo_takes_back_the_drawing_change_never_the_comment() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let first = line(&mut doc, [0.0, 0.0], [10.0, 0.0]);
    line(&mut doc, [0.0, 10.0], [10.0, 10.0]);
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [first] }, "body": "Check this" }));
    assert_eq!(entities(&mut doc), 2);

    // Undo after the comment: the second line goes, the comment stays.
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(entities(&mut doc), 1, "the drawing change before the comment is taken back");
    assert_eq!(threads(&mut doc).len(), 1, "the comment is not undone");
    run(&mut doc, "edit.redo", json!({}));
    assert_eq!(entities(&mut doc), 2);
    assert_eq!(threads(&mut doc).len(), 1);

    // A comment between two drawing steps changes neither; undoing past it leaves it.
    let thread = threads(&mut doc)[0]["id"].clone();
    run(&mut doc, "comment.reply", json!({ "id": thread, "body": "Done" }));
    line(&mut doc, [0.0, 20.0], [10.0, 20.0]);
    run(&mut doc, "edit.undo", json!({}));
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(entities(&mut doc), 1);
    assert_eq!(threads(&mut doc)[0]["comments"].as_array().unwrap().len(), 2, "both comments stay");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(entities(&mut doc), 0);
    assert!(!doc.can_undo(), "nothing left to undo: comments are no undo step");
    assert_eq!(threads(&mut doc).len(), 1);

    // On a drawing with only a comment, Undo has nothing to take back.
    let mut fresh = CadDocument::create("Fresh.kcad", 420, 297).unwrap();
    run(&mut fresh, "comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 0, "y": 0 } }, "body": "Start here" }));
    assert!(!fresh.can_undo());
}

#[test]
fn a_kcad_keeps_the_threads_a_dxf_has_none_and_peers_get_them() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    let saved = doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [wall] }, "body": "Keep me" }));
    assert!(doc.dirty(), "a .kcad has the comment to save");
    let with_comment = doc.save(Some("Plan.kcad")).unwrap();
    assert_ne!(with_comment, saved);
    doc.mark_saved();
    assert!(!doc.dirty());

    let mut reopened = CadDocument::open("Plan.kcad", &with_comment).unwrap();
    let listed = threads(&mut reopened);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["comments"][0]["body"], "Keep me");
    assert_eq!(listed[0]["at"], json!([100.0, 0.0]), "the anchor's entity is the same object");

    // A DXF has no comments.
    let dxf = doc.save(Some("Plan.dxf")).unwrap();
    assert!(!String::from_utf8_lossy(&dxf).contains("Keep me"));
    let mut from_dxf = CadDocument::open("Plan.dxf", &dxf).unwrap();
    assert!(threads(&mut from_dxf).is_empty());

    // A peer opening the KDM state has them.
    let snapshot = doc.snapshot().unwrap();
    let mut peer = CadDocument::open_with_kdm_state("Plan.kcad", &[], &snapshot, &[]).unwrap();
    assert_eq!(threads(&mut peer).len(), 1);
}

const DXF: &[u8] = include_bytes!("../../../conformance/basic.dxf");

fn home_part(listed: &Value) -> KitionComments {
    KitionComments::from_list(CommentsRole::Home, &sha256_hex(DXF), listed).unwrap()
}

#[test]
fn dxf_comment_places_survive_a_fresh_import_and_an_outside_edit() {
    let mut doc = CadDocument::open("Plan.dxf", DXF).unwrap();
    let edge = json!({ "ids": ["100"], "point": { "x": 2, "y": 3 }, "label": "Edge" });
    run(&mut doc, "comment.add", json!({ "anchor": edge, "body": "Check the edge" }));
    run(&mut doc, "comment.add", json!({ "anchor": { "page": "Layout1", "point": { "x": 7, "y": 8 } }, "body": "Title" }));
    assert_eq!(doc.save(Some("Plan.dxf")).unwrap(), DXF);
    let editor = run(&mut doc, "comment.list", json!({}));
    let agent = doc.execute_as("comment.list", json!({}), &Origin::agent("helper")).unwrap();
    let part = home_part(&editor);
    let snapshot = doc.snapshot().unwrap();
    // An older editor stored the KDM object ids alone. They still name the same
    // entities and layouts when the host also gives back the state.
    let mut old = part.clone();
    for thread in &mut old.threads {
        thread.anchor.as_object_mut().unwrap().remove("dxf");
    }
    let mut restored = CadDocument::open_with_kdm_state("Plan.dxf", DXF, &snapshot, &[]).unwrap();
    restored.reconcile_comments(&old).unwrap();
    assert_eq!(run(&mut restored, "comment.list", json!({})), editor);
    let mut without_state = CadDocument::open("Plan.dxf", DXF).unwrap();
    without_state.reconcile_comments(&old).unwrap();
    let unplaced = threads(&mut without_state);
    assert_eq!(unplaced.len(), 2);
    assert!(unplaced.iter().all(|thread| thread["orphaned"] == true));

    // The file alone has fresh object ids. Either host's part must work with it.
    for saved in [&part, &home_part(&agent)] {
        let mut fresh = CadDocument::open("Plan.dxf", DXF).unwrap();
        fresh.reconcile_comments(saved).unwrap();
        assert_eq!(fresh.execute_as("comment.list", json!({}), &Origin::agent("helper")).unwrap(), agent);
        let version = fresh.version().unwrap();
        fresh.reconcile_comments(saved).unwrap();
        assert_eq!(fresh.version().unwrap(), version);
        assert!(!fresh.dirty());
        assert!(!fresh.can_undo());
    }

    let mut other = CadDocument::open("Plan.dxf", DXF).unwrap();
    run(&mut other, "object.move", json!({ "ids": ["100"], "from": [0, 0], "to": [10, 5] }));
    run(&mut other, "layout.rename", json!({ "from": "Layout1", "to": "Sheet" }));
    let changed = other.save(Some("Plan.dxf")).unwrap();
    let mut fresh = CadDocument::open("Plan.dxf", &changed).unwrap();
    fresh.reconcile_comments(&part).unwrap();
    let model = run(&mut fresh, "comment.list", json!({ "space": "Model" }));
    let wall = &model["threads"][0];
    assert_eq!(wall["at"], json!([12.0, 8.0]));
    assert_eq!(wall["anchor"]["page"], "model");
    assert!(kition_kit::kdm::ObjectId::is_minted_form(wall["anchor"]["ids"][0].as_str().unwrap()));
    run(&mut fresh, "comment.move", json!({ "id": wall["id"], "anchor": wall["anchor"] }));
    let paper = run(&mut fresh, "comment.list", json!({ "space": "Sheet" }));
    assert_eq!(paper["threads"][0]["at"], json!([7.0, 8.0]));
    let shown = fresh.execute_as("comment.list", json!({ "space": "layout:Layout1" }), &Origin::agent("helper")).unwrap();
    assert_eq!(shown["threads"][0]["anchor"], json!({ "page": "layout:Layout1", "point": { "x": 7.0, "y": 8.0 } }));
}

#[test]
fn dxf_comment_places_keep_missing_entities_and_follow_the_first_survivor() {
    let mut doc = CadDocument::open("Plan.dxf", DXF).unwrap();
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": ["100"] }, "body": "Check this" }));
    let mut part = home_part(&run(&mut doc, "comment.list", json!({})));
    let mut other = CadDocument::open("Plan.dxf", DXF).unwrap();
    run(&mut other, "object.delete", json!({ "ids": ["100"] }));
    let bytes = other.save(Some("Plan.dxf")).unwrap();
    let mut changed = CadDocument::open("Plan.dxf", &bytes).unwrap();
    changed.reconcile_comments(&part).unwrap();
    let orphan = run(&mut changed, "comment.list", json!({}));
    assert_eq!(orphan["threads"][0]["orphaned"], true);
    assert_eq!(orphan["threads"][0]["anchor"], part.threads[0].anchor);
    // Saving the orphan keeps the reference. The original drawing can place it again.
    let mut fresh = CadDocument::open("Plan.dxf", DXF).unwrap();
    let saved = KitionComments::from_list(CommentsRole::Home, &sha256_hex(&bytes), &orphan).unwrap();
    fresh.reconcile_comments(&saved).unwrap();
    assert_eq!(threads(&mut fresh)[0]["at"], json!([100.0, 0.0]));

    for id in ["100", "entity:100"] {
        let anchor = json!({ "ids": [id], "page": "layout:model", "point": { "x": 2, "y": 3 }, "quote": "Door", "label": "Edge" });
        part.threads[0].anchor = anchor.clone();
        fresh.reconcile_comments(&part).unwrap();
        assert_eq!(threads(&mut fresh)[0]["at"], json!([2.0, 3.0]));

        changed.reconcile_comments(&part).unwrap();
        let gone = &threads(&mut changed)[0];
        assert_eq!(gone["orphaned"], true);
        assert_eq!(gone["anchor"], anchor);
        assert!(gone.get("at").is_none() && gone.get("space").is_none());

        part.threads[0].anchor["ids"] = json!([id, "entity:101"]);
        changed.reconcile_comments(&part).unwrap();
        let kept = &threads(&mut changed)[0];
        assert_eq!(kept["at"], json!([102.0, 3.0]));
        assert_eq!(kept["anchor"]["ids"][0], id);
    }

    part.threads[0].anchor = json!({ "page": "layout:model", "point": { "x": 2, "y": 3 } });
    changed.reconcile_comments(&part).unwrap();
    let point = &threads(&mut changed)[0];
    assert_eq!(point["anchor"]["page"], "model");
    assert_eq!(point["at"], json!([2.0, 3.0]));
}

#[test]
fn comment_navigation_uses_the_listed_anchors_without_writing() -> Result<(), String> {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297)?;
    for x in [1, 2] {
        doc.execute("comment.add", json!({"body":format!("Review {x}"), "anchor":{"page":"Model","point":{"x":x,"y":24}}}))?;
    }
    let commands = doc.commands();
    for id in ["comment.goto", "comment.next", "comment.previous"] {
        assert!(commands.iter().any(|c| c.id == id && !c.mutates && c.enabled), "{id}");
        assert!(!doc.agent_commands().iter().any(|c| c.id == id), "{id} is for the editor");
    }
    let before = doc.execute("comment.list", json!({}))?;
    let first = &before["threads"][0];
    let second = &before["threads"][1];
    assert_ne!(first["id"], second["id"]);
    let visit = doc.execute("comment.goto", json!({"id":first["id"]}))?;
    assert_eq!(visit, json!({"id":first["id"],"anchor":first["anchor"]}));
    assert_eq!(doc.execute("comment.previous", json!({"id":first["id"]}))?["anchor"], second["anchor"]);
    assert_eq!(doc.execute("comment.next", json!({"id":second["id"]}))?["id"], first["id"]);
    assert!(doc.execute("comment.goto", json!({"id":"missing"})).is_err());
    assert_eq!(doc.execute("comment.list", json!({}))?, before);
    Ok(())
}

fn bodies(doc: &mut CadDocument) -> Vec<String> {
    let mut all: Vec<String> = threads(doc).iter().map(|t| t["comments"][0]["body"].as_str().unwrap().to_owned()).collect();
    all.sort();
    all
}

/// regressions/issue-changed-kcad-brings-its-comments: a `.kcad` holds its comments, so when the
/// file changed since the host stored its KDM state (saved by another copy with other comments), the
/// file's threads replace the KDM state's; while the file is unchanged, the KDM state's stay, a
/// commenter's (which lives in the KDM state alone) among them. A DXF has no comments: the
/// KDM state's always stay.
#[test]
fn a_changed_kcad_brings_its_own_comments_and_an_unchanged_one_keeps_the_kdm_states() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [wall] }, "body": "In the file" }));
    let saved = doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();
    // A commenter's thread: written to the KDM state the host stores, never to the file.
    run(&mut doc, "comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 50, "y": 50 } }, "body": "From the commenter" }));
    let stored = doc.snapshot().unwrap();

    // The file is the one the KDM state was stored with: the commenter's thread stays.
    let mut same = CadDocument::open_with_kdm_state_keeping("Plan.kcad", &saved, &stored, &[], true).unwrap();
    assert_eq!(bodies(&mut same), ["From the commenter", "In the file"]);

    // Another copy changed the file's comments and saved it.
    let mut other = CadDocument::open("Plan.kcad", &saved).unwrap();
    let first = threads(&mut other)[0]["id"].as_str().unwrap().to_owned();
    run(&mut other, "comment.delete", json!({ "id": first }));
    run(&mut other, "comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 10, "y": 10 } }, "body": "Saved elsewhere" }));
    let changed = other.save(Some("Plan.kcad")).unwrap();
    for mut reopened in [
        CadDocument::open_with_kdm_state_keeping("Plan.kcad", &changed, &stored, &[], false).unwrap(),
        CadDocument::open_with_kdm_state("Plan.kcad", &changed, &stored, &[]).unwrap(),
    ] {
        assert_eq!(bodies(&mut reopened), ["Saved elsewhere"], "the changed file's comments win");
        assert_eq!(entities(&mut reopened), 1);
    }

    // One that also brings an entity: its thread is on that entity here.
    let door = line(&mut other, [0.0, 50.0], [10.0, 50.0]);
    run(&mut other, "comment.add", json!({ "anchor": { "ids": [door] }, "body": "A door" }));
    let changed = other.save(Some("Plan.kcad")).unwrap();
    let mut reopened = CadDocument::open_with_kdm_state("Plan.kcad", &changed, &stored, &[]).unwrap();
    assert_eq!(bodies(&mut reopened), ["A door", "Saved elsewhere"]);
    let on_door = threads(&mut reopened).into_iter().find(|thread| thread["comments"][0]["body"] == "A door").unwrap();
    assert_eq!(on_door["orphaned"], Value::Null, "{on_door}");
    assert_eq!(on_door["at"], json!([10.0, 50.0]));

    // A DXF has no place for comments: the KDM state's stay, changed file or not.
    let dxf = doc.save(Some("Plan.dxf")).unwrap();
    let mut from_dxf = CadDocument::open_with_kdm_state_keeping("Plan.dxf", &dxf, &stored, &[], false).unwrap();
    assert_eq!(bodies(&mut from_dxf), ["From the commenter", "In the file"]);
}

/// A comment written while the host saves is not in the bytes it took: the revision goes on with it,
/// so the acknowledgement of that save does not say the comment is saved.
#[test]
fn a_comment_written_during_a_save_is_still_to_save() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    let bytes = doc.save(Some("Plan.kcad")).unwrap();
    let taken = doc.revision();
    let added = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [wall] }, "body": "While it is saved" }));
    assert_ne!(doc.revision(), taken, "the bytes are not all of the drawing any more");
    assert!(!String::from_utf8_lossy(&bytes).contains("While it is saved"));
    let taken = doc.revision();
    run(&mut doc, "comment.reply", json!({ "id": added["id"], "body": "And this" }));
    assert_ne!(doc.revision(), taken);
    let taken = doc.revision();
    run(&mut doc, "comment.list", json!({}));
    assert_eq!(doc.revision(), taken, "a list writes nothing");
}

/// Another person's comment is to save on its own: an undo that brings the drawing back to the saved
/// one does not make it saved.
#[test]
fn an_undo_back_to_the_saved_drawing_leaves_a_received_comment_to_save() {
    use kition_kit::kdm::live_port::LiveRequest;

    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    let mut peer = CadDocument::open_with_kdm_state("Plan.kcad", &[], &doc.snapshot().unwrap(), &[]).unwrap();
    doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();
    // Both edit from the same saved version. Receive the comment while the local line is pending.
    for member in [&mut doc, &mut peer] {
        LiveRequest::Start(0).through(|key| member.import_changes(key), str::to_owned).unwrap();
    }
    line(&mut doc, [0.0, 50.0], [100.0, 50.0]);
    run(&mut peer, "comment.add", json!({ "anchor": { "ids": [wall] }, "body": "From a colleague" }));
    let changes = LiveRequest::Export.through(|key| peer.export_changes(key), str::to_owned).unwrap();
    LiveRequest::Receive(1, changes, None).through(|key| doc.import_changes(key), str::to_owned).unwrap();
    assert_eq!(entities(&mut doc), 2);
    assert_eq!(bodies(&mut doc), ["From a colleague"]);
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(entities(&mut doc), 1);
    assert_eq!(bodies(&mut doc), ["From a colleague"]);
    assert!(doc.dirty(), "the file does not hold the colleague's comment");
    doc.mark_saved();
    assert!(!doc.dirty());
}

/// A version whose only difference is a comment is restored and undone: the threads are those saved. Undone
/// after a save of what it brought, they are not.
#[test]
fn comments_brought_in_and_undone_are_saved_as_before() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [wall] }, "body": "Earlier" }));
    let earlier = doc.snapshot().unwrap();
    let id = threads(&mut doc)[0]["id"].clone();
    run(&mut doc, "comment.delete", json!({ "id": id }));
    doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();
    doc.restore_state(&earlier, &Origin::person("person:local")).unwrap();
    assert_eq!(bodies(&mut doc), ["Earlier"]);
    assert!(doc.dirty());
    run(&mut doc, "edit.undo", json!({}));
    assert!(bodies(&mut doc).is_empty());
    assert!(!doc.dirty(), "the threads are those of the file");
    run(&mut doc, "edit.redo", json!({}));
    assert!(doc.dirty());
    doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();
    run(&mut doc, "edit.undo", json!({}));
    assert!(doc.dirty(), "the file holds the comment");
}

/// Another drawing saved over the file: the one open goes on with what that file holds, what it does not know in
/// it included.
#[test]
fn a_file_replaced_by_another_drawing_keeps_what_this_build_does_not_know() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();
    let mut other = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    line(&mut other, [0.0, 10.0], [50.0, 10.0]);
    line(&mut other, [0.0, 20.0], [50.0, 20.0]);
    let mut parts = open_file(&other.save(Some("Plan.kcad")).unwrap()).unwrap();
    parts.base.extra.push(("later/thing.json".into(), b"{}".to_vec()));
    let file = save_file(CadSession::open_snapshot(&parts.content).unwrap().kdm_state(), Some(&parts.base)).unwrap();
    let fresh = CadDocument::open("Plan.kcad", &file).unwrap();
    assert!(doc.reconcile_reread(&fresh).unwrap());
    doc.mark_saved();
    line(&mut doc, [0.0, 30.0], [50.0, 30.0]);
    let saved = open_file(&doc.save(Some("Plan.kcad")).unwrap()).unwrap();
    assert_eq!(saved.base.extra, parts.base.extra);
    assert_eq!(entities(&mut doc), 3);
}

/// A `.kcad` saved by someone else is read again with its comments: their reply is here and in the
/// next save, on the same entity, and a thread they deleted is gone.
#[test]
fn a_file_read_again_brings_the_comments_saved_in_it() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let wall = line(&mut doc, [0.0, 0.0], [100.0, 0.0]);
    let kept = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [wall] }, "body": "Too thin?" }))["id"].clone();
    let gone = run(&mut doc, "comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 5, "y": 5 } }, "body": "Old" }))["id"].clone();
    let saved = doc.save(Some("Plan.kcad")).unwrap();
    doc.mark_saved();

    let mut other = CadDocument::open("Plan.kcad", &saved).unwrap();
    let door = line(&mut other, [0.0, 50.0], [10.0, 50.0]);
    run(&mut other, "comment.reply", json!({ "id": kept, "body": "No, 100 is right" }));
    run(&mut other, "comment.delete", json!({ "id": gone }));
    run(&mut other, "comment.add", json!({ "anchor": { "ids": [door] }, "body": "A door" }));
    let file = other.save(Some("Plan.kcad")).unwrap();

    let fresh = CadDocument::open("Plan.kcad", &file).unwrap();
    assert!(doc.reconcile_reread(&fresh).unwrap());
    doc.mark_saved();
    assert!(!doc.dirty());
    let again = doc.save(Some("Plan.kcad")).unwrap();
    for held in [&mut doc, &mut CadDocument::open("Plan.kcad", &again).unwrap()] {
        assert_eq!(bodies(held), ["A door", "Too thin?"]);
        let listed = threads(held);
        let thread = listed.iter().find(|thread| thread["id"] == kept).unwrap();
        assert_eq!(thread["comments"][1]["body"], "No, 100 is right");
        let on_door = listed.iter().find(|thread| thread["comments"][0]["body"] == "A door").unwrap();
        assert_eq!(on_door["orphaned"], Value::Null, "the comment is on the door of this drawing: {on_door}");
        assert_eq!(on_door["at"], json!([10.0, 50.0]));
    }
}

/// `anchor.point` has the one form of every kit's anchor.
#[test]
fn a_point_is_an_object() {
    let mut doc = CadDocument::create("Plan.kcad", 420, 297).unwrap();
    let error = doc.execute("comment.add", json!({ "anchor": { "page": "Model", "point": [1, 1] }, "body": "Here" })).unwrap_err();
    assert!(error.contains("`anchor.point` must be { x, y }"), "{error}");
    let error =
        doc.execute("comment.add", json!({ "anchor": { "page": "Model", "point": { "x": 1, "y": 1, "z": 7 } }, "body": "Here" })).unwrap_err();
    assert!(error.contains("`anchor.point.z`"), "{error}");
}
