//! The text an agent gives a paragraph, a leader or a dimension is plain: its backslashes and
//! braces are characters, not MTEXT formatting codes, and it is read, found and selected as it shows.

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
fn a_formatted_paragraph_is_read_and_written_as_plain_text() {
    let mut s = Session::new();
    let formatted = "{\\fArial|b1;Title}\\PC:\\\\Parts";
    // As a file or the person's editor writes it.
    s.execute("multilineText.add", &json!({ "at": [0, 0], "text": formatted })).unwrap();
    let (id, text) = paragraphs(&mut s).remove(0);
    assert_eq!(text, "Title\nC:\\Parts");
    // What was read, written back, leaves it as it was; other text keeps the formatting of the rest.
    call(&mut s, "object.set", json!({ "ids": [id], "text": text }));
    assert_eq!(contents(&s), [formatted]);
    call(&mut s, "object.set", json!({ "ids": [id], "text": text.replace("Title", "Heading") }));
    assert_eq!(contents(&s), [formatted.replace("Title", "Heading")]);
    assert_eq!(paragraphs(&mut s)[0].1, "Heading\nC:\\Parts");
}

#[test]
fn one_text_reads_the_same_in_every_paragraph_it_is_set_on() {
    let mut s = Session::new();
    for stored in ["Plain", "{\\C1;Title}", "6\\S1/2;\"", "\\~"] {
        s.execute("multilineText.add", &json!({ "at": [0, 0], "text": stored })).unwrap();
    }
    let ids: Vec<_> = paragraphs(&mut s).into_iter().map(|(id, _)| id).collect();
    for text in ["C:\\Parts", TEXT, "{\\C1;Title}", "\\~", ""] {
        call(&mut s, "object.set", json!({ "ids": ids, "text": text }));
        assert_eq!(paragraphs(&mut s).into_iter().map(|(_, text)| text).collect::<Vec<_>>(), [text; 4]);
    }
}

#[test]
fn percent_codes_in_plain_edits() {
    let mut s = Session::new();
    let at = json!({"x":0,"y":0});
    let line = call(&mut s, "text.add", json!({"at":at, "text":"A"}))["id"].clone();
    let attr = call(&mut s, "attribute.define", json!({"at":at,"tag":"REF"}))["id"].clone();
    s.execute("multilineText.add", &json!({"at":[0,0],"text":"{\\C1;A} %%d"})).unwrap();
    let (para, before) = paragraphs(&mut s).remove(0);
    assert_eq!(before, "A °");
    let text = "%%d °";
    call(&mut s, "object.set", json!({"ids":[line,attr,para],"text":text}));
    for kind in ["text", "attDef", "mText"] {
        let query = call(&mut s, "object.query", json!({"kind":kind}));
        assert_eq!(query["entities"][0]["text"], text);
    }
    assert_eq!(contents(&s), ["{\\C1;%%%%%%d} %%d"]);
    assert_eq!(s.execute("edit.find", &json!({"text":"%%d"})).unwrap()["total"], 2);
}

#[test]
fn a_dimensions_text_is_plain_too() {
    let mut s = Session::new();
    let (p1, p2, at) = (json!({ "x": 0, "y": 0 }), json!({ "x": 10, "y": 0 }), json!({ "x": 0, "y": 5 }));
    let id = call(&mut s, "dimension.add", json!({ "type": "aligned", "p1": p1, "p2": p2, "at": at, "text": "C:\\Parts {A} <>" }))["id"].clone();
    let read = |s: &mut Session| call(s, "object.query", json!({ "kind": "dimension" }))["entities"][0]["textOverride"].clone();
    let stored = |s: &Session| match &s.doc().unwrap().model.iter().next().unwrap().kind {
        EntityKind::Dimension(d) => d.text.clone(),
        k => panic!("{k:?}"),
    };
    assert_eq!(read(&mut s), "C:\\Parts {A} <>");
    assert_eq!(stored(&s), "C:\\\\Parts \\{A\\} <>");
    call(&mut s, "object.set", json!({ "ids": [id], "textOverride": "<>\nD:\\Parts" }));
    assert_eq!((read(&mut s), stored(&s)), (json!("<>\nD:\\Parts"), "<>\\PD:\\\\Parts".to_string()));
    call(&mut s, "object.set", json!({ "ids": [id], "textOverride": "" }));
    assert_eq!(stored(&s), "");
}

