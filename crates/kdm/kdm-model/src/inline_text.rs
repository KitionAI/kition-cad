//! Older checkpoints store a label inside the geometry register. Keep those
//! original characters in place: seeding the new text field on first input
//! would insert two copies of the original when two editors type at once.
//! New characters use ordinary KDM text operations, marked with the gap in the
//! original where they belong. A map records deletions of original characters.
use crate::{KdmResult, source::Source};
use kition_kit::kdm::{ObjectId, Tx};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

struct Letter {
    value: char,
    gap: usize,
    inserted: Option<usize>,
}

fn letters(src: &impl Source, id: &ObjectId, original: &str) -> KdmResult<Vec<Letter>> {
    let deleted: BTreeSet<_> = src.entries(id, "removedText")?.into_iter().filter_map(|(key, _)| key.parse::<usize>().ok()).collect();
    let mut additions = BTreeMap::<usize, Vec<Letter>>::new();
    let mut index = 0;
    let length = original.chars().count();
    for run in src.runs(id, "text")? {
        let gap = run.attributes.get("originalOffset").and_then(|v| v.as_u64()).and_then(|v| usize::try_from(v).ok()).unwrap_or(length).min(length);
        for value in run.insert.chars() {
            additions.entry(gap).or_default().push(Letter { value, gap, inserted: Some(index) });
            index += 1;
        }
    }
    let mut result = Vec::new();
    for (gap, c) in original.chars().map(Some).chain(std::iter::once(None)).enumerate() {
        result.extend(additions.remove(&gap).into_iter().flatten());
        if let Some(value) = c
            && !deleted.contains(&gap)
        {
            result.push(Letter { value, gap, inserted: None });
        }
    }
    Ok(result)
}

pub(crate) fn read(src: &impl Source, id: &ObjectId, base: &str) -> KdmResult<String> {
    Ok(letters(src, id, base)?.iter().map(|c| c.value).collect())
}

pub(crate) fn write(tx: &mut Tx<'_>, id: &ObjectId, base: &str, now: &str) -> KdmResult<()> {
    let before = read(tx, id, base)?;
    for edit in kition_kit::session::diff_text(&before, now).iter().rev() {
        let current = letters(tx, id, base)?;
        let next = current.get(edit.index);
        let gap = next.map_or_else(|| base.chars().count(), |c| c.gap);
        let at_end = tx.text_len(id, "text")?;
        let mut position = next
            .and_then(|c| c.inserted)
            .or_else(|| current.iter().rev().find(|c| c.gap == gap && c.inserted.is_some()).and_then(|c| c.inserted).map(|i| i + 1))
            .unwrap_or(at_end);
        let mut remove = Vec::new();
        for c in current.iter().skip(edit.index).take(edit.delete) {
            if let Some(i) = c.inserted {
                remove.push(i);
            } else {
                tx.map_set(id, "removedText", &c.gap.to_string(), json!(true))?;
            }
        }
        remove.sort_unstable();
        for i in remove.into_iter().rev() {
            tx.text_delete(id, "text", i, 1)?;
            if i < position {
                position -= 1;
            }
        }
        if !edit.insert.is_empty() {
            tx.text_insert(id, "text", position, &edit.insert)?;
            tx.text_mark(id, "text", position, position + edit.insert.chars().count(), "originalOffset", json!(gap))?;
        }
    }
    Ok(())
}
