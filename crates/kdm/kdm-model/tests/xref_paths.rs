//! A drawing keeps the external block and only a relative link to its file.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use kdm_model::{CadSession, canonical, file};
use kition_cad_doc::{Block, Drawing};
use kition_kit::kdm::Origin;

#[test]
fn only_relative_references_go_into_a_drawing_file() {
    let mut d = Drawing::new_metric();
    for (name, path) in [("Site", "../refs/./site.dxf"), ("Door", "/home/me/door.dxf"), ("View", "view.dxf"), ("Part", "./C:/part.dxf")] {
        d.blocks.insert(name.into(), Arc::new(Block { xref_path: Some(path.into()), ..Block::new(name) }));
    }
    let mut session = CadSession::create(&d).unwrap();
    Arc::make_mut(d.blocks.get_mut("View").unwrap()).xref_path = Some(r"C:\plans\view.dxf".into());
    session.record(&Origin::person("user:ann"), &d).unwrap();

    let bytes = file::save_file(session.kdm_state(), None).unwrap();
    let opened = file::open_file(&bytes).unwrap();
    let back = CadSession::open_snapshot(&opened.content).unwrap();
    let blocks = &back.drawing().blocks;
    assert_eq!(blocks["Site"].xref_path.as_deref(), Some("../refs/site.dxf"));
    assert_eq!(blocks["Door"].xref_path, None);
    assert_eq!(blocks["View"].xref_path, None);
    assert_eq!(blocks["Part"].xref_path, None);
    assert_eq!(canonical(&d), canonical(back.drawing()));
    let dxf = kition_cad_io::write_dxf(session.drawing());
    assert!(dxf.contains("/home/me/door.dxf"));
    assert!(dxf.contains(r"C:\plans\view.dxf"));
}
