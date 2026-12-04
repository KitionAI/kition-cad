//! The Kition document a DXF belongs to: its id in an XRECORD stored under
//! `KITION_CAD_DOCUMENT` in the named object dictionary (other programs keep or ignore it), so a
//! copied or renamed file is still the same document. Written by every DXF save that is given an
//! id ([`crate::write_identified`]); a file another program wrote carries none.

use kition_cad_dxf::{Tag, records, sections};

use crate::{IoError, Result};

/// Named-object-dictionary key of the document id XRECORD.
pub(crate) const DOCUMENT_KEY: &str = "KITION_CAD_DOCUMENT";

/// The longest id read back (a document id is a UUID); anything longer is not one of ours.
const MAX_ID: usize = 64;

/// Whether `id` can be a document id: short, letters, digits and dashes only.
pub(crate) fn plausible(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The XRECORD's handle (upper case) the dictionaries of `objects` name `KITION_CAD_DOCUMENT`.
fn record_handle(objects: &[(String, Vec<Tag>)]) -> Option<String> {
    for (_, tags) in objects.iter().filter(|(k, _)| k == "DICTIONARY") {
        let mut it = tags.iter();
        while let Some(t) = it.next() {
            if t.code == 3 && t.str() == DOCUMENT_KEY {
                return it.find(|n| n.code == 350 || n.code == 360).map(|n| n.str().trim().to_ascii_uppercase());
            }
        }
    }
    None
}

/// Index (into `tags`) of the `0 XRECORD` that starts the record with handle `handle`.
fn record_start(tags: &[Tag], handle: &str) -> Option<usize> {
    let objects = tags.iter().position(|t| t.code == 2 && t.str() == "OBJECTS")?;
    let mut i = objects;
    while i < tags.len() {
        if tags.get(i).is_some_and(|t| t.code == 0 && t.str() == "XRECORD")
            && tags.get(i + 1).is_some_and(|t| t.code == 5 && t.str().trim().eq_ignore_ascii_case(handle))
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The document id a DXF carries; `None` for a file without one (another program's, an empty
/// file, a DWG) or one that doesn't read.
pub fn doc_id(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || kition_cad_dwg::is_dwg(bytes) {
        return None;
    }
    let tags = kition_cad_dxf::parse(bytes).ok()?;
    let objects = sections(&tags).into_iter().find(|s| s.name == "OBJECTS")?;
    let objects = records(&objects.tags);
    let handle = record_handle(&objects)?;
    let (_, record) =
        objects.iter().find(|(k, t)| k == "XRECORD" && t.iter().any(|g| g.code == 5 && g.str().trim().eq_ignore_ascii_case(&handle)))?;
    let id: String = record.iter().filter(|t| t.code == 1).map(Tag::str).collect();
    plausible(&id).then_some(id)
}

/// `bytes` (a DXF that carries a document id) carrying `id` instead, everything else as it was
/// (`file.fork`). The file is written again as ASCII DXF. A file that carries no id is refused.
pub fn with_doc_id(bytes: &[u8], id: &str) -> Result<Vec<u8>> {
    if !plausible(id) {
        return Err(IoError::Format(format!("`{id}` is not a document id")));
    }
    let no_id = || IoError::Format("the DXF carries no document id".into());
    if kition_cad_dwg::is_dwg(bytes) {
        return Err(no_id());
    }
    let mut tags = kition_cad_dxf::parse(bytes).map_err(|e| IoError::Format(e.to_string()))?;
    let handle = {
        let objects = sections(&tags).into_iter().find(|s| s.name == "OBJECTS").ok_or_else(no_id)?;
        record_handle(&records(&objects.tags)).ok_or_else(no_id)?
    };
    let start = record_start(&tags, &handle).ok_or_else(no_id)?;
    let end = tags.iter().skip(start + 1).position(|t| t.code == 0).map_or(tags.len(), |n| start + 1 + n);
    // The record's text groups become the one id.
    let tail = tags.split_off(end);
    let record: Vec<Tag> = tags.split_off(start).into_iter().filter(|t| t.code != 1).collect();
    tags.extend(record);
    tags.push(Tag::s(1, id));
    tags.extend(tail);
    Ok(kition_cad_dxf::write_ascii(&tags).into_bytes())
}
