//! The `.kcad` file, Kition CAD's own drawing file: the Kition document file of `KitModel` M25 to
//! M27, read and written by kition-sdk's `kition-container` for this kit's format ([`CAD`]). A ZIP
//! whose entries are, in this order,
//!
//! | Entry | Compression | Content |
//! | --- | --- | --- |
//! | `mimetype` | STORE, first, no extra field | the ASCII bytes `application/vnd.kition.cad+zip` |
//! | `meta.json` | DEFLATE | [`Meta`] |
//! | `content.json` | DEFLATE (level 6) | the document's content: the KDM content encoding (kition-sdk data model 7.4), its state and nothing else |
//!
//! The file holds no asset bytes (a drawing references none: a raster image and an external
//! reference are links to other files of the workspace), and a copy sent to someone else is
//! packed by the host. The file holds no history (kition-sdk data model 7.3, rule M16b): no change
//! log, no deleted content, no person's or agent's origin. The history lives in the host's history
//! store. Any other entry with a safe name is kept byte for byte and written back
//! ([`Container::extra`]). This crate knows bytes only: what `content.json` holds is the KDM's
//! business (`kdm-model`'s `file` opens it).
//!
//! The reader refuses, opening nothing and never panicking, by name: `not-a-drawing`
//! ([`ContainerError::NotOurs`]: no `mimetype` first entry naming the drawing's media type, or a
//! `meta.json` naming another format), `damaged` ([`ContainerError::Damaged`]: a missing part, an
//! unsafe or duplicate entry name, encryption, ZIP64, a limit broken) and `newer-version`
//! ([`ContainerError::TooNew`]: a newer `formatVersion`).

pub use kition_container::{Container, ContainerError, FORMAT_VERSION, Format, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_META_RATIO, MAX_TOTAL_BYTES, Meta};

/// The `.kcad` file's media type (its stored `mimetype` entry).
pub const MIME: &str = "application/vnd.kition.cad+zip";
/// `meta.json`'s `format`.
pub const FORMAT: &str = "kition.cad";

/// Kition CAD's file format.
pub const CAD: Format =
    Format { media_type: MIME, name: FORMAT, kit: "kit.cad", product: "Kition CAD", not_ours: "not-a-drawing", too_new: "newer-version" };

/// Whether `bytes` start like a `.kcad` file (a ZIP whose first entry is the stored `mimetype`
/// naming the drawing's media type), without unzipping.
pub fn is_container(bytes: &[u8]) -> bool {
    CAD.is_container(bytes)
}

/// Reads a `.kcad` file's parts. Never writes, never panics on bad input.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    CAD.read(bytes)
}

/// Writes a `.kcad` file: the entries in the order of the crate docs, unknown entries last.
/// `meta.format`, `meta.formatVersion` and `meta.kit` are set here. The same parts give the same
/// bytes (no entry carries a time).
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    CAD.write(container)
}

#[cfg(test)]
mod tests;
