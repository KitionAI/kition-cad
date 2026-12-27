//! A drawing's links count from its folder, and may lead above it: `../` at the start is the host's
//! to follow, as far as the workspace (KHP A29, A42). This is the boundary, so most of it is what
//! stays refused: a link that leaves the workspace, by its steps or through a symbolic link, a
//! hidden file, an absolute path, a URL, a drive, a backslash, a step up in the middle. A link that
//! is refused reads as one whose file is not there, so nothing tells whether a file outside the
//! workspace exists.
//!
//! The host is the SDK's own (`kition_headless::HostFolder`), over drawings in a subfolder.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kition_cad_doc::{Block, Common, Drawing, EntityKind, Image, Space};
use kition_cad_kit::CadDocument;
use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit::KitDocument;
use kition_kit_server::{KitBackend, OpenRequest};
use serde_json::{Value, json};

/// A drawing that links to every one of `targets`, as an external reference and as a picture.
fn linking(targets: &[String]) -> Drawing {
    let mut d = Drawing::new_metric();
    for (n, target) in targets.iter().enumerate() {
        let name = format!("Ref{n:03}");
        let block = Block { xref_path: Some(target.clone()), ..Block::new(&name) };
        d.blocks.insert(name, Arc::new(block));
        d.add(&Space::Model, Common::default(), EntityKind::Image(Image { path: target.clone(), ..Image::default() })).unwrap();
    }
    d
}

/// `workspace/` with drawings in `docs/`, files beside and above them, and links out of it;
/// `outside/` with a file no answer may tell of.
fn plant(root: &Path) -> PathBuf {
    let _ = std::fs::remove_dir_all(root);
    for dir in ["workspace/docs/near", "workspace/assets", "workspace/.kept", "outside"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let root = std::fs::canonicalize(root).unwrap();
    let workspace = root.join("workspace");
    for name in ["docs/near/a.png", "assets/a.png", "top.png", ".kept/a.png", "assets/.kept.png", "../outside/secret.png"] {
        std::fs::write(workspace.join(name), "a file").unwrap();
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("outside/secret.png"), workspace.join("assets/way-out.png")).unwrap();
        std::os::unix::fs::symlink(root.join("outside/nothing.png"), workspace.join("assets/way-to-nothing.png")).unwrap();
        std::os::unix::fs::symlink(root.join("outside"), workspace.join("assets/out")).unwrap();
        std::os::unix::fs::symlink(workspace.join(".kept/a.png"), workspace.join("assets/to-hidden.png")).unwrap();
    }
    root
}

/// The links the kit reports for `file`, each as `(kind, target, what it says of the file)`.
fn reported(workspace: &Path, file: &str) -> Vec<(String, String, Value)> {
    let info = KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_cad_kit::EDITOR_STATE).unwrap();
    let mut kit: Headless<CadDocument> = Headless::with_kdm_state_port(info);
    let folder = HostFolder::new(workspace).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file(file).unwrap(), read_only: false, create: None }).unwrap().id;
    let described = Value::Object(kit.describe(&id).unwrap().state);
    let links = described["links"].as_array().unwrap();
    let text = |link: &Value, key: &str| link[key].as_str().unwrap().to_owned();
    links.iter().map(|link| (text(link, "kind"), text(link, "target"), json!({ "exists": link["exists"], "path": link.get("path") }))).collect()
}

