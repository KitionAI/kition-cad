//! The engine's own SAVE and SAVEAS write a file at a path. Over the file the drawing was opened from
//! they are refused while the drawing does not hold all of it, as a kit's save is: nothing is
//! written, and another name works and is the drawing's file from then on.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_engine::Session;
use kition_cad_engine::cmd::file::{IoHooks, set_io};
use serde_json::json;

/// A drawing in a code page the reader does not know.
const UNREAD: &[u8] = b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$DWGCODEPAGE\n3\nANSI_1361\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\nA1\n8\n0\n10\n0.0\n20\n0.0\n40\n2.5\n1\n\xb0\xa1\n0\nENDSEC\n0\nEOF\n";

#[test]
fn a_file_that_was_not_read_whole_is_not_saved_over() {
    set_io(IoHooks {
        read: |bytes, name| kition_cad_io::read_file(bytes, name).map_err(|e| e.to_string()),
        write: |d, name| kition_cad_io::write(d, name).map_err(|e| e.to_string()),
    });
    let dir = std::env::temp_dir().join(format!("kition-cad-save-over-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    std::fs::write(path("Site.dxf"), UNREAD).unwrap();
    for open in ["file.open", "file.recover"] {
        let mut s = Session::new();
        s.execute(open, &json!({ "path": path("Site.dxf") })).unwrap();
        s.execute("line.add", &json!({ "points": [[0, 5], [10, 5]] })).unwrap();
        for (command, params) in
            [("file.save", json!({})), ("file.save", json!({ "path": path("site.DXF") })), ("file.saveAs", json!({ "path": path("Site.dxf") }))]
        {
            let refused = s.execute(command, &params).unwrap_err().to_string();
            assert!(refused.contains("is not saved over") && refused.contains("ANSI_1361"), "{open}, {command}: {refused}");
        }
        assert_eq!(std::fs::read(path("Site.dxf")).unwrap(), UNREAD, "{open}: the file is as it was");
        assert!(s.state().unwrap().is_dirty());
        // Under another name, whose file holds all of the drawing.
        s.execute("file.saveAs", &json!({ "path": path("Site 2.dxf") })).unwrap();
        s.execute("line.add", &json!({ "points": [[0, 6], [10, 6]] })).unwrap();
        s.execute("file.save", &json!({})).unwrap();
        let saved = kition_cad_io::read(&std::fs::read(path("Site 2.dxf")).unwrap(), "Site 2.dxf").unwrap();
        assert_eq!(saved.model.len(), 3, "{open}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
