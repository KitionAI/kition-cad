//! What a DXF holds that [`crate::write`] does not keep: other applications' XDATA, the records
//! they put in the named object dictionary and in extension dictionaries, and custom drawing
//! properties. AutoCAD's own data is left out of the answer.

use std::collections::BTreeMap;

use kition_cad_doc::Drawing;
use kition_cad_dxf::{Tag, records, sections};

/// How many names of each kind [`not_kept`] lists.
const LISTED: usize = 8;
/// How much of a name it shows: names are whatever the file holds.
const NAME_CHARS: usize = 64;

/// Names of one kind, each with how often the file holds it.
type Names = BTreeMap<String, usize>;

/// Another application's data in a DXF.
#[derive(Default)]
struct Foreign {
    /// Applications with XDATA, counting the objects that have it.
    xdata: Names,
    /// Entries of the named object dictionary and of extension dictionaries.
    records: Names,
    /// Custom drawing properties.
    properties: Names,
}

impl Foreign {
    fn is_empty(&self) -> bool {
        self.xdata.is_empty() && self.records.is_empty() && self.properties.is_empty()
    }
}

/// Whether `name` is AutoCAD's or Kition CAD's own.
fn own(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["ACAD", "ACDB", "ACCM", "ACAEC", "KITION"].iter().any(|prefix| name.starts_with(prefix))
}

fn count(names: &mut Names, name: String) {
    let n = names.entry(name).or_default();
    *n = n.saturating_add(1);
}

fn foreign(tags: &[Tag]) -> Foreign {
    let mut found = Foreign::default();
    let mut dictionaries: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // The dictionaries the answer reads the entries of: the named object dictionary (the first
    // of OBJECTS) and the extension dictionaries.
    let mut read: Vec<String> = Vec::new();
    let handle = |value: String| value.trim().to_ascii_uppercase();
    for section in sections(tags) {
        if section.name == "HEADER" {
            let mut variable = String::new();
            for tag in &section.tags {
                if tag.code == 9 {
                    variable = tag.str();
                } else if tag.code == 1 && variable == "$CUSTOMPROPERTYTAG" {
                    count(&mut found.properties, tag.str());
                }
            }
            continue;
        }
        let mut root = section.name == "OBJECTS";
        for (kind, record) in records(&section.tags) {
            let mut apps: Vec<String> = record.iter().filter(|t| t.code == 1001).map(Tag::str).filter(|app| !own(app)).collect();
            apps.sort();
            apps.dedup();
            for app in apps {
                count(&mut found.xdata, app);
            }
            if let Some(at) = record.iter().position(|t| t.code == 102 && t.str().trim() == "{ACAD_XDICTIONARY")
                && let Some(tag) = record.get(at + 1).filter(|t| t.code == 360)
            {
                read.push(handle(tag.str()));
            }
            if kind == "DICTIONARY" {
                let id = record.iter().find(|t| t.code == 5).map(|t| handle(t.str())).unwrap_or_default();
                if root {
                    read.push(id.clone());
                    root = false;
                }
                dictionaries.insert(id, record.iter().filter(|t| t.code == 3).map(Tag::str).collect());
            }
        }
    }
    for id in read {
        for name in dictionaries.remove(&id).unwrap_or_default() {
            if !own(&name) {
                count(&mut found.records, name);
            }
        }
    }
    found
}

/// The names of `had` that `has` holds less often, as a list; `None` when it holds them all.
fn missing(had: &Names, has: &Names) -> Option<String> {
    let lost: Vec<String> = had
        .iter()
        .filter(|(name, n)| has.get(*name).copied().unwrap_or(0) < **n)
        .map(|(name, _)| name.chars().filter(|c| !c.is_control()).take(NAME_CHARS).collect())
        .collect();
    let more = lost.len().saturating_sub(LISTED);
    let listed = lost.into_iter().take(LISTED).collect::<Vec<_>>().join(", ");
    match more {
        0 if listed.is_empty() => None,
        0 => Some(listed),
        _ => Some(format!("{listed} and {more} more")),
    }
}

/// What the DXF `bytes`, read as `drawing`, holds that writing the drawing does not keep, in
/// words; `None` when there is nothing to lose, or `bytes` are not a DXF.
pub fn not_kept(bytes: &[u8], drawing: &Drawing) -> Option<String> {
    let had = foreign(&kition_cad_dxf::parse(bytes).ok()?);
    if had.is_empty() {
        return None;
    }
    // Compared with what is written: an object Kition CAD does not know keeps its XDATA.
    let has = foreign(&kition_cad_dxf::parse(crate::dxf_write::write(drawing).as_bytes()).ok()?);
    let kinds = [
        ("XDATA of", missing(&had.xdata, &has.xdata)),
        ("named records", missing(&had.records, &has.records)),
        ("custom drawing properties", missing(&had.properties, &has.properties)),
    ];
    let lost: Vec<String> = kinds.into_iter().filter_map(|(kind, names)| names.map(|names| format!("{kind} {names}"))).collect();
    (!lost.is_empty()).then(|| lost.join("; "))
}
