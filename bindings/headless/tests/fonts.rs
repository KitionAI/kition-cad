//! Regression (`regressions/issue-package-fonts`): the executable has the kit's fonts built in and
//! draws a drawing's Chinese, Korean and Russian as the page does, which reads them as files (KHP
//! A26, A39). One test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_cad_fonts::package;
use kition_cad_kit::CadDocument;
use kition_kit::KitDocument;
use serde_json::json;

const FILES: [&str; 3] = ["inter/Inter-Variable.ttf", "droid-sans-fallback/DroidSansFallbackFull.ttf", "nanum-gothic/NanumGothic-Regular.ttf"];

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for CadDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    CadDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

fn drawn() -> Vec<u8> {
    let mut doc = CadDocument::create("Plan.dxf", 1600, 1000).unwrap();
    let text = "Plan \u{4e00}\u{5c42}\u{5e73}\u{9762}\u{56fe} \u{b3c4}\u{ba74} \u{427}\u{435}\u{440}\u{442}\u{451}\u{436}";
    doc.execute("text.add", json!({ "at": [10, 20], "height": 20, "text": text })).unwrap();
    assert!(doc.fonts_wanted().is_empty());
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
        assert!(give_font(file.rsplit('/').next().unwrap(), bytes), "{file}");
    }
    assert!(drawn() == executable, "the page and the executable draw alike");
}
