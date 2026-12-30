//! File menu: new, close, switching drawings. Open/save of DWG/DXF go through the io layer,
//! registered by the host (desktop/CLI) via [`crate::cmd::file::set_io`]. On the web, where there is
//! no file system, saved files reach the user through the host's [`crate::cmd::file::set_deliver`].

use std::collections::BTreeMap;
use std::sync::OnceLock;

use kition_cad_doc::Drawing;
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

/// File format hooks (installed by the app so the engine stays I/O-agnostic and wasm-safe).
pub struct IoHooks {
    /// The drawing of a file and how it differs from it: one that is not all the file holds is not
    /// saved over it ([`crate::DocState::keeps_file`]).
    pub read: fn(&[u8], &str) -> std::result::Result<kition_cad_io::FileRead, String>,
    pub write: fn(&Drawing, &str) -> std::result::Result<Vec<u8>, String>,
}

static IO: OnceLock<IoHooks> = OnceLock::new();

pub fn set_io(h: IoHooks) {
    let _ = IO.set(h);
}
pub fn io() -> Option<&'static IoHooks> {
    IO.get()
}

/// Hand finished file bytes to the user where there is no file system (the browser: a download).
/// Arguments: file name, MIME type, bytes. `Ok` only once the delivery was actually started.
pub type DeliverHook = fn(&str, &str, &[u8]) -> std::result::Result<(), String>;

static DELIVER: OnceLock<DeliverHook> = OnceLock::new();

/// Install the host's file delivery (the web app: a browser download). Saving uses it on wasm;
/// anything else that produces a file on the web (plots) can use [`deliver`] too.
pub fn set_deliver(h: DeliverHook) {
    let _ = DELIVER.set(h);
}
pub fn deliver() -> Option<DeliverHook> {
    DELIVER.get().copied()
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("file.new", "New Drawing...", run_new)
            .menu(&["File", "New Drawing..."])
            .key("Cmd+N")
            .alias(&["qnew"])
            .params("{metric?: bool (default true: millimetres and ISO-25 dimensions, as a new document; false: inches)}")
            .enabled(always)
            .noundo(),
        CommandSpec::new("file.open", "Open...", run_open)
            .menu(&["File", "Open..."])
            .key("Cmd+O")
            .params("{path} | {data: base64, name}")
            .enabled(always)
            .noundo(),
        CommandSpec::new("file.close", "Close", run_close).menu(&["File", "Close"]).key("Cmd+W").params("{index?}").noundo(),
        CommandSpec::new("file.closeAll", "Close All", run_closeall).menu(&["File", "Close All"]).enabled(always).noundo(),
        CommandSpec::new("file.save", "Save", run_save).menu(&["File", "Save"]).key("Cmd+S").alias(&["save"]).params("{path?}").noundo(),
        CommandSpec::new("file.saveAs", "Save As...", run_saveas)
            .menu(&["File", "Save As..."])
            .key("Cmd+Shift+S")
            .params("{path, format?: dxf|dwg}")
            .noundo(),
        CommandSpec::new("file.switch", "Switch Drawing", run_switch).params("{index}").enabled(always).noundo(),
        CommandSpec::new("file.bytes", "Drawing as bytes", run_bytes).params("{format?: dxf} → {data: base64}").noundo(),
    ]
}

