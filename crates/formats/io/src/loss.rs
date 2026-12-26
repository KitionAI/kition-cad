//! What a DXF and the drawing read from it do not share: what of the file the drawing lacks
//! ([`unread`]), and what of it no DXF this crate writes has ([`not_kept`]). A save in place loses
//! both, so whoever saves asks first.

use std::collections::{BTreeSet, HashMap};

use kition_cad_doc::{Drawing, EntityKind};
use kition_cad_dxf::{Section, Tag, TextDoubt};

use crate::dxf_ext;

/// One thing a save over the file would leave out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    /// What it is, for a caller that words it itself (the editor).
    pub kind: &'static str,
    /// The names that tell it apart (a code page, a release, applications, object types), as one
    /// text; empty when the kind says it all.
    pub name: String,
    /// How many there are, where that is a number.
    pub count: usize,
    /// The same in words.
    pub text: String,
}

/// Several of them as one phrase.
pub fn list(losses: &[Loss]) -> String {
    losses.iter().map(|loss| loss.text.as_str()).collect::<Vec<_>>().join("; ")
}

/// How many names one loss tells.
const TOLD: usize = 6;

/// Some names as one text, at most [`TOLD`] of them.
fn names(all: &BTreeSet<String>) -> String {
    let told: Vec<&str> = all.iter().take(TOLD).map(String::as_str).collect();
    let more = all.len().saturating_sub(TOLD);
    if more == 0 { told.join(", ") } else { format!("{} and {more} more", told.join(", ")) }
}

/// `one` for a single thing, else `many` with the count before it.
fn counted(count: usize, one: &str, many: &str) -> String {
    if count == 1 { one.to_owned() } else { format!("{count} {many}") }
}

/// Every record of a section: its type and its groups.
fn records(section: &Section) -> impl Iterator<Item = (String, &[Tag])> {
    let starts: Vec<usize> = section.tags.iter().enumerate().filter(|(_, t)| t.code == 0).map(|(i, _)| i).collect();
    let ends = starts.iter().skip(1).copied().chain([section.tags.len()]).collect::<Vec<_>>();
    starts.into_iter().zip(ends).filter_map(|(start, end)| {
        let (first, rest) = section.tags.get(start..end)?.split_first()?;
        Some((first.str(), rest))
    })
}

/// What the file holds and its drawing does not, or not for certain: text whose code page is not
/// known, the heights of a spline, which the drawing holds in the plane z = 0, the curved edges of a
/// hatch past the points it holds, and the cells of a table past those it is read with.
pub(crate) fn unread(sections: &[Section], doubt: Option<&TextDoubt>) -> Vec<Loss> {
    let mut lost = Vec::new();
    let told = |kind, name: &str, text: String| Loss { kind, name: name.to_owned(), count: 0, text };
    match doubt {
        Some(TextDoubt::UnknownCodePage(page)) => {
            lost.push(told("codePage", page, format!("its text, which is in the code page {page}, one Kition CAD does not know")));
        }
        Some(TextDoubt::NoCodePage) => lost.push(told("noCodePage", "", "its text, because the file does not say which code page it is in".into())),
        Some(TextDoubt::InvalidBytes(encoding)) => {
            lost.push(told("invalidText", encoding, format!("some of its text, whose bytes are not valid {encoding}")));
        }
        None => {}
    }
    // Points and end tangents: control (30), fit (31), start (32) and end (33).
    let raised = |tags: &[Tag]| tags.iter().any(|t| (30..=33).contains(&t.code) && t.f64().abs() > 1e-9);
    let (mut flat, mut edges, mut tables, mut sizes) = (0, 0, 0, BTreeSet::new());
    for (kind, tags) in sections.iter().filter(|s| s.name != "OBJECTS").flat_map(records) {
        match kind.as_str() {
            "SPLINE" => flat += usize::from(raised(tags)),
            "HATCH" => edges += crate::dxf_read::curve_segments(tags).values().filter(|segments| **segments == 0).count(),
            "ACAD_TABLE" => {
                if let Some((rows, columns)) = crate::dxf_read::table_cut(tags) {
                    tables += 1;
                    sizes.insert(format!("{rows} rows by {columns} columns"));
                }
            }
            _ => {}
        }
    }
    if flat > 0 {
        let text = counted(flat, "the height of a spline, which Kition CAD holds flat", "splines' heights, which Kition CAD holds flat");
        lost.push(Loss { kind: "flatSpline", name: String::new(), count: flat, text });
    }
    if edges > 0 {
        let text = counted(edges, "a curved edge of a hatch", "curved edges of hatches");
        lost.push(Loss { kind: "hatchEdges", name: String::new(), count: edges, text: format!("{text}, more than Kition CAD holds in one hatch") });
    }
    if tables > 0 {
        let name = names(&sizes);
        let text = format!("{} ({name})", counted(tables, "cells of a table", "tables' cells"));
        lost.push(Loss { kind: "tableCells", name, count: tables, text });
    }
    lost
}

