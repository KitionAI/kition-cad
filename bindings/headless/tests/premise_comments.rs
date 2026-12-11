//! Comment commands through the real `kition-cad` process, as an agent's run with `basis` (the
//! guard): a comment command holds its thread and the anchor's entities, so another writer's
//! deleting the thread (or the anchored entity) between the observation and the write refuses it
//! as a conflict, while an unrelated edit of the drawing does not. The threads are in the `.kcad`
//! the run saves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

#[path = "premises/writers.rs"]
mod shared;

const FILE: &str = "Review.kcad";

struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
    wall: String,
    door: String,
    thread: String,
}

impl Fixture {
    fn new() -> Self {
        let mut d = CadDocument::create(FILE, 420, 297).unwrap();
        let wall = d.execute("line.add", json!({"points":[[0,0],[100,0]]})).unwrap()["ids"][0].as_str().unwrap().to_owned();
        let door = d.execute("line.add", json!({"points":[[0,50],[10,50]]})).unwrap()["ids"][0].as_str().unwrap().to_owned();
        let thread =
            d.execute("comment.add", json!({"anchor":{"ids":[wall]},"body":"Why here?","author":"ann"})).unwrap()["id"].as_str().unwrap().to_owned();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(FILE), d.save(Some(FILE)).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().into()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-cad"))))]);
        Self { kits, workspace, wall, door, thread }
    }

    fn disk(&self) -> Vec<u8> {
        std::fs::read(self.workspace.path().join(FILE)).unwrap()
    }

    async fn call(&self, who: &str, action: &str, mut p: Value) -> Result<Value, Value> {
        p["path"] = json!(FILE);
        match tools::call_as(&self.kits, &format!("cad_{action}"), &p, CallOptions::default(), who).await.unwrap() {
            Ok(result) => Ok(result.output),
            Err(error) => Err(error.structured()),
        }
    }

    async fn run(&self, who: &str, basis: Option<&Value>, steps: &[(&str, Value)]) -> Result<Value, Value> {
        let steps: Vec<_> = steps.iter().map(|(command, params)| json!({"command":command,"params":params})).collect();
        let mut p = json!({"steps":steps});
        if let Some(basis) = basis {
            p["basis"] = basis.clone();
        }
        self.call(who, "run", p).await
    }

    fn threads(&self) -> Vec<Value> {
        let mut doc = CadDocument::open(FILE, &self.disk()).unwrap();
        doc.execute("comment.list", json!({})).unwrap()["threads"].as_array().unwrap().clone()
    }
}

/// The agent observes, a colleague writes `between`, then the agent runs `write` on that basis.
async fn after(
    between: impl Fn(&Fixture) -> Vec<(&'static str, Value)>,
    write: impl Fn(&Fixture) -> (&'static str, Value),
) -> (Fixture, Result<Value, Value>) {
    let f = Fixture::new();
    let basis = f.call("agent-me", "inspect", json!({})).await.unwrap()["revision"].clone();
    // The colleague is the person in their editor on the same server.
    {
        use kition_kits::Caller;
        let view = f.kits.open(Caller::User, FILE).await.unwrap();
        for (command, params) in between(&f) {
            let drawing = kition_cad_io::read(&CadDocument::open(FILE, &f.disk()).unwrap().save(Some("Review.dxf")).unwrap(), "Review.dxf").unwrap();
            let params = shared::in_served_form(&drawing, command, &params);
            f.kits.execute(Caller::User, view.kit_id, &view.document_id, command, params.as_object().cloned().unwrap_or_default()).await.unwrap();
        }
        f.kits.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
    }
    let answer = f.run("agent-me", Some(&basis), &[write(&f)]).await;
    (f, answer)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_holds_its_thread_not_the_drawing() {
    let (f, answer) = after(
        |f| vec![("object.move", json!({"ids":[f.door],"from":[0,0],"to":[5,5]}))],
        |f| ("comment.reply", json!({"id":f.thread,"body":"Load-bearing."})),
    )
    .await;
    answer.unwrap_or_else(|e| panic!("an unrelated edit must not refuse a reply: {e}"));
    let threads = f.threads();
    let comments = threads[0]["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 2, "the reply is saved in the .kcad");
    assert_eq!(comments[1]["body"], "Load-bearing.");
    f.kits.shutdown().await;

    let (f, answer) =
        after(|f| vec![("comment.delete", json!({"id":f.thread}))], |f| ("comment.reply", json!({"id":f.thread,"body":"Load-bearing."}))).await;
    let error = answer.expect_err("the thread is gone: the reply is refused");
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert!(f.threads().is_empty());
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_thread_holds_the_entities_it_is_on() {
    let (f, answer) = after(
        |f| vec![("object.delete", json!({"ids":[f.wall]}))],
        |f| ("comment.add", json!({"anchor":{"ids":[format!("entity:{}", f.wall)]},"body":"Gone?"})),
    )
    .await;
    let error = answer.expect_err("the anchored entity is gone: the new thread is refused");
    assert!(error["error"]["code"] == "conflict" || error.to_string().contains("no entity"), "{error}");
    assert_eq!(f.threads().len(), 1);
    f.kits.shutdown().await;

    let (f, answer) = after(
        |f| vec![("object.move", json!({"ids":[f.door],"from":[0,0],"to":[5,5]}))],
        |f| ("comment.add", json!({"anchor":{"ids":[format!("entity:{}", f.wall)]},"body":"Thicker?"})),
    )
    .await;
    answer.unwrap_or_else(|e| panic!("an unrelated edit must not refuse a new thread: {e}"));
    assert_eq!(f.threads().len(), 2);
    f.kits.shutdown().await;
}

/// A resolve holds the thread's `resolved` by the thread's typed id (`thread:…`, the schema's tool
/// id, as the comment commands name it): another writer's resolve between the observation and the
/// agent's write refuses it as a conflict naming that id; an unrelated edit of the drawing does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_resolve_holds_the_threads_resolved_by_its_typed_id() {
    let (f, answer) =
        after(|f| vec![("comment.resolve", json!({"id":f.thread}))], |f| ("comment.resolve", json!({"id":f.thread,"resolved":false}))).await;
    let error = answer.expect_err("another writer resolved the thread: the agent's write is refused");
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert!(error.to_string().contains(&f.thread), "the conflict names {}: {error}", f.thread);
    assert_eq!(f.threads()[0]["resolved"], true, "the other writer's resolve stays");
    f.kits.shutdown().await;

    let (f, answer) =
        after(|f| vec![("object.move", json!({"ids":[f.door],"from":[0,0],"to":[5,5]}))], |f| ("comment.resolve", json!({"id":f.thread}))).await;
    answer.unwrap_or_else(|e| panic!("an unrelated edit must not refuse a resolve: {e}"));
    assert_eq!(f.threads()[0]["resolved"], true);
    f.kits.shutdown().await;
}