/// A new drawing: metric, as the kit's new documents are, unless `metric` is false.
fn run_new(s: &mut Session, p: &Value) -> Result<Value> {
    let i = s.new_drawing(bool_or(p, "metric", true));
    Ok(json!({ "index": i, "title": s.docs.get(i).map(|d| d.title.clone()) }))
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

pub(crate) fn open_bytes(s: &mut Session, bytes: &[u8], name: &str, path: Option<String>) -> Result<usize> {
    let hooks = io().ok_or_else(|| bad("file.open", "file formats are not available in this build"))?;
    let file = (hooks.read)(bytes, name).map_err(|e| bad("file.open", e))?;
    open_read(s, file, &file_name(name), path)
}

/// Opens what a file was read as, with how the drawing differs from it.
pub(crate) fn open_read(s: &mut Session, file: kition_cad_io::FileRead, title: &str, path: Option<String>) -> Result<usize> {
    let i = s.open_drawing(file.drawing, title, path);
    let st = s.state_mut()?;
    (st.unread, st.not_kept) = (file.unread, file.not_kept);
    Ok(i)
}

fn run_open(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(_path) = str_param(p, "path") {
        s.files_by_path("file.open")?;
        #[cfg(not(target_arch = "wasm32"))]
        let path = _path;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let bytes = std::fs::read(path).map_err(|e| bad("file.open", format!("{path}: {e}")))?;
            let i = open_bytes(s, &bytes, path, Some(path.to_string()))?;
            return Ok(json!({ "index": i, "entities": s.docs.get(i).map(|d| d.doc.entity_count()) }));
        }
        #[cfg(target_arch = "wasm32")]
        return Err(bad("file.open", "paths are not available on the web; pass `data`"));
    }
    let data = str_param(p, "data").ok_or_else(|| bad("file.open", "`path` or `data` (base64) is required"))?;
    let bytes = base64_decode(data).ok_or_else(|| bad("file.open", "invalid base64"))?;
    let name = str_param(p, "name").unwrap_or("Drawing.dxf");
    let i = open_bytes(s, &bytes, name, None)?;
    Ok(json!({ "index": i }))
}

fn run_close(s: &mut Session, p: &Value) -> Result<Value> {
    let i = p.get("index").and_then(Value::as_u64).map(|i| i as usize).unwrap_or(s.active);
    if i >= s.docs.len() {
        return Err(bad("file.close", "no such drawing"));
    }
    s.cancel();
    s.end_command();
    s.docs.remove(i);
    if i < s.active {
        // An earlier drawing went away: the active one shifted down by one.
        s.active -= 1;
    }
    if s.active >= s.docs.len() {
        s.active = s.docs.len().saturating_sub(1);
    }
    ok()
}

fn run_closeall(s: &mut Session, _p: &Value) -> Result<Value> {
    s.cancel();
    s.end_command();
    s.docs.clear();
    s.active = 0;
    ok()
}

/// Write the drawing at `path`. What the file goes without is on the command line before it is
/// written, and in the result.
fn save_to(s: &mut Session, path: &str) -> Result<Value> {
    s.files_by_path("save")?;
    s.state()?.keeps_file(path).map_err(|e| bad("save", e))?;
    let hooks = io().ok_or_else(|| bad("save", "file formats are not available in this build"))?;
    let bytes = (hooks.write)(s.doc()?, path).map_err(|e| bad("save", e))?;
    let lost = not_saved(s.doc()?, path);
    lost.tell(s);
    let n = commit_save(s, path, &bytes, store)?;
    let mut r = saved(path, n);
    lost.list_in(&mut r);
    Ok(r)
}

/// Put saved bytes where the user gets them: natively the file at `path` (written atomically); on
/// the web, which has no file system, a browser download named after `path` via [`deliver`].
fn store(path: &str, bytes: &[u8]) -> Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let tmp = format!("{path}.kition-cad-tmp");
        std::fs::write(&tmp, bytes).map_err(|e| bad("save", format!("{path}: {e}")))?;
        std::fs::rename(&tmp, path).map_err(|e| bad("save", format!("{path}: {e}")))?;
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = file_name(path);
        let deliver = deliver().ok_or_else(|| bad("save", "saving files is not available in this build; use file.bytes"))?;
        deliver(&name, "application/octet-stream", bytes).map_err(|e| bad("save", format!("{name}: {e}")))
    }
}

