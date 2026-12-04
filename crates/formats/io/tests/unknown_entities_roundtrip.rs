//! Entities of types Kition CAD doesn't model (3D solids, regions, multilines, tolerances, …) are
//! written back to the DXF with the tags they were read with: the handle stays, the owner is the
//! space or block they are in now, and reactor and extension dictionary groups (whose objects are
//! not written) are left out. A DWG save leaves them out (the save command reports them).

use kition_cad_doc::{Block, Common, Drawing, Entity, EntityKind, Handle, RawTag, Space, Unknown};
use kition_cad_dxf::{Tag, records, sections};

fn raw(tags: &[(i32, &str)]) -> Vec<RawTag> {
    tags.iter().map(|(c, v)| RawTag { code: *c, value: (*v).to_string() }).collect()
}

/// The tags of an unknown entity as another program wrote them (`5`, reactors and owner first).
fn foreign(kind: &str, body: &[(i32, &str)]) -> EntityKind {
    let mut tags = raw(&[(5, "AB"), (102, "{ACAD_REACTORS"), (330, "1F0"), (102, "}"), (330, "1F"), (100, "AcDbEntity"), (8, "Walls")]);
    tags.extend(raw(body));
    EntityKind::Unknown(Unknown { dxf_type: kind.into(), tags })
}

const MLINE: &[(i32, &str)] =
    &[(100, "AcDbMline"), (2, "STANDARD"), (340, "18"), (40, "1.0"), (70, "1"), (71, "3"), (10, "1.5"), (20, "2.25"), (30, "0.0")];
const REGION: &[(i32, &str)] = &[(100, "AcDbModelerGeometry"), (70, "1"), (1, "400 26 1 0"), (3, "body $-1 -1 $-1")];
const TOLERANCE: &[(i32, &str)] = &[(100, "AcDbFcf"), (3, "Standard"), (10, "4.0"), (20, "5.0"), (30, "0.0"), (1, "{\\Fgdt;j}%%v0.1")];

/// The records of a section of a DXF text.
fn section(dxf: &str, name: &str) -> Vec<(String, Vec<Tag>)> {
    let tags = kition_cad_dxf::parse(dxf.as_bytes()).unwrap();
    let s = sections(&tags).into_iter().find(|s| s.name == name).unwrap();
    records(&s.tags)
}

fn val(tags: &[Tag], code: i32) -> String {
    tags.iter().find(|t| t.code == code).map(Tag::str).unwrap_or_default()
}

/// The handle of the BLOCK_RECORD named `name`.
fn block_record(dxf: &str, name: &str) -> String {
    let tables = section(dxf, "TABLES");
    let (_, t) = tables.iter().find(|(k, t)| k == "BLOCK_RECORD" && val(t, 2) == name).unwrap();
    val(t, 5)
}

fn unknowns(d: &Drawing) -> Vec<(Handle, String, Vec<RawTag>, String)> {
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).chain(d.blocks.values().map(|b| &b.entities));
    let mut out: Vec<_> = stores
        .flat_map(|s| s.iter())
        .filter_map(|e| match &e.kind {
            EntityKind::Unknown(u) => Some((e.handle, u.dxf_type.clone(), u.tags.clone(), e.common.layer.clone())),
            _ => None,
        })
        .collect();
    out.sort_by_key(|u| u.0);
    out
}

/// Tags that aren't the entity's handle, owner, reactors or paper flag.
fn body(tags: &[RawTag]) -> Vec<(i32, String)> {
    let mut out = Vec::new();
    let mut in_group = false;
    for t in tags {
        if in_group {
            in_group = !(t.code == 102 && t.value == "}");
            continue;
        }
        match t.code {
            5 | 67 | 330 => {}
            102 => in_group = true,
            _ => out.push((t.code, t.value.clone())),
        }
    }
    out
}

fn drawing() -> (Drawing, [Handle; 3]) {
    let mut d = Drawing::new_metric();
    let walls = kition_cad_doc::Layer { name: "Walls".into(), ..Default::default() };
    d.layers.push(walls);
    let common = Common { layer: "Walls".into(), ..Common::default() };
    let m = d.add(&Space::Model, common.clone(), foreign("MLINE", MLINE)).unwrap();
    let p = d.add(&Space::Paper("Layout1".into()), common.clone(), foreign("TOLERANCE", TOLERANCE)).unwrap();
    let b = d.new_handle();
    let mut blk = Block::new("Part");
    blk.entities.push(Entity { handle: b, common, kind: foreign("REGION", REGION) });
    d.blocks.insert("Part".into(), std::sync::Arc::new(blk));
    (d, [m, p, b])
}

#[test]
fn unknown_entities_are_written_back_with_their_tags() {
    let (d, [m, p, b]) = drawing();
    let dxf = kition_cad_io::write_dxf(&d);

    let ents = section(&dxf, "ENTITIES");
    let (_, mline) = ents.iter().find(|(k, _)| k == "MLINE").expect("the MLINE is written");
    assert_eq!(val(mline, 5), m.hex(), "the handle stays");
    assert_eq!(val(mline, 330), block_record(&dxf, "*Model_Space"), "owned by model space");
    assert!(!mline.iter().any(|t| t.code == 102), "no reactors to objects that aren't written");
    assert!(!mline.iter().any(|t| t.code == 67), "not in paper space");
    assert_eq!(mline.iter().filter(|t| t.code == 330).count(), 1);
    let (_, tol) = ents.iter().find(|(k, _)| k == "TOLERANCE").expect("the TOLERANCE is written");
    assert_eq!(val(tol, 5), p.hex());
    assert_eq!(val(tol, 330), block_record(&dxf, "*Paper_Space"));
    assert_eq!(val(tol, 67), "1", "in paper space");
    let blocks = section(&dxf, "BLOCKS");
    let (_, region) = blocks.iter().find(|(k, _)| k == "REGION").expect("the REGION is written in its block");
    assert_eq!(val(region, 5), b.hex());
    assert_eq!(val(region, 330), block_record(&dxf, "Part"), "owned by its block");

    // Reopened: the same entities, handles, layers and tags (apart from owner and reactors).
    let back = kition_cad_io::read_dxf(dxf.as_bytes()).unwrap();
    let (before, after) = (unknowns(&d), unknowns(&back));
    assert_eq!(after.len(), 3, "{after:?}");
    for (x, y) in before.iter().zip(&after) {
        assert_eq!((x.0, &x.1, &x.3), (y.0, &y.1, &y.3));
        assert_eq!(body(&x.2), body(&y.2), "{}", x.1);
    }
    // Saving again is stable.
    assert_eq!(
        kition_cad_io::write_dxf(&back),
        kition_cad_io::write_dxf(&kition_cad_io::read_dxf(kition_cad_io::write_dxf(&back).as_bytes()).unwrap())
    );
}

#[test]
fn a_renamed_layer_and_a_move_to_another_space_are_written() {
    let (mut d, [m, ..]) = drawing();
    let e = d.model.iter().find(|e| e.handle == m).unwrap().as_ref().clone();
    d.model = kition_cad_doc::EntityStore::new();
    d.layouts[0].entities.push(Entity { common: Common { layer: "0".into(), ..e.common.clone() }, ..e });
    let dxf = kition_cad_io::write_dxf(&d);
    let ents = section(&dxf, "ENTITIES");
    let (_, mline) = ents.iter().find(|(k, _)| k == "MLINE").unwrap();
    assert_eq!(val(mline, 330), block_record(&dxf, "*Paper_Space"));
    assert_eq!(val(mline, 67), "1");
    assert_eq!(val(mline, 8), "0");
}