/// The objects a DXF of ours has, each written from the drawing.
const OBJECTS: &[&str] = &[
    "DICTIONARY",
    "ACDBDICTIONARYWDFLT",
    "ACDBPLACEHOLDER",
    "LAYOUT",
    "TABLESTYLE",
    "MLEADERSTYLE",
    "GROUP",
    "DIMASSOC",
    "IMAGEDEF",
    "IMAGEDEF_REACTOR",
    "RASTERVARIABLES",
];

/// Whether the drawing holds the extended data (`data`) that a record of `kind` has of `app`, so that
/// a DXF of ours has it again: our own, and what the writer makes of a dimension's overrides, a
/// layer's properties and a style's.
fn held(kind: &str, app: &str, data: &[Tag]) -> bool {
    let of = |known: &str| app.eq_ignore_ascii_case(known);
    match kind {
        _ if of(dxf_ext::APP) || of(dxf_ext::RECORD_ID_APP) => true,
        "DIMENSION" => of("ACAD") && dxf_ext::only_overrides(data),
        "LAYER" => of(dxf_ext::LAYER_TRANSPARENCY_APP) || of(dxf_ext::LAYER_DESCRIPTION_APP),
        "STYLE" | "DIMSTYLE" => of("AcadAnnotative"),
        _ => false,
    }
}

/// Entities whose geometry a file of R2013 or later holds outside the entity, in `ACDSDATA`.
fn is_solid(kind: &str) -> bool {
    matches!(kind, "3DSOLID" | "REGION" | "BODY") || kind.ends_with("SURFACE")
}