/// Store the bytes, then mark the drawing saved under `path`. If storing fails the drawing keeps
/// its unsaved changes, file name and title. On the web a started download counts as saved: the
/// browser owns the file from there (we can't see whether the user keeps it), and the name stays so
/// a later QSAVE downloads the drawing again under it. An image or PDF export (SVG, PNG, PDF) only
/// stores the file: the drawing keeps its name, title and unsaved changes, so closing still asks.
fn commit_save(s: &mut Session, path: &str, bytes: &[u8], store: impl FnOnce(&str, &[u8]) -> Result<()>) -> Result<usize> {
    s.state()?;
    store(path, bytes)?;
    if !is_drawing_file(path) {
        return Ok(bytes.len());
    }
    let st = s.state_mut()?;
    st.saved = st.doc.clone();
    st.path = Some(path.to_string());
    st.title = file_name(path);
    // The drawing's file is the one just written, which holds what the drawing does.
    st.unread.clear();
    st.not_kept.clear();
    Ok(bytes.len())
}

/// The save result; on the web it also names the file the browser downloaded.
fn saved(path: &str, bytes: usize) -> Value {
    let mut r = json!({ "path": path, "bytes": bytes });
    if cfg!(target_arch = "wasm32") {
        r["download"] = json!(file_name(path));
    }
    r
}

fn run_save(s: &mut Session, p: &Value) -> Result<Value> {
    let path = match str_param(p, "path") {
        Some(p) => p.to_string(),
        None => s.state()?.path.clone().ok_or_else(|| bad("save", "drawing has no file name yet; use saveas {path}"))?,
    };
    save_to(s, &path)
}

fn run_saveas(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").ok_or_else(|| bad("file.saveAs", "`path` is required"))?.to_string();
    save_to(s, &path)
}

fn run_switch(s: &mut Session, p: &Value) -> Result<Value> {
    let i = p.get("index").and_then(Value::as_u64).ok_or_else(|| bad("file.switch", "`index` is required"))? as usize;
    if i >= s.docs.len() {
        return Err(bad("file.switch", "no such drawing"));
    }
    s.cancel();
    s.end_command();
    s.active = i;
    ok()
}

fn run_bytes(s: &mut Session, p: &Value) -> Result<Value> {
    let hooks = io().ok_or_else(|| bad("file.bytes", "file formats are not available in this build"))?;
    let fmt = str_param(p, "format").unwrap_or("dxf");
    let name = format!("drawing.{fmt}");
    let bytes = (hooks.write)(s.doc()?, &name).map_err(|e| bad("file.bytes", e))?;
    let mut r = json!({ "data": base64_encode(&bytes), "bytes": bytes.len() });
    let lost = not_saved(s.doc()?, &name);
    lost.tell(s);
    lost.list_in(&mut r);
    Ok(r)
}

/// What a drawing file goes without, counted by what it is.
#[derive(Default)]
pub(super) struct NotSaved {
    /// Entities of object types Kition CAD doesn't model (MLINE, 3DSOLID, MULTILEADER… read from other
    /// programs' files and kept in the drawing), by DXF type across model space, layouts and block
    /// definitions. A DXF writes them back with the tags they were read with; the DWG conversion can't
    /// take them.
    types: BTreeMap<String, usize>,
    /// Of the drawing properties ([`kition_cad_io::properties_not_in_dwg`],
    /// [`kition_cad_io::properties_not_in_dxf`]).
    properties: BTreeMap<String, usize>,
}

impl NotSaved {
    /// Say it on the command line.
    pub(super) fn tell(&self, s: &mut Session) {
        for (what, lost) in
            [("Not saved (Kition CAD can't write these object types yet)", &self.types), ("Not saved of the drawing properties", &self.properties)]
        {
            if !lost.is_empty() {
                let list: Vec<String> = lost.iter().map(|(t, n)| format!("{n} {t}")).collect();
                s.echo(format!("{what}: {}", list.join(", ")));
            }
        }
    }

    /// List it in a command's result: the objects by type in `notSaved`, and what is told of the drawing
    /// properties in `notSavedProperties`, as an object type may have any name.
    pub(super) fn list_in(&self, r: &mut Value) {
        let Some(o) = r.as_object_mut() else { return };
        for (field, lost) in [("notSaved", &self.types), ("notSavedProperties", &self.properties)] {
            if !lost.is_empty() {
                o.insert(field.into(), json!(lost));
            }
        }
    }
}

