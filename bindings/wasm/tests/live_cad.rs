use kition_cad_kit::CadDocument;
use kition_kit::{KitDocument, kdm::live_port::LiveRequest};
use serde_json::{Value, json};

fn write(doc: &mut CadDocument, req: LiveRequest) {
    req.through(|key| doc.import_changes(key), str::to_owned).unwrap();
}

fn pending(doc: &mut CadDocument) -> Vec<u8> {
    LiveRequest::Export.through(|key| doc.export_changes(key), str::to_owned).unwrap()
}

fn checkpoint(doc: &mut CadDocument, seq: u64) -> CadDocument {
    let bytes = doc.save(Some("plan.dxf")).unwrap();
    let snapshot = doc.snapshot().unwrap();
    let version = doc.version().unwrap();
    let mut other = CadDocument::open_with_replica("plan.dxf", &bytes, &snapshot, &[]).unwrap();
    assert_eq!(other.version().unwrap(), version, "opening the saved pair wrote a transaction");
    assert!(other.snapshot().unwrap() == snapshot, "checkpoint snapshot changed on open");
    write(&mut other, LiveRequest::Start(seq));
    assert!(pending(&mut other).is_empty());
    other
}

fn send(docs: &mut [CadDocument], writer: usize, seq: &mut u64) {
    let bytes = pending(&mut docs[writer]);
    assert!(!bytes.is_empty());
    *seq += 1;
    for (i, doc) in docs.iter_mut().enumerate() {
        if i == writer {
            write(doc, LiveRequest::Accept(*seq, bytes.clone()));
        } else {
            write(doc, LiveRequest::Receive(*seq, bytes.clone(), None));
        }
    }
}

fn words(doc: &mut CadDocument, handle: &Value) -> Value {
    doc.execute("object.properties", json!({"handles":[handle]})).unwrap()["objects"][0]["geometry"]["value"].clone()
}

#[test]
fn live_cad_simultaneous_typing_and_personal_undo() {
    let mut first = CadDocument::create("plan.dxf", 0, 0).unwrap();
    let handle = first.execute("text.add", json!({"at":[10,10],"height":5,"text":"A界"})).unwrap()["handle"].clone();
    let second = checkpoint(&mut first, 0);
    write(&mut first, LiveRequest::Start(0));
    let mut docs = [first, second];
    for (doc, value) in docs.iter_mut().zip(["A甲界", "A乙界"]) {
        doc.execute("text.edit", json!({"handle":handle,"text":value})).unwrap();
    }
    let mut seq = 0;
    send(&mut docs, 0, &mut seq);
    send(&mut docs, 1, &mut seq);
    for doc in &mut docs {
        assert_eq!(words(doc, &handle), "A甲乙界");
    }
    assert!(docs[0].undo().unwrap().0);
    send(&mut docs, 0, &mut seq);
    assert_eq!(words(&mut docs[1], &handle), "A乙界");
    checkpoint(&mut docs[1], seq);
}

#[test]
fn live_cad_multi_object_undo_and_checkpoint_soak() {
    let mut first = CadDocument::create("plan.dxf", 0, 0).unwrap();
    let mut handles = Vec::new();
    for i in 0..4 {
        handles.push(first.execute("circle.add", json!({"center":[10*i,0],"radius":2})).unwrap()["handle"].clone());
    }
    let second = checkpoint(&mut first, 0);
    write(&mut first, LiveRequest::Start(0));
    let mut docs = vec![first, second];
    docs[0].execute("object.delete", json!({"handles":&handles[..2]})).unwrap();
    docs[1].execute("object.delete", json!({"handles":[handles[3]]})).unwrap();
    let mut seq = 0;
    send(&mut docs, 1, &mut seq);
    send(&mut docs, 0, &mut seq);
    assert_eq!(docs[0].inspect().unwrap()["entities"], 1);
    assert!(docs[0].undo().unwrap().0);
    send(&mut docs, 0, &mut seq);
    assert_eq!(docs[1].inspect().unwrap()["entities"], 3);
    let third = checkpoint(&mut docs[0], seq);
    docs.push(third);
    let mut seed = 427u32;
    for _ in 0..24 {
        for doc in &mut docs {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let p = seed % 1000;
            if seed & 1 == 0 {
                doc.execute("circle.add", json!({"center":[p,2],"radius":4})).unwrap();
            } else {
                doc.execute("line.add", json!({"points":[[p,4],[p+1,5]]})).unwrap();
            }
        }
        for turn in 0..3 {
            send(&mut docs, (seed as usize + turn) % 3, &mut seq);
        }
    }
    let snapshot = docs[0].snapshot().unwrap();
    for doc in &mut docs {
        assert!(doc.snapshot().unwrap() == snapshot);
        assert!(pending(doc).is_empty());
        checkpoint(doc, seq);
    }
}
