//! Data that used to be lost only when a drawing is saved as DWG and reopened (the DWG bridge
//! converts our DXF with acadrust), and the paper-space viewport the DXF writer adds for it.
#![cfg(not(target_arch = "wasm32"))]

use kition_cad_color::{Color, Rgb};
use kition_cad_doc::*;
use kition_cad_geom::{PolyVertex, Vec2, Vec3};

fn through_dwg(d: &Drawing) -> Drawing {
    let dwg = kition_cad_io::write(d, "x.dwg").unwrap();
    kition_cad_io::read(&dwg, "x.dwg").unwrap()
}

fn line(d: &mut Drawing, space: &Space, common: Common) -> Handle {
    d.add(space, common, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(10.0, 5.0, 0.0) })).unwrap()
}

fn viewport(id: u32) -> EntityKind {
    EntityKind::Viewport(Viewport {
        center: Vec3::new(50.0, 40.0, 0.0),
        width: 80.0,
        height: 60.0,
        view_center: Vec2::new(10.0, 10.0),
        view_height: 50.0,
        id,
        locked: false,
        frozen_layers: vec![],
        layer_colors: vec![],
    })
}

/// The (code, value) pairs of every `kind` record in DXF text.
fn records(text: &str, kind: &str) -> Vec<Vec<(String, String)>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    let mut inside = false;
    for pair in lines.chunks(2) {
        let [code, value] = pair else { break };
        if *code == "0" {
            inside = *value == kind;
            if inside {
                out.push(Vec::new());
            }
        } else if inside && let Some(rec) = out.last_mut() {
            rec.push((code.to_string(), value.to_string()));
        }
    }
    out
}

fn group<'a>(rec: &'a [(String, String)], code: &str) -> Option<&'a str> {
    rec.iter().find(|(c, _)| c == code).map(|(_, v)| v.as_str())
}

fn viewport_ids(l: &Layout) -> Vec<u32> {
    l.entities.iter().filter_map(|e| if let EntityKind::Viewport(v) = &e.kind { Some(v.id) } else { None }).collect()
}

/// True colours (entity and layer) and entity transparency: the DWG is written in the 2004 format
/// (R2000 DWG has neither), while the DXF stays R2000.
#[test]
fn dwg_keeps_true_colours_and_transparency() {
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { name: "Fancy".into(), color: Color::True(Rgb(12, 200, 99)), ..Layer::default() });
    let h = line(
        &mut d,
        &Space::Model,
        Common { layer: "Fancy".into(), color: Color::True(Rgb(1, 2, 3)), transparency: Transparency::Percent(40), ..Common::default() },
    );

    let dwg = kition_cad_io::write(&d, "x.dwg").unwrap();
    assert_eq!(kition_cad_dwg::version(&dwg).as_deref(), Some("AC1018"));
    let header = records(&kition_cad_io::write_dxf(&d), "SECTION");
    assert_eq!(header.first().and_then(|h| group(h, "1")), Some("AC1015"), "the DXF stays R2000");

    let back = kition_cad_io::read(&dwg, "x.dwg").unwrap();
    let e = back.entity(h).unwrap();
    assert_eq!(e.common.color, Color::True(Rgb(1, 2, 3)));
    assert_eq!(e.common.transparency, Transparency::Percent(40));
    assert_eq!(back.layers.iter().find(|l| l.name == "Fancy").map(|l| l.color), Some(Color::True(Rgb(12, 200, 99))));
}

/// Entities of a layout other than the first stay in that layout.
#[test]
fn dwg_keeps_paper_space_entities_in_their_layout() {
    let mut d = Drawing::new_metric();
    let second = Space::Paper(d.layouts[1].name.clone());
    let h = d.add(&second, Common::default(), EntityKind::Circle(Circle { center: Vec3::new(1.0, 1.0, 0.0), radius: 0.5 })).unwrap();
    let back = through_dwg(&d);
    assert!(back.layouts[1].entities.contains(h), "{:?}", back.layouts.iter().map(|l| l.entities.len()).collect::<Vec<_>>());
    assert!(!back.layouts[0].entities.contains(h));
}

/// Table styles (R2000 DWG has no TABLESTYLE objects).
#[test]
fn dwg_keeps_table_styles() {
    let mut d = Drawing::new_metric();
    let sched = TableStyle { name: "Sched".into(), text_height: 2.5, margin: 1.0, title: false, header: true };
    d.table_styles.push(sched.clone());
    let back = through_dwg(&d);
    assert_eq!(back.table_styles.iter().find(|s| s.name == "Sched"), Some(&sched));
}