/// What of the file a DXF written from its drawing goes without: a later release than the one this
/// crate writes, solids whose geometry is outside their entity, the height of wipeouts (the drawing
/// has them flat, and they hide the same in plan) and the boundary that is switched off on one, which
/// hides all of its image, dimension settings the drawing has no field for,
/// objects, extended data and classes. `by_handle` has the names of the file's block records.
pub(crate) fn not_kept(sections: &[Section], drawing: &Drawing, by_handle: &HashMap<String, String>) -> Vec<Loss> {
    let mut lost = Vec::new();
    let section = |name: &str| sections.iter().find(|s| s.name == name);
    let release = drawing.header.str("ACADVER", "");
    if release.as_str() > crate::dxf_write::RELEASE {
        let year = match release.as_str() {
            "AC1018" => "R2004",
            "AC1021" => "R2007",
            "AC1024" => "R2010",
            "AC1027" => "R2013",
            "AC1032" => "R2018",
            other => other,
        };
        lost.push(Loss { kind: "release", name: year.to_owned(), count: 0, text: format!("the release {year} (the file is written as R2000)") });
    }
    // The types of entities the drawing keeps with every group they came with.
    let stores = [&drawing.model].into_iter().chain(drawing.layouts.iter().map(|l| &l.entities)).chain(drawing.blocks.values().map(|b| &b.entities));
    let mut whole: BTreeSet<String> = BTreeSet::new();
    let mut solids = 0;
    for entity in stores.flat_map(|store| store.iter()) {
        if let EntityKind::Unknown(unknown) = &entity.kind {
            whole.insert(unknown.dxf_type.clone());
            solids += usize::from(is_solid(&unknown.dxf_type));
        }
    }
    if solids > 0 && section("ACDSDATA").is_some() {
        let text = counted(solids, "the geometry of a solid", "solids' geometry");
        lost.push(Loss { kind: "solids", name: String::new(), count: solids, text });
    }
    let entries: HashMap<String, String> = section("OBJECTS").map(|s| dxf_ext::dictionary_names(&s.tags)).unwrap_or_default();
    let ours = |tags: &[Tag]| {
        let handle = tags.iter().find(|t| t.code == 5).map(|t| t.str().trim().to_ascii_uppercase()).unwrap_or_default();
        entries.get(&handle).is_some_and(|name| name.starts_with(dxf_ext::APP))
    };
    let (mut objects, mut kinds, mut apps, mut classes) = (0, BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // The header has the settings for new dimensions: the current style's, and what overrides them.
    let mut settings: BTreeSet<String> = section("HEADER").map(|s| dxf_ext::header_settings_without_field(&s.tags).collect()).unwrap_or_default();
    let (mut raised, mut switched_off) = (0, 0);
    for s in sections {
        for (kind, tags) in records(s) {
            match s.name.as_str() {
                "CLASSES" if kind == "CLASS" => {
                    let name = tags.iter().find(|t| t.code == 1).map(Tag::str).unwrap_or_default();
                    if !crate::dxf_write::CLASSES.iter().any(|class| class.0 == name) {
                        classes.insert(name);
                    }
                    continue;
                }
                "OBJECTS" if !OBJECTS.contains(&kind.as_str()) && !(kind == "XRECORD" && ours(tags)) => {
                    objects += 1;
                    kinds.insert(kind);
                    continue;
                }
                "TABLES" | "BLOCKS" | "ENTITIES" | "OBJECTS" => {}
                _ => continue,
            }
            match kind.as_str() {
                "DIMSTYLE" => {
                    let has = |name: &str| drawing.blocks.keys().any(|block| block.eq_ignore_ascii_case(name));
                    let arrows = dxf_ext::arrows_not_kept(tags, &release, &dxf_ext::Blocks { has: &has, by_handle });
                    settings.extend(dxf_ext::settings_without_field(tags).chain(arrows).map(str::to_owned));
                }
                // The corner (30) and the two sides (31, 32) of its image.
                "WIPEOUT" => {
                    raised += usize::from(tags.iter().any(|t| (30..=32).contains(&t.code) && t.f64().abs() > 1e-9));
                    switched_off += usize::from(crate::dxf_read::wipeout_outline(tags).1);
                }
                _ => {}
            }
            if !whole.contains(&kind) {
                for (at, tag) in tags.iter().enumerate().filter(|(_, tag)| tag.code == 1001) {
                    let app = tag.str();
                    let data = tags.get(at + 1..).unwrap_or_default().split(|tag| tag.code == 1001).next().unwrap_or_default();
                    if !held(&kind, app.trim(), data) {
                        apps.insert(app);
                    }
                }
            }
        }
    }
    if raised > 0 {
        let text = counted(raised, "the height of a wipeout", "wipeouts' heights");
        lost.push(Loss { kind: "flatWipeout", name: String::new(), count: raised, text });
    }
    if switched_off > 0 {
        let text = counted(switched_off, "the boundary that is switched off on a wipeout", "boundaries that are switched off on wipeouts");
        lost.push(Loss { kind: "wipeoutBoundary", name: String::new(), count: switched_off, text });
    }
    if objects > 0 {
        let name = names(&kinds);
        let text = format!("{} ({name})", counted(objects, "an object", "objects"));
        lost.push(Loss { kind: "objects", name, count: objects, text });
    }
    for (kind, all, what) in
        [("dimStyles", &settings, "the dimension style settings"), ("xdata", &apps, "the extended data of"), ("classes", &classes, "the classes")]
    {
        if !all.is_empty() {
            let name = names(all);
            lost.push(Loss { kind, text: format!("{what} {name}"), name, count: all.len() });
        }
    }
    lost
}
