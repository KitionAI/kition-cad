//! Regression (`regressions/issue-package-fonts`): the executable has the kit's fonts built in and
//! draws a drawing's Chinese, Korean and Russian as the page does, which reads them as files (KHP
//! A26, A39). One test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_fonts::package;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::json;

const FILES: [&str; 3] = ["inter/Inter-Variable.ttf", "droid-sans-fallback/DroidSansFallbackFull.ttf", "nanum-gothic/NanumGothic-Regular.ttf"];

fn drawn() -> Vec<u8> {
    let mut doc = CadDocument::create("Plan.dxf", 1600, 1000).unwrap();
    let text = "Plan \u{4e00}\u{5c42}\u{5e73}\u{9762}\u{56fe} \u{b3c4}\u{ba74} \u{427}\u{435}\u{440}\u{442}\u{451}\u{436}";
    doc.execute("text.add", json!({ "at": [10, 20], "height": 20, "text": text })).unwrap();
    assert!(doc.package_fonts().is_empty());
    doc.export("png", &json!({})).unwrap()
}

#[test]
fn the_executable_draws_with_the_fonts_the_page_reads() {
    assert_eq!(kition_cad::add_shipped_fonts(), FILES.len(), "built in (needs the kition-fonts checkout)");
    let executable = drawn();

    package::as_in_a_page();
    let fonts = std::env::var_os("KITION_FONTS_DIR")
        .map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-fonts"), std::path::PathBuf::from);
    for file in FILES {
        let bytes = std::fs::read(fonts.join("fonts").join(file)).unwrap();
        assert_eq!(CadDocument::add_package_font(file.rsplit('/').next().unwrap(), bytes), 1, "{file}");
    }
    assert!(drawn() == executable, "the page and the executable draw alike");
}