/// DWG doesn't store viewport ids; readers number a layout's viewports in order, and id 1 is the
/// paper-space viewport (the sheet, not drawn). The writer puts that viewport ahead of a layout's
/// own viewports, so a viewport made in Kition CAD (id 2) keeps its id instead of becoming the
/// sheet; our reader drops the added viewport again, so a DXF round trip is unchanged.
#[test]
fn viewport_ids_survive_dwg_and_the_paper_viewport_stays_implicit() {
    let mut d = Drawing::new_metric();
    let first = Space::Paper(d.layouts[0].name.clone());
    let h = d.add(&first, Common::default(), viewport(2)).unwrap();
    d.add(&first, Common::default(), viewport(3)).unwrap();

    let text = kition_cad_io::write_dxf(&d);
    let vps = records(&text, "VIEWPORT");
    assert_eq!(vps.len(), 3, "{text}");
    assert_eq!(group(&vps[0], "69"), Some("1"));
    assert_eq!(group(&vps[0], "1000"), Some("PAPERVIEW"));
    // Viewports are written "on": status 68 positive, and 90 with the always-set bit 32768.
    assert_eq!(group(&vps[1], "68"), Some("2"));
    assert_eq!(group(&vps[1], "90"), Some("32768"));

    let back = kition_cad_io::read_dxf(text.as_bytes()).unwrap();
    assert_eq!(viewport_ids(&back.layouts[0]), [2, 3]);
    assert_eq!(back.layouts[0].entities.len(), 2);

    let back = through_dwg(&d);
    assert_eq!(viewport_ids(&back.layouts[0]), [2, 3]);
    assert!(back.layouts[0].entities.contains(h));

    // A layout that has its paper-space viewport (from another program) gets no second one.
    let mut d = Drawing::new_metric();
    d.add(&first, Common::default(), viewport(1)).unwrap();
    d.add(&first, Common::default(), viewport(2)).unwrap();
    let text = kition_cad_io::write_dxf(&d);
    assert!(!text.contains("PAPERVIEW"));
    assert_eq!(viewport_ids(&kition_cad_io::read_dxf(text.as_bytes()).unwrap().layouts[0]), [1, 2]);
}

/// The Standard style's built-in font: the DXF writes `txt` for other readers and carries
/// Kition CAD's own font name in `KITION_CAD` xdata on the STYLE record, which DWG must keep.
#[test]
fn dwg_keeps_the_builtin_font_of_a_text_style() {
    let mut d = Drawing::new_metric();
    d.text_styles.push(TextStyle { name: "Notes".into(), font: "romans.shx".into(), ..TextStyle::default() });
    let back = through_dwg(&d);
    let font = |n: &str| back.text_styles.iter().find(|s| s.name == n).map(|s| s.font.clone());
    assert_eq!(font("Standard").as_deref(), Some("Kition CAD Stroke"));
    assert_eq!(font("Notes").as_deref(), Some("romans.shx"));
}

