//! Regression (`regressions/issue-package-fonts`): the executable draws a drawing's Chinese, Korean
//! and Russian as the page does, with the same files the kit's lock lists, which it reads beside
//! itself or in the machine's folder for all kits (KHP A26, A39); it holds none of them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_cad_fonts::package;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::json;

const PROGRAM: &str = env!("CARGO_BIN_EXE_kition-cad");
const FILES: [&str; 3] = ["inter/Inter-Variable.ttf", "droid-sans-fallback/DroidSansFallbackFull.ttf", "nanum-gothic/NanumGothic-Regular.ttf"];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn drawing() -> Vec<u8> {
    let mut doc = CadDocument::create("Plan.dxf", 1600, 1000).unwrap();
    let text = "Plan \u{4e00}\u{5c42}\u{5e73}\u{9762}\u{56fe} \u{b3c4}\u{ba74} \u{427}\u{435}\u{440}\u{442}\u{451}\u{436}";
    doc.execute("text.add", json!({ "at": [10, 20], "height": 20, "text": text })).unwrap();
    doc.save(None).unwrap()
}

/// The PNG the executable exports of `drawing`; a kit's process is started with an empty environment.
async fn exported(drawing: &[u8]) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Plan.dxf"), drawing).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(dir.path().into()), vec![(kit, Some(PathBuf::from(PROGRAM)))]);
    let input = json!({ "path": "Plan.dxf", "to": "Plan.png" });
    let answer = tools::call_as(&kits, "cad_export", &input, CallOptions::default(), "agent-fonts").await.expect("a tool");
    answer.unwrap_or_else(|error| panic!("cad_export: {error:?}"));
    kits.shutdown().await;
    std::fs::read(dir.path().join("Plan.png")).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_executable_draws_with_the_fonts_the_page_reads() {
    let drawing = drawing();
    let executable = exported(&drawing).await;

    package::fonts_from_package();
    let page = CadDocument::open("Plan.dxf", &drawing).unwrap();
    let asked = page.package_resources();
    assert_eq!(asked, kition_kit::resources::paths(kition_kit::resources::FONTS, FILES));
    assert!(page.export("png", &json!({})).unwrap() != executable, "boxes until the files came");
    assert_eq!(kition_headless::give_resources::<CadDocument>(&repo()), Ok(FILES.len()));
    assert!(page.package_resources().is_empty());
    assert!(page.export("png", &json!({})).unwrap() == executable, "the page and the executable draw alike");
}

#[test]
fn the_executable_holds_no_font() {
    let program = std::fs::read(PROGRAM).unwrap();
    let files = kition_resources::RepositoryFiles::of(&repo()).unwrap();
    for path in files.paths() {
        let font = files.read(path).unwrap();
        // A stretch from its middle, where outlines are: no other file has the same.
        let part = &font[font.len() / 2..font.len() / 2 + 64];
        assert!(!program.windows(part.len()).any(|window| window == part), "{path} is compiled in");
    }
}
