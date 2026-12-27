//! The path of a picture or of an external reference, read from a drawing file another program
//! wrote. A relative one has `/` between its parts whichever way the file writes it, so the drawing
//! asks for the same file before it is saved and after. An absolute one stays as it is written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use kition_cad_doc::{Block, Common, Drawing, EntityKind, Image, Space};

#[test]
fn a_relative_link_is_read_with_slashes() {
    let written = [
        ("..\\images\\logo.png", "../images/logo.png"),
        (".\\logo.png", "./logo.png"),
        ("images\\logo.png", "images/logo.png"),
        ("../images\\logo.png", "../images/logo.png"),
        ("images/logo.png", "images/logo.png"),
        // Read, not followed: what is refused stays refused with slashes.
        ("images\\..\\..\\logo.png", "images/../../logo.png"),
        ("C:\\Projects\\logo.png", "C:\\Projects\\logo.png"),
        ("\\\\server\\share\\logo.png", "\\\\server\\share\\logo.png"),
        ("\\logo.png", "\\logo.png"),
        ("file:///C:\\logo.png", "file:///C:\\logo.png"),
    ];
    let mut d = Drawing::new_metric();
    for (n, (path, _)) in written.iter().enumerate() {
        let name = format!("Ref{n}");
        d.blocks.insert(name.clone(), Arc::new(Block { xref_path: Some((*path).to_owned()), ..Block::new(&name) }));
        d.add(&Space::Model, Common::default(), EntityKind::Image(Image { path: (*path).to_owned(), ..Image::default() })).unwrap();
    }
    let read = kition_cad_io::read(&kition_cad_io::write(&d, "plan.dxf").unwrap(), "plan.dxf").unwrap();
    let pictures = read.model.iter().filter_map(|e| if let EntityKind::Image(i) = &e.kind { Some(i.path.as_str()) } else { None });
    assert_eq!(pictures.collect::<Vec<_>>(), written.map(|(_, path)| path));
    for (n, (_, path)) in written.iter().enumerate() {
        assert_eq!(read.blocks.get(&format!("Ref{n}")).unwrap().xref_path.as_deref(), Some(*path));
    }
}
