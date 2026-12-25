//! The text an agent gives a paragraph or a leader is plain: its backslashes and braces are
//! characters, not MTEXT formatting codes.

use kition_cad_doc::EntityKind;
use kition_cad_engine::{Session, agent};
use kition_cad_fonts::plain_mtext;
use serde_json::{Value, json};

const TEXT: &str = "D:\\Plans\\Level {A} 100%\n{B} \\Lx \\P";

fn call(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(agent::CALL, &agent::wrap(command, params)).unwrap()
}

/// The MTEXT contents of every paragraph and multileader, in drawing order.
fn contents(s: &Session) -> Vec<String> {
    s.doc()
        .unwrap()
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::MText(t) => Some(t.contents.clone()),
            EntityKind::MLeader(m) => m.text.as_ref().map(|t| t.contents.clone()),
            _ => None,
        })
        .collect()
}

/// The `text` object.query reads of each paragraph.
fn paragraphs(s: &mut Session) -> Vec<(String, String)> {
    let answer = call(s, "object.query", json!({ "kind": "mText" }));
    let read = |e: &Value| (e["id"].as_str().unwrap().to_owned(), e["text"].as_str().unwrap().to_owned());
    answer["entities"].as_array().unwrap().iter().map(read).collect()
}

#[test]
fn a_new_paragraph_or_leader_keeps_backslashes_and_braces() {
    let mut s = Session::new();
    call(&mut s, "multilineText.add", json!({ "at": { "x": 0, "y": 0 }, "text": TEXT }));
    call(&mut s, "leader.add", json!({ "points": [{ "x": 0, "y": -20 }, { "x": 10, "y": -10 }], "text": TEXT }));
    call(&mut s, "multileader.add", json!({ "points": [{ "x": 0, "y": -40 }, { "x": 10, "y": -30 }], "text": TEXT }));
    let stored = contents(&s);
    assert_eq!(stored.len(), 3);
    for c in &stored {
        assert_eq!(plain_mtext(c), TEXT, "{c:?}");
    }
    let read = paragraphs(&mut s);
    assert_eq!(read.len(), 2, "multilineText.add's and leader.add's");
    for (_, text) in &read {
        assert_eq!(text, TEXT);
    }
    let answer = call(&mut s, "object.query", json!({ "kind": "mLeader" }));
    assert_eq!(answer["entities"][0]["text"]["contents"], TEXT);
}

#[test]
fn a_changed_paragraph_keeps_backslashes_and_braces() {
    let mut s = Session::new();
    let at = json!({ "x": 0, "y": 0 });
    let paragraph = call(&mut s, "multilineText.add", json!({ "at": at, "text": "a" }))["id"].clone();
    let line = call(&mut s, "text.add", json!({ "at": at, "text": "a" }))["id"].clone();
    call(&mut s, "object.set", json!({ "ids": [paragraph, line], "text": TEXT }));
    assert_eq!(plain_mtext(&contents(&s)[0]), TEXT);
    // A single-line text stores what it is given.
    let lines = s.doc().unwrap().model.iter().filter(|e| matches!(&e.kind, EntityKind::Text(t) if t.value == TEXT)).count();
    assert_eq!(lines, 1);
    // What was read, written back, leaves the paragraph as it was.
    let before = contents(&s);
    let (id, text) = paragraphs(&mut s).remove(0);
    call(&mut s, "object.set", json!({ "ids": [id], "text": text }));
    assert_eq!(contents(&s), before);
}

#[test]
fn a_formatted_paragraph_is_read_and_written_with_its_codes() {
    let mut s = Session::new();
    let formatted = "{\\fArial|b1;Title}\\PC:\\\\Parts";
    // As a file or the person's editor writes it.
    s.execute("multilineText.add", &json!({ "at": [0, 0], "text": formatted })).unwrap();
    let (id, text) = paragraphs(&mut s).remove(0);
    assert_eq!(text, "{\\fArial|b1;Title}\nC:\\\\Parts");
    call(&mut s, "object.set", json!({ "ids": [id], "text": text }));
    assert_eq!(contents(&s), [formatted]);
    call(&mut s, "object.set", json!({ "ids": [id], "text": text.replace("Title", "Heading") }));
    assert_eq!(contents(&s), [formatted.replace("Title", "Heading")]);
}
