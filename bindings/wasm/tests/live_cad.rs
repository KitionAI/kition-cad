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
    let resaved = other.save(Some("plan.dxf")).unwrap();
    assert!(resaved == bytes, "DXF changed on cold reopen");
    write(&mut other, LiveRequest::Start(seq));
    assert!(pending(&mut other).is_empty());
    other
}

fn send(docs: &mut [CadDocument], writer: usize, seq: &mut u64) {
    let bytes = pending(&mut docs[writer]);
    assert!(!bytes.is_empty());
    let witness = (writer + 1) % docs.len();
    // A receiver with its own pending suffix is ahead of the agreed base;
    // history inspection takes a batch following the inspected version.
    if pending(&mut docs[witness]).is_empty() {
        let touched = LiveRequest::TouchedObjects(vec![bytes.clone()]).through(|key| docs[witness].export_changes(key), str::to_owned).unwrap();
        let touched: Vec<Vec<String>> = serde_json::from_slice(&touched).unwrap();
        assert_eq!(touched.len(), 1);
        assert!(!touched[0].is_empty());
    }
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
            if seed & 6 == 0 {
                doc.execute("object.move", json!({"handles":[handles[2]],"delta":[p % 7,1]})).unwrap();
            }
        }
        for turn in 0..3 {
            send(&mut docs, (seed as usize + turn) % 3, &mut seq);
        }
    }
    let drawing = docs[0].save(Some("plan.dxf")).unwrap();
    let snapshot = docs[0].snapshot().unwrap();
    for doc in &mut docs {
        assert!(doc.snapshot().unwrap() == snapshot);
        assert!(doc.save(Some("plan.dxf")).unwrap() == drawing, "ordered replicas export different DXF");
        assert!(pending(doc).is_empty());
        checkpoint(doc, seq);
    }
}

#[test]
fn live_cad_inline_checkpoint_opens_without_edits() {
    use kition_kit::kdm::{ActorId, Origin, Replica};
    use kition_kit::session::KitModel;
    let mut source = CadDocument::create("old.dxf", 0, 0).unwrap();
    let handle = source.execute("text.add", json!({"at":[1,1],"height":2,"text":"Old"})).unwrap()["handle"].clone();
    let bytes = source.save(Some("old.dxf")).unwrap();
    let mut old = Replica::load(kdm_model::CadModel::schema(), &source.snapshot().unwrap(), ActorId::random()).unwrap();
    let id = old.objects_of_type("Entity")[0].clone();
    old.transact(&Origin::system("fixture"), |tx| {
        let mut kind = tx.get(&id, "kind")?;
        kind["value"] = json!("Old");
        tx.set(&id, "kind", kind)?;
        tx.text_delete(&id, "text", 0, 3)
    })
    .unwrap();
    let snapshot = old.snapshot().unwrap();
    let mut first = CadDocument::open_with_replica("old.dxf", &bytes, &snapshot, &[]).unwrap();
    assert!(first.snapshot().unwrap() == snapshot);
    assert_eq!(words(&mut first, &handle), "Old");
    write(&mut first, LiveRequest::Start(0));
    assert!(pending(&mut first).is_empty());
    let mut second = checkpoint(&mut first, 0);
    second.execute("text.edit", json!({"handle":handle,"text":"AOld"})).unwrap();
    first.execute("text.edit", json!({"handle":handle,"text":"Old!"})).unwrap();
    assert_eq!(words(&mut first, &handle), "Old!");
    let mut docs = [first, second];
    let mut seq = 0;
    send(&mut docs, 0, &mut seq);
    send(&mut docs, 1, &mut seq);
    for doc in &mut docs {
        assert_eq!(words(doc, &handle), "AOld!");
        checkpoint(doc, seq);
    }
}

fn geometry(doc: &mut CadDocument, handle: &Value) -> Value {
    doc.execute("object.properties", json!({"handles":[handle]})).unwrap()["objects"][0]["geometry"].clone()
}

#[test]
fn live_cad_delete_and_reorder_against_edit() {
    let mut first = CadDocument::create("plan.dxf", 0, 0).unwrap();
    let a = first.execute("circle.add", json!({"center":[0,0],"radius":2})).unwrap()["handle"].clone();
    let b = first.execute("circle.add", json!({"center":[20,0],"radius":2})).unwrap()["handle"].clone();
    first.execute("line.add", json!({"points":[[0,10],[30,10]]})).unwrap();
    let second = checkpoint(&mut first, 0);
    write(&mut first, LiveRequest::Start(0));
    let mut docs = [first, second];
    let mut seq = 0;
    // Delete ordered after an edit of the same entity: the delete holds.
    docs[0].execute("object.move", json!({"handles":[a],"delta":[5,0]})).unwrap();
    docs[1].execute("object.delete", json!({"handles":[a]})).unwrap();
    send(&mut docs, 0, &mut seq);
    send(&mut docs, 1, &mut seq);
    // An edit ordered after the delete of its entity changes nothing.
    let c = docs[0].execute("circle.add", json!({"center":[40,0],"radius":2})).unwrap()["handle"].clone();
    send(&mut docs, 0, &mut seq);
    docs[0].execute("object.delete", json!({"handles":[c]})).unwrap();
    docs[1].execute("object.move", json!({"handles":[c],"delta":[0,5]})).unwrap();
    send(&mut docs, 0, &mut seq);
    assert!(pending(&mut docs[1]).is_empty(), "a move of an entity deleted before it has nothing to send");
    // Reordering one entity while another person moves it keeps both.
    docs[0].execute("arrange.bringToFront", json!({"handles":[b]})).unwrap();
    docs[1].execute("object.move", json!({"handles":[b],"delta":[0,3]})).unwrap();
    send(&mut docs, 1, &mut seq);
    send(&mut docs, 0, &mut seq);
    let drawing = docs[0].save(Some("plan.dxf")).unwrap();
    for doc in &mut docs {
        assert_eq!(doc.inspect().unwrap()["entities"], 2, "deleted entities stay deleted");
        assert_eq!(geometry(doc, &b)["center"], json!({"x":20.0,"y":3.0,"z":0.0}));
        assert!(doc.save(Some("plan.dxf")).unwrap() == drawing);
        checkpoint(doc, seq);
    }
}
