//! A command never answers OK for what it did not do: a parameter given in a form the command does
//! not take (a string for a number or a switch, a point with one number), out of its range, or
//! naming a property the objects do not have is refused before anything changes, naming the
//! parameter, what was received and what to write (command model K12). A parameter left out
//! still takes its default.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

/// A drawing with one line from (0, 0) to (10, 0), its handle.
fn drawing() -> (CadDocument, String) {
    let mut doc = CadDocument::create("Plan.dxf", 420, 297).unwrap();
    let answer = doc.execute("line.add", json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let id = answer["ids"][0].as_str().or_else(|| answer["id"].as_str()).unwrap_or_else(|| panic!("{answer}")).to_owned();
    (doc, id)
}

fn refused(doc: &mut CadDocument, command: &str, params: Value, says: &[&str]) {
    let (before, revision) = (doc.inspect().unwrap(), doc.revision());
    let error = doc.execute(command, params.clone()).map(|answer| panic!("{command} {params} answered {answer}")).unwrap_err();
    for word in says {
        assert!(error.contains(word), "{command} {params}: {error} does not say {word}");
    }
    assert_eq!((doc.inspect().unwrap(), doc.revision()), (before, revision), "{command} {params} changed the drawing");
}

/// `object.setProperties`: a point with one number, a scale below 0, a number as a string and a
/// member the line does not have each answered `changed` with the line left as it was.
#[test]
fn set_properties_refuses_what_it_would_not_write() {
    let (mut doc, line) = drawing();
    refused(&mut doc, "object.setProperties", json!({ "ids": [line], "start": [7] }), &["`start`", "[7]", "[x, y]"]);
    refused(&mut doc, "object.setProperties", json!({ "ids": [line], "ltscale": -2 }), &["`ltscale`", "-2", "above 0"]);
    refused(&mut doc, "object.setProperties", json!({ "ids": [line], "ltscale": "3" }), &["ltscale", "\"3\""]);
    refused(&mut doc, "object.setProperties", json!({ "ids": [line], "radius": 5 }), &["`radius`", "Line"]);
    refused(&mut doc, "object.setProperties", json!({ "ids": [line], "length": 0 }), &["`length`", "0"]);
    // What it takes still runs.
    let answer = doc.execute("object.setProperties", json!({ "ids": [line], "start": [1, 2], "ltscale": 2 })).unwrap();
    assert_eq!(answer["changed"], 1);
}

/// A command run in the editor refuses a value in another form than its parameter's, as the
/// headless kit's gate does, instead of running with the default: `viewport: "no"` made a layout
/// with a viewport, `current: "yes"` left the new layer not current.
#[test]
fn a_value_in_another_form_is_refused_in_the_editor() {
    let (mut doc, _) = drawing();
    refused(&mut doc, "layout.add", json!({ "name": "Sheet", "viewport": "no" }), &["viewport", "\"no\"", "boolean"]);
    refused(&mut doc, "layer.add", json!({ "name": "Walls", "current": "yes" }), &["current", "\"yes\"", "boolean"]);
    // Left out, a parameter takes its default.
    let answer = doc.execute("layout.add", json!({ "name": "Sheet" })).unwrap();
    assert_eq!(answer["name"], "Sheet");
    doc.execute("layer.add", json!({ "name": "Walls" })).unwrap();
    // A point variable takes [x, y], as the Drafting Settings dialog writes it: declared, so it runs.
    doc.execute("variable.set", json!({ "name": "SNAPUNIT", "value": [2, 3] })).unwrap();
    let value = doc.execute("variable.get", json!({ "name": "SNAPUNIT" })).unwrap()["value"].clone();
    assert!(value.as_array().is_some_and(|point| point.len() >= 2), "{value}");
}