#[test]
fn a_link_reaches_the_workspace_above_the_drawing_and_no_further() {
    let root = plant(&std::env::temp_dir().join(format!("kition-cad-links-above-{}", std::process::id())));
    let workspace = root.join("workspace");
    let absolute = root.join("outside/secret.png").to_string_lossy().into_owned();
    let inside = workspace.join("assets/a.png").to_string_lossy().into_owned();
    // The files of the workspace, however far above the drawing's folder.
    let there = ["near/a.png", "./near/a.png", "../assets/a.png", "../top.png", "../docs/near/a.png"];
    // No file, or none the drawing may name: out of the workspace, whether something is there or
    // not, by the steps or a symbolic link.
    let mut not_there: Vec<String> = [
        "../assets/gone.png",
        "../../outside/secret.png",
        "../../outside/nothing.png",
        "../../workspace/assets/a.png",
        "../../../../../../../../../../../../etc/hosts",
        // Hidden files, inside and above.
        "../.kept/a.png",
        "../assets/.kept.png",
        // A step up anywhere but at the start, also where it would end inside.
        "near/../near/a.png",
        "near/../../assets/a.png",
        "../docs/../assets/a.png",
        "./../assets/a.png",
        "..",
        "../",
        // No path relative to the drawing.
        "/assets/a.png",
        "..//assets/a.png",
        "~/a.png",
        "../~/a.png",
        "C:/a.png",
        "../C:/a.png",
        "http://127.0.0.1:1/a.png",
    ]
    .map(str::to_owned)
    .to_vec();
    #[cfg(unix)]
    not_there.extend(
        ["../assets/way-out.png", "../assets/way-to-nothing.png", "../assets/out/secret.png", "../assets/out/nothing.png", "../assets/to-hidden.png"]
            .map(str::to_owned),
    );
    not_there.extend([format!("file://{absolute}"), absolute, inside]);
    // Relative links as another program writes them, and what they are read as. A drive stays as it is.
    let written = [
        ("..\\assets\\a.png", "../assets/a.png"),
        ("../assets\\a.png", "../assets/a.png"),
        ("..\\assets\\way-out.png", "../assets/way-out.png"),
        ("..\\..\\outside\\secret.png", "../../outside/secret.png"),
        ("near\\..\\near\\a.png", "near/../near/a.png"),
        ("..\\.kept\\a.png", "../.kept/a.png"),
        ("C:\\assets\\a.png", "C:\\assets\\a.png"),
        ("\\\\server\\assets\\a.png", "\\\\server\\assets\\a.png"),
    ];
    let mut targets: Vec<String> = there.map(str::to_owned).into_iter().chain(not_there).collect();
    let as_written: Vec<String> = targets.iter().cloned().chain(written.map(|(path, _)| path.to_owned())).collect();
    targets.extend(written.map(|(_, read)| read.to_owned()));
    let drawing = linking(&as_written);
    std::fs::write(workspace.join("docs/plan.dxf"), kition_cad_io::write(&drawing, "plan.dxf").unwrap()).unwrap();
    // The same drawing as a `.kcad`, which keeps the relative links of its pictures.
    let mut doc = CadDocument::open("plan.dxf", &std::fs::read(workspace.join("docs/plan.dxf")).unwrap()).unwrap();
    std::fs::write(workspace.join("docs/plan.kcad"), doc.kcad_bytes().unwrap()).unwrap();

    let mut wrong = Vec::new();
    let dxf = reported(&workspace, "docs/plan.dxf");
    for kind in ["embed", "media"] {
        let named: Vec<&String> = dxf.iter().filter(|(of, ..)| of == kind).map(|(_, target, _)| target).collect();
        assert_eq!(named, targets.iter().collect::<Vec<_>>(), "every link of kind {kind} is reported as the drawing gives it");
    }
    let kcad = reported(&workspace, "docs/plan.kcad");
    for (_, target, says) in dxf.iter().chain(&kcad) {
        let is_there = there.contains(&target.as_str());
        let expected = if is_there { json!({ "exists": true, "path": target }) } else { json!({ "exists": false, "path": null }) };
        if *says != expected {
            wrong.push(format!("{target:?} is reported as {says}, not {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let pictures: Vec<&str> = kcad.iter().filter(|(kind, ..)| kind == "media").map(|(_, target, _)| target.as_str()).collect();
    for kept in ["near/a.png", "../assets/a.png", "../top.png", "../docs/near/a.png", "../assets/gone.png", "../../outside/nothing.png"] {
        assert!(pictures.contains(&kept), "a .kcad keeps {kept}: {pictures:?}");
    }
    // The three ways to write it are one file, before the save and after.
    assert_eq!(pictures.iter().filter(|path| **path == "../assets/a.png").count(), 3, "{pictures:?}");
    let _ = std::fs::remove_dir_all(&root);
}