/// An associative hatch stays associative through DWG.
#[test]
fn dwg_keeps_hatch_associativity() {
    let mut d = Drawing::new_metric();
    let square = |x: f64| HatchLoop {
        vertices: [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
            .iter()
            .map(|&(a, b)| PolyVertex { p: Vec2::new(a + x, b), ..PolyVertex::default() })
            .collect(),
        outer: true,
    };
    let hatch = |associative: bool, x: f64| {
        EntityKind::Hatch(Hatch {
            pattern: "SOLID".into(),
            solid: true,
            loops: vec![square(x)],
            scale: 1.0,
            angle: 0.0,
            associative,
            style: 0,
            elevation: 0.0,
            gradient: None,
            origin: Vec2::ZERO,
            background: None,
            pattern_lines: vec![],
        })
    };
    let assoc = d.add(&Space::Model, Common::default(), hatch(true, 0.0)).unwrap();
    let plain = d.add(&Space::Model, Common::default(), hatch(false, 20.0)).unwrap();
    let back = through_dwg(&d);
    let associative = |h| match &back.entity(h).unwrap().kind {
        EntityKind::Hatch(x) => x.associative,
        k => panic!("not a hatch: {k:?}"),
    };
    assert!(associative(assoc));
    assert!(!associative(plain));
}

/// A drawing with every property, as a DXF's header has them.
fn with_properties(set: &[(&str, &str)]) -> Drawing {
    let mut d = Drawing::new_metric();
    for (name, text) in set {
        d.header.set_str(name, text);
    }
    d
}

/// The drawing properties: the eight that have a header variable, and the custom ones in their order,
/// with letters the code page does not have, an empty value, a name twice, line breaks and carets as a
/// DXF has them, and text that reads like an escape.
#[test]
fn dwg_keeps_the_drawing_properties() {
    let set = [
        ("TITLE", "Lageplan S\u{fc}d"),
        ("SUBJECT", "\u{603b}\u{5e73}\u{9762}\u{56fe} \u{1f600}"),
        ("AUTHOR", "Ann"),
        ("KEYWORDS", "site, north"),
        ("COMMENTS", "First line^M^Jsecond, 2^3^@^@"),
        ("LASTSAVEDBY", "Ben"),
        ("REVISIONNUMBER", "7"),
        ("HYPERLINKBASE", "https://example.com/\\U+0041/"),
        ("CUSTOMPROPERTYTAG1", "Project"),
        ("CUSTOMPROPERTY1", "\\M+5BDA8 \u{5efa}"),
        ("CUSTOMPROPERTYTAG2", "Client"),
        ("CUSTOMPROPERTY2", ""),
        ("CUSTOMPROPERTYTAG3", "Project"),
        ("CUSTOMPROPERTY3", "North wing"),
    ];
    let d = with_properties(&set);
    let once = through_dwg(&d);
    let twice = through_dwg(&once);
    for (round, back) in [("once", &once), ("twice", &twice)] {
        for (name, text) in set {
            assert_eq!(back.header.str(name, "(none)"), text, "{round}: ${name}");
        }
        assert!(back.header.get("CUSTOMPROPERTYTAG4").is_none(), "{round}");
    }
    // Nobody filled one in: the DWG has them empty, and the drawing has none.
    let plain = through_dwg(&Drawing::new_metric());
    assert!(set.iter().all(|(name, _)| plain.header.get(name).is_none()), "{:?}", plain.header);
}

/// When the drawing was made and last saved, and how long it was edited.
#[test]
fn dwg_keeps_the_times_of_the_drawing() {
    let mut d = Drawing::new_metric();
    for (name, days) in [("TDUCREATE", 2_461_000.25), ("TDUUPDATE", 2_461_040.75), ("TDINDWG", 1.5)] {
        d.header.set_f64(name, days);
    }
    let back = through_dwg(&d);
    for (name, days) in [("TDUCREATE", 2_461_000.25), ("TDUUPDATE", 2_461_040.75), ("TDINDWG", 1.5)] {
        let got = back.header.f64(name, 0.0);
        assert!((got - days).abs() < 1e-6, "${name} came back as {got}");
    }
}

/// A caret comes back as it was, alone or with what follows it. A line break that is one itself comes back
/// as `^J`, and `^ ` as the caret it is where that reads the same: both are told, once.
#[test]
fn dwg_keeps_the_carets_of_a_property() {
    let told = |what: &str| format!("characters of {what} that read back another way (control characters, spaces after ^)");
    for (text, read, changed) in [
        ("2^3", "2^3", 0),
        ("2^ 3", "2^3", 1),
        ("^", "^", 0),
        ("^ ", "^", 1),
        ("^J", "^J", 0),
        ("^ J", "^ J", 0),
        ("one\ntwo", "one^Jtwo", 1),
        ("^^^ ^ ^", "^^^ ^ ^", 0),
        ("^^^^", "^^^^", 0),
    ] {
        let d = with_properties(&[("TITLE", text), ("CUSTOMPROPERTYTAG1", "Formula"), ("CUSTOMPROPERTY1", text)]);
        let back = through_dwg(&d);
        for name in ["TITLE", "CUSTOMPROPERTY1"] {
            assert_eq!(back.header.str(name, "(none)"), read, "{name} {text:?}");
        }
        let lost: Vec<(String, usize)> = kition_cad_io::properties_not_in_dwg(&d).into_iter().collect();
        let expected = [(told("TITLE"), changed), (told("the custom property Formula"), changed)];
        assert_eq!(lost, if changed == 0 { &[][..] } else { &expected[..] }, "{text:?}");
        assert!(kition_cad_io::properties_not_in_dwg(&back).is_empty(), "{text:?}");
    }
}

/// A caret at the end of what the DWG holds of a longer property reads back without its space, whatever
/// letter followed: the byte and the space are both told.
#[test]
fn dwg_tells_the_caret_that_a_long_property_ends_with() {
    let filled = "a".repeat(65_533);
    let d = with_properties(&[("TITLE", &format!("{filled}^ J"))]);
    let told: Vec<(String, usize)> = kition_cad_io::properties_not_in_dwg(&d).into_iter().collect();
    let changed = "characters of TITLE that read back another way (control characters, spaces after ^)";
    assert_eq!(told, [("bytes of TITLE".to_owned(), 1), (changed.to_owned(), 1)]);
    assert!(through_dwg(&d).header.str("TITLE", "") == format!("{filled}^"));
}

/// A drawing may hold a property as a number: a DXF and a DWG have its text.
#[test]
fn a_property_held_as_a_number_is_saved() {
    let mut d =
        with_properties(&[("CUSTOMPROPERTYTAG1", "Job"), ("CUSTOMPROPERTYTAG2", "Scale"), ("CUSTOMPROPERTY3", "low"), ("CUSTOMPROPERTY4", "high")]);
    d.header.set_f64("CUSTOMPROPERTYTAG3", -0.0);
    d.header.set_f64("CUSTOMPROPERTYTAG4", 0.0);
    d.header.set_i64("TITLE", 2026);
    d.header.set_f64("REVISIONNUMBER", 7.5);
    d.header.set_i64("CUSTOMPROPERTY1", 12);
    d.header.set_f64("CUSTOMPROPERTY2", 0.25);
    let dxf = kition_cad_io::write(&d, "x.dxf").unwrap();
    for back in [through_dwg(&d), kition_cad_io::read(&dxf, "x.dxf").unwrap()] {
        for (name, text) in [
            ("TITLE", "2026"),
            ("REVISIONNUMBER", "7.5"),
            ("CUSTOMPROPERTY1", "12"),
            ("CUSTOMPROPERTY2", "0.25"),
            ("CUSTOMPROPERTYTAG3", "-0"),
            ("CUSTOMPROPERTYTAG4", "0"),
        ] {
            assert_eq!(back.header.str(name, "(none)"), text, "{name}");
        }
    }
}

/// A file has a custom property by its number, which a drawing may hold with a zero before it: one value,
/// also of a drawing that holds both.
#[test]
fn a_custom_property_is_saved_by_its_number() {
    let zero = [("CUSTOMPROPERTYTAG01", "Job"), ("CUSTOMPROPERTY01", "new")];
    let both = [("CUSTOMPROPERTYTAG01", "Job"), ("CUSTOMPROPERTY1", "old"), ("CUSTOMPROPERTY01", "new")];
    for (d, text) in [(with_properties(&zero), "new"), (with_properties(&both), "old")] {
        let dxf = kition_cad_io::write(&d, "x.dxf").unwrap();
        for back in [through_dwg(&d), kition_cad_io::read(&dxf, "x.dxf").unwrap()] {
            for (name, text) in [("CUSTOMPROPERTYTAG1", "Job"), ("CUSTOMPROPERTY1", text), ("CUSTOMPROPERTYTAG2", "(none)")] {
                assert_eq!(back.header.str(name, "(none)"), text, "{name}");
            }
        }
    }
}

/// A DWG holds 65534 bytes of a property: of a longer one the beginning, and what follows it is whole.
/// What is told is what the DWG goes without, also where a text takes more bytes than it has letters.
#[test]
fn dwg_shortens_a_property_longer_than_it_holds() {
    let long = "\u{56fe}".repeat(10_000);
    let filled = "a".repeat(65_528);
    let escape = format!("{filled}\\U+0041");
    let d = with_properties(&[("TITLE", &escape), ("HYPERLINKBASE", &long), ("CUSTOMPROPERTYTAG1", "Project"), ("CUSTOMPROPERTY1", "North wing")]);
    let told: Vec<(String, usize)> = kition_cad_io::properties_not_in_dwg(&d).into_iter().collect();
    assert_eq!(told, [("bytes of HYPERLINKBASE".to_owned(), 4_466), ("bytes of TITLE".to_owned(), 13)]);
    let back = through_dwg(&d);
    assert!(back.header.str("TITLE", "") == filled);
    assert!(back.header.str("HYPERLINKBASE", "") == "\u{56fe}".repeat(9_362));
    assert_eq!(back.header.str("CUSTOMPROPERTY1", ""), "North wing");
    assert!(kition_cad_io::properties_not_in_dwg(&back).is_empty());
}

/// The size limit of a conversion counts all of the DXF, its properties too.
#[test]
fn the_properties_count_for_the_size_limit_of_a_dwg() {
    let d = with_properties(&[("COMMENTS", &"a".repeat(60_000))]);
    let dwg = kition_cad_io::write(&d, "x.dwg").unwrap();
    let all = kition_cad_dwg::dwg_to_dxf(&dwg).unwrap().len();
    let within = |max_dxf_bytes| kition_cad_dwg::dwg_to_dxf_with(&dwg, kition_cad_dwg::Limits { max_dxf_bytes, ..kition_cad_dwg::Limits::DEFAULT });
    assert_eq!(within(all).unwrap().len(), all);
    let error = within(all - 1).unwrap_err();
    assert!(error.contains("of drawing data (the limit)"), "{error}");
}