/// What the file `name` written from `d` goes without. An image is no save of the drawing.
pub(super) fn not_saved(d: &Drawing, name: &str) -> NotSaved {
    if !is_drawing_file(name) {
        return NotSaved::default();
    }
    if !is_dwg(name) {
        return NotSaved { properties: kition_cad_io::properties_not_in_dxf(d), ..NotSaved::default() };
    }
    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).chain(d.blocks.values().map(|b| &b.entities));
    for e in stores.flat_map(|s| s.iter()) {
        if let kition_cad_doc::EntityKind::Unknown(u) = &e.kind {
            let n = types.entry(u.dxf_type.clone()).or_insert(0);
            *n = n.saturating_add(1);
        }
    }
    NotSaved { types, properties: kition_cad_io::properties_not_in_dwg(d) }
}

/// Whether `path` is saved as a drawing (DXF, DWG) rather than exported as an image.
fn is_drawing_file(path: &str) -> bool {
    let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "dxf" | "dwg" | "")
}

/// Whether `path` is saved as a DWG (the one drawing file that leaves entities out).
fn is_dwg(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("dwg"))
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk.first().copied().unwrap_or(0), chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(B64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn active_title(s: &Session) -> String {
        s.state().unwrap().title.clone()
    }

    #[test]
    fn closing_earlier_inactive_drawing_keeps_active_drawing() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute("file.new", &json!({})).unwrap();
        s.execute("file.switch", &json!({"index": 1})).unwrap();
        assert_eq!(active_title(&s), "Drawing2");
        s.execute("file.close", &json!({"index": 0})).unwrap();
        assert_eq!(active_title(&s), "Drawing2");
        assert_eq!(s.docs.len(), 2);
    }

    /// A new drawing is metric, as the kit's new documents are; `metric: false` asks for
    /// inches.
    #[test]
    fn issue_2_new_drawings_are_metric() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        assert_eq!(s.doc().unwrap().header.i64("MEASUREMENT", 0), 1);
        assert_eq!(s.doc().unwrap().header.str("DIMSTYLE", ""), "ISO-25");
        s.execute("file.new", &json!({ "metric": false })).unwrap();
        assert_eq!(s.doc().unwrap().header.i64("MEASUREMENT", 1), 0);
    }

    #[test]
    fn closing_later_inactive_drawing_keeps_active_drawing() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute("file.new", &json!({})).unwrap();
        s.execute("file.switch", &json!({"index": 1})).unwrap();
        s.execute("file.close", &json!({"index": 2})).unwrap();
        assert_eq!(active_title(&s), "Drawing2");
    }
}

#[cfg(test)]
mod pr193_tests {
    use super::*;

    #[test]
    fn failed_store_keeps_unsaved_changes_and_delivered_save_clears_them() {
        let mut s = Session::new();
        s.cmdline("circle 4,4 1").unwrap();
        let st = s.state().unwrap();
        let title = st.title.clone();
        assert!(st.is_dirty() && st.path.is_none());

        // The file route is unavailable or fails (the web without a download): no success, still dirty.
        let failed = commit_save(&mut s, "a/Owned.dxf", b"0\nEOF\n", |_, _| Err(bad("save", "no download")));
        assert!(failed.is_err());
        let st = s.state().unwrap();
        assert!(st.is_dirty(), "a save that delivered nothing must keep the unsaved state");
        assert_eq!((st.path.as_deref(), st.title.as_str()), (None, title.as_str()));

        // The file route took the bytes (written, or a download started): saved under that name.
        let mut got = None;
        let n = commit_save(&mut s, "a/Owned.dxf", b"0\nEOF\n", |p, b| {
            got = Some((p.to_string(), b.len()));
            Ok(())
        })
        .unwrap();
        assert_eq!((n, got), (6, Some(("a/Owned.dxf".to_string(), 6))));
        let st = s.state().unwrap();
        assert!(!st.is_dirty());
        assert_eq!((st.path.as_deref(), st.title.as_str()), (Some("a/Owned.dxf"), "Owned.dxf"));
        assert_eq!(saved("a/Owned.dxf", n)["bytes"], 6);
    }
}
