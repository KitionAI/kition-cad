//! Saving a drawing with entities of types Kition CAD doesn't model (read from another program's
//! file): a DXF writes them back, so nothing is reported; a DWG doesn't keep them and says which
//! ones, instead of dropping them silently.

use kition_cad_engine::Session;
use kition_cad_engine::cmd::file::{IoHooks, set_io};
use kition_cad_engine::doc::{Block, Common, Drawing, EntityKind, RawTag, Space, Unknown};
use serde_json::json;

fn unknown(kind: &str) -> EntityKind {
    EntityKind::Unknown(Unknown { dxf_type: kind.into(), tags: vec![RawTag { code: 8, value: "0".into() }] })
}

#[test]
fn save_lists_the_entities_the_file_does_not_keep() {
    set_io(IoHooks { read: |_, _| Err("no reader in this test".into()), write: |_, _| Ok(b"0\nEOF\n".to_vec()) });
    let mut d = Drawing::new_imperial();
    for k in ["MLINE", "3DSOLID", "MLINE"] {
        d.add(&Space::Model, Common::default(), unknown(k)).unwrap();
    }
    let mut b = Block::new("Part");
    let h = d.new_handle();
    b.entities.push(kition_cad_engine::doc::Entity { handle: h, common: Common::default(), kind: unknown("REGION") });
    d.blocks.insert("Part".into(), std::sync::Arc::new(b));
    let mut s = Session::empty();
    s.open_drawing(d, "foreign.dxf", None);

    // A DXF keeps them (written back with their own tags): nothing to report.
    let msg = "Not saved (Kition CAD can't write these object types yet): 1 3DSOLID, 2 MLINE, 1 REGION";
    let path = std::env::temp_dir().join(format!("kition-cad-not-saved-{}.dxf", std::process::id()));
    let r = s.execute("file.saveAs", &json!({ "path": path.to_string_lossy() })).unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(r.get("notSaved").is_none(), "{r}");
    assert!(!s.log.iter().any(|l| l == msg), "{:?}", s.log);

    // A DWG doesn't: the save lists them.
    let dwg = std::env::temp_dir().join(format!("kition-cad-not-saved-{}.dwg", std::process::id()));
    let r = s.execute("file.saveAs", &json!({ "path": dwg.to_string_lossy() })).unwrap();
    let _ = std::fs::remove_file(&dwg);
    assert_eq!(r["notSaved"], json!({ "3DSOLID": 1, "MLINE": 2, "REGION": 1 }));
    assert!(s.log.iter().any(|l| l == msg), "{:?}", s.log);

    // Exporting an image isn't a save of the drawing: no report.
    let png = std::env::temp_dir().join(format!("kition-cad-not-saved-{}.png", std::process::id()));
    let r = s.execute("file.saveAs", &json!({ "path": png.to_string_lossy() })).unwrap();
    let _ = std::fs::remove_file(&png);
    assert!(r.get("notSaved").is_none());

    // A drawing the file keeps completely: nothing to report.
    s.open_drawing(Drawing::new_imperial(), "plain.dxf", None);
    let n = s.log.len();
    let r = s.execute("file.bytes", &json!({})).unwrap();
    assert!(r.get("notSaved").is_none() && s.log.len() == n);
}

/// A block written as a DWG says what the file goes without, as a save does; written as a DXF it keeps them.
#[test]
fn a_block_written_as_dwg_lists_the_entities_the_file_does_not_keep() {
    set_io(IoHooks { read: |_, _| Err("no reader in this test".into()), write: |_, _| Ok(b"0\nEOF\n".to_vec()) });
    let mut d = Drawing::new_imperial();
    let mut part = Block::new("Part");
    for kind in ["REGION", "MLINE", "REGION"] {
        let handle = d.new_handle();
        part.entities.push(kition_cad_engine::doc::Entity { handle, common: Common::default(), kind: unknown(kind) });
    }
    d.blocks.insert("Part".into(), std::sync::Arc::new(part));
    let mut s = Session::empty();
    s.open_drawing(d, "foreign.dxf", None);
    let mut write = |ending: &str| {
        let path = std::env::temp_dir().join(format!("kition-cad-block-not-saved-{}.{ending}", std::process::id()));
        let lines = s.log.len();
        let r = s.execute("block.write", &json!({ "path": path.to_string_lossy(), "name": "Part" })).unwrap();
        let _ = std::fs::remove_file(&path);
        (r, s.log.split_off(lines))
    };

    let (r, log) = write("dwg");
    // Those the block has, and the definition of the block, which the file has too.
    assert_eq!(r["notSaved"], json!({ "MLINE": 2, "REGION": 4 }));
    assert!(log.iter().any(|l| l == "Not saved (Kition CAD can't write these object types yet): 2 MLINE, 4 REGION"), "{log:?}");
    let (r, log) = write("dxf");
    assert!(r.get("notSaved").is_none() && !log.iter().any(|l| l.starts_with("Not saved")), "{r} {log:?}");
}
