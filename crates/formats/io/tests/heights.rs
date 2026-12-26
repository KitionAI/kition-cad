//! What a DXF says of the third dimension: a leader keeps the height of its points, and a spline,
//! which the drawing holds in the plane z = 0, is told as what the drawing lacks of the file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_cad_doc::{Drawing, EntityKind};
use kition_cad_geom::Vec3;

fn file(entities: &str) -> Vec<u8> {
    format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n").into_bytes()
}

fn points(list: &[[f64; 3]]) -> String {
    list.iter().map(|[x, y, z]| format!("10\n{x}\n20\n{y}\n30\n{z}\n")).collect()
}

fn leader(points: &str, count: usize) -> String {
    format!(
        "0\nLEADER\n5\nA1\n100\nAcDbEntity\n8\n0\n100\nAcDbLeader\n3\nStandard\n71\n1\n72\n0\n73\n3\n74\n1\n75\n0\n40\n0.0\n41\n0.0\n76\n{count}\n{points}"
    )
}

fn spline(points: &str, more: &str) -> String {
    format!(
        "0\nSPLINE\n5\nB1\n100\nAcDbEntity\n8\n0\n100\nAcDbSpline\n70\n8\n71\n3\n72\n8\n73\n4\n74\n0\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1\n{points}{more}"
    )
}

fn vertices(d: &Drawing) -> Vec<Vec3> {
    let found = d.model.iter().find_map(|e| if let EntityKind::Leader(l) = &e.kind { Some(l.vertices.clone()) } else { None });
    found.expect("the leader")
}

#[test]
fn a_leader_keeps_the_height_of_its_points() {
    for list in [[[0.0, 0.0, 12.5], [5.0, 5.0, 12.5], [9.0, 5.0, 12.5]], [[0.0, 0.0, 1.0], [5.0, 5.0, 2.0], [9.0, 5.0, 3.0]]] {
        let read = kition_cad_io::read_file(&file(&leader(&points(&list), 3)), "plan.dxf").unwrap();
        let expected: Vec<Vec3> = list.iter().map(|[x, y, z]| Vec3::new(*x, *y, *z)).collect();
        assert_eq!((vertices(&read.drawing), read.unread), (expected.clone(), vec![]));
        let again = kition_cad_io::read(&kition_cad_io::write(&read.drawing, "plan.dxf").unwrap(), "plan.dxf").unwrap();
        assert_eq!(vertices(&again), expected, "after a save");
    }
}

#[test]
fn a_spline_off_the_plane_is_told_as_flat() {
    let flat = points(&[[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [3.0, 2.0, 0.0], [4.0, 0.0, 0.0]]);
    let level = points(&[[0.0, 0.0, 7.0], [1.0, 2.0, 7.0], [3.0, 2.0, 7.0], [4.0, 0.0, 7.0]]);
    let climbing = points(&[[0.0, 0.0, 0.0], [1.0, 2.0, 1.0], [3.0, 2.0, 2.0], [4.0, 0.0, 3.0]]);
    let read = |entities: String| kition_cad_io::read_file(&file(&entities), "plan.dxf").unwrap();
    assert_eq!(read(spline(&flat, "")).unread, vec![], "a spline in the plane is all there");
    for entities in [spline(&level, ""), spline(&climbing, ""), spline(&flat, "11\n0.0\n21\n0.0\n31\n4.0\n")] {
        let read = read(entities);
        assert_eq!(read.drawing.model.len(), 1, "the drawing opens with the curve");
        assert_eq!(read.unread.iter().map(|loss| (loss.kind, loss.count)).collect::<Vec<_>>(), vec![("flatSpline", 1)]);
    }
    let two = read(spline(&level, "") + &spline(&climbing, "").replace("B1", "B2"));
    assert_eq!(two.unread.iter().map(|loss| (loss.kind, loss.count)).collect::<Vec<_>>(), vec![("flatSpline", 2)], "told once, with how many");
}