#[test]
fn a_line_end_is_a_new_line_however_it_is_written() {
    let mut s = Session::new();
    call(&mut s, "multilineText.add", json!({ "at": { "x": 0, "y": 0 }, "text": "A\r\nB\rC\nD" }));
    assert_eq!(contents(&s), ["A\\PB\\PC\\PD"]);
    let (id, text) = paragraphs(&mut s).remove(0);
    assert_eq!(text, "A\nB\nC\nD");
    call(&mut s, "object.set", json!({ "ids": [id], "text": "A\r\nE" }));
    assert_eq!(contents(&s), ["A\\PE"]);
}

#[test]
fn a_window_finds_a_paragraph_whose_path_has_a_part_after_a_backslash() {
    let mut s = Session::new();
    call(&mut s, "multilineText.add", json!({ "at": { "x": 0, "y": 0 }, "text": "C:\\Parts", "height": 10 }));
    // One line, 16.6 high: two lines would reach out of the window.
    let window = json!([{ "x": -1, "y": -20 }, { "x": 100, "y": 1 }]);
    assert_eq!(call(&mut s, "object.query", json!({ "window": window }))["count"], 1);
}

#[test]
fn find_and_replace_work_on_what_a_text_shows() {
    let mut s = Session::new();
    call(&mut s, "multilineText.add", json!({ "at": { "x": 0, "y": 0 }, "text": "C:\\Parts" }));
    s.execute("multilineText.add", &json!({ "at": [0, -20], "text": "{\\fArial|b1;Pa}rts\\PArial" })).unwrap();
    let find = |s: &mut Session, text: &str| s.execute("edit.find", &json!({ "text": text, "matchCase": true })).unwrap()["count"].clone();
    let replace = |s: &mut Session, text: &str, with: &str| {
        s.execute("edit.replace", &json!({ "text": text, "replacement": with, "matchCase": true, "all": true })).unwrap()["replaced"].clone()
    };
    assert_eq!(find(&mut s, "C:\\Parts"), 1);
    assert_eq!(find(&mut s, "Parts"), 2);
    // A font's name in a code is no text; the word on the second line is.
    assert_eq!(replace(&mut s, "Arial", "Text"), 1);
    assert_eq!(replace(&mut s, "\\", "/"), 1);
    assert_eq!(contents(&s), ["C:/Parts", "{\\fArial|b1;Pa}rts\\PText"]);
    assert_eq!(replace(&mut s, "Parts", "{\\Plan}"), 2);
    assert_eq!(contents(&s), ["C:/\\{\\\\Plan\\}", "{\\fArial|b1;\\{\\\\Plan\\}}\\PText"]);
    assert_eq!(paragraphs(&mut s).into_iter().map(|(_, text)| text).collect::<Vec<_>>(), ["C:/{\\Plan}", "{\\Plan}\nText"]);
}

#[test]
fn a_table_cells_text_is_plain_too() {
    let mut s = Session::new();
    let at = json!({ "x": 0, "y": 0 });
    let id = call(
        &mut s,
        "table.add",
        json!({ "at": at, "rows": 2, "cols": 2, "title": "{Parts}", "header": ["C:\\Parts", "50%"], "cells": [["\\Lx", 7], ["{\\C1;Red}"]] }),
    )["id"]
        .clone();
    let read = |s: &mut Session| -> Vec<Vec<String>> {
        let answer = call(s, "object.query", json!({ "kind": "table" }));
        let row = |row: &Value| row.as_array().unwrap().iter().map(|cell| cell["text"].as_str().unwrap().to_owned()).collect();
        answer["entities"][0]["cells"].as_array().unwrap().iter().map(row).collect()
    };
    assert_eq!(read(&mut s), [["{Parts}", ""], ["C:\\Parts", "50%"], ["\\Lx", "7"], ["{\\C1;Red}", ""]]);
    call(&mut s, "table.set", json!({ "id": id, "row": 3, "col": 1, "text": TEXT }));
    assert_eq!(read(&mut s)[3][1], TEXT);
    let stored = |s: &Session| match &s.doc().unwrap().model.iter().next().unwrap().kind {
        EntityKind::Table(t) => t.cells[3][1].text.clone(),
        k => panic!("{k:?}"),
    };
    // What is drawn and saved is a cell's contents, whose own codes read as they show.
    assert_eq!(plain_mtext(&stored(&s)), TEXT);
    s.execute("table.set", &json!({ "id": id.as_str().unwrap().trim_start_matches("entity:"), "row": 3, "col": 1, "text": "{\\C1;Red}" })).unwrap();
    assert_eq!((stored(&s).as_str(), read(&mut s)[3][1].as_str()), ("{\\C1;Red}", "Red"));
}
