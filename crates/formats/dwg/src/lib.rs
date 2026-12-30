//! DWG support through a DXF bridge.
//!
//! DWG files are read with the `acadrust` crate (MPL-2.0, used unmodified as a dependency) and
//! converted to DXF bytes, which Kition CAD's own DXF reader maps to its document model; saving
//! goes the other way. Keeping the dependency behind this byte-level API isolates it: nothing
//! else in Kition CAD depends on its types. Native targets only (it memory-maps files).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

/// DWG version codes we can write.
pub const VERSIONS: &[(&str, &str)] =
    &[("AC1015", "2000"), ("AC1018", "2004"), ("AC1021", "2007"), ("AC1024", "2010"), ("AC1027", "2013"), ("AC1032", "2018")];

/// True when the bytes look like a DWG file (`AC10xx` magic).
pub fn is_dwg(bytes: &[u8]) -> bool {
    bytes.len() > 6 && bytes.starts_with(b"AC10") && bytes.get(4..6).is_some_and(|v| v.iter().all(u8::is_ascii_digit))
}

/// The DWG version code of a file (e.g. "AC1032").
pub fn version(bytes: &[u8]) -> Option<String> {
    is_dwg(bytes).then(|| String::from_utf8_lossy(bytes.get(0..6).unwrap_or_default()).to_string())
}

/// Size limits for reading a DWG file. DWG is compressed and the DXF text it converts to is
/// several times larger (about 6x in our tests: a 10 MB DWG becomes about 60 MB of DXF), so
/// the limits are generous for real drawings. They exist because a damaged file, or one the reader
/// misreads, can make the DWG reader produce a drawing thousands of times larger than the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Largest DWG file read at all (checked before reading starts).
    pub max_dwg_bytes: usize,
    /// Largest DXF rendition of a DWG (checked while it is written).
    pub max_dxf_bytes: usize,
}

impl Limits {
    /// 512 MB of DWG, 1 GB of DXF (more than the DXF reader's group-code limit fills).
    pub const DEFAULT: Limits = Limits { max_dwg_bytes: 512 << 20, max_dxf_bytes: 1 << 30 };
}

#[cfg(not(target_arch = "wasm32"))]
mod properties;

/// The drawing properties of a DWG to be written, each text as an ASCII DXF has it but for its `\U+XXXX`
/// escapes: a control character is a caret and a letter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Properties {
    /// Those with a header variable of their own, by its name (`TITLE`).
    pub own: Vec<(&'static str, String)>,
    /// The custom ones in their order, each a name and a value.
    pub custom: Vec<(String, String)>,
}

/// Whether a caret and `next` are one character of a DXF text: a control character (`^J`), or the caret
/// itself (`^ `).
fn caret_takes(next: char) -> bool {
    matches!(next, ' ' | '@'..='_')
}

/// The text of a drawing property of the DXF that [`dwg_to_dxf`] gives, with a caret as `^` alone where
/// that reads the same: a text with `2^3` is `2^ 3` in that DXF.
pub fn property_from_dwg(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '^'
            && let Some(taken) = chars.next_if(|next| caret_takes(*next))
            && (taken != ' ' || chars.peek().is_some_and(|next| caret_takes(*next)))
        {
            out.push(taken);
        }
    }
    out
}

/// A byte count in megabytes for messages ("9.9 MB", "1024 MB").
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn mb(n: u64) -> String {
    let m = n as f64 / f64::from(1u32 << 20);
    if m >= 100.0 { format!("{m:.0} MB") } else { format!("{m:.1} MB") }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::io::{Cursor, Write};
    use std::panic::AssertUnwindSafe;

    use super::{Limits, Properties, mb, properties};

    /// Read DWG bytes and return an ASCII DXF rendition, within [`Limits::DEFAULT`].
    pub fn dwg_to_dxf(bytes: &[u8]) -> Result<Vec<u8>, String> {
        dwg_to_dxf_with(bytes, Limits::DEFAULT)
    }

    /// [`dwg_to_dxf`] with explicit limits. Both are checked before the expensive step they
    /// guard: the input size before the DWG reader runs, the DXF size while it is written, so a
    /// runaway conversion stops at the limit instead of filling memory first.
    pub fn dwg_to_dxf_with(bytes: &[u8], limits: Limits) -> Result<Vec<u8>, String> {
        if bytes.len() > limits.max_dwg_bytes {
            return Err(format!("DWG: the file is {}, larger than the {} Kition CAD opens", mb(bytes.len() as u64), mb(limits.max_dwg_bytes as u64)));
        }
        let mut doc = std::panic::catch_unwind(|| acadrust::DwgReader::from_stream(Cursor::new(bytes)).read())
            .map_err(|_| "the DWG reader failed on this file".to_string())?
            .map_err(|e| format!("DWG: {e}"))?;
        let mut out = CappedWriter { buf: Vec::new(), limit: limits.max_dxf_bytes, exceeded: false };
        let written = std::panic::catch_unwind(AssertUnwindSafe(|| acadrust::DxfWriter::new(&doc).write_to_writer(&mut out)))
            .map_err(|_| "the DWG→DXF conversion failed on this file".to_string())?;
        let exceeded = || {
            format!(
                "DWG: converting this {} file produced more than {} of drawing data (the limit); \
                 the file is probably damaged, or uses objects the DWG reader misreads",
                mb(bytes.len() as u64),
                mb(limits.max_dxf_bytes as u64)
            )
        };
        if out.exceeded {
            return Err(exceeded());
        }
        written.map_err(|e| format!("DWG→DXF: {e}"))?;
        add_header_vars(out.buf, &mut doc, limits.max_dxf_bytes).map_err(|_| exceeded())
    }

    /// Header variables the DWG reader fills in but acadrust's DXF writer (0.6.3) leaves out of
    /// the HEADER section: (name, group code, value).
    fn unwritten_header_vars(h: &acadrust::document::HeaderVariables) -> [(&'static str, i32, String); 7] {
        [
            ("$ANGBASE", 50, h.angle_base.to_string()),
            ("$ANGDIR", 70, h.angle_direction.to_string()),
            ("$FILLETRAD", 40, h.fillet_radius.to_string()),
            ("$CHAMFERA", 40, h.chamfer_distance_a.to_string()),
            ("$CHAMFERB", 40, h.chamfer_distance_b.to_string()),
            ("$ELEVATION", 40, h.elevation.to_string()),
            ("$THICKNESS", 40, h.thickness.to_string()),
        ]
    }

    /// Add the [`unwritten_header_vars`] and the drawing properties to the HEADER section of
    /// acadrust's DXF text, before its ENDSEC; a variable the writer already wrote is left alone. Text
    /// of another layout than acadrust's (`  0\r\nSECTION\r\n  2\r\nHEADER\r\n` … `  0\r\nENDSEC\r\n`) is returned unchanged.
    /// What is added stops, as an error, where the DXF would grow past `limit`.
    fn add_header_vars(mut dxf: Vec<u8>, doc: &mut acadrust::document::CadDocument, limit: usize) -> std::io::Result<Vec<u8>> {
        const START: &[u8] = b"  0\r\nSECTION\r\n  2\r\nHEADER\r\n";
        const END: &[u8] = b"\r\n  0\r\nENDSEC\r\n";
        if !dxf.starts_with(START) {
            return Ok(dxf);
        }
        let Some(end) = dxf.windows(END.len()).position(|w| w == END).map(|p| p + 2) else { return Ok(dxf) };
        let section = dxf.get(..end).unwrap_or_default();
        let mut add = CappedWriter { buf: Vec::new(), limit: limit.saturating_sub(dxf.len()), exceeded: false };
        for (name, code, value) in unwritten_header_vars(&doc.header) {
            let written = section.windows(name.len() + 2).any(|w| w.starts_with(name.as_bytes()) && w.ends_with(b"\r\n"));
            if !written && value.parse::<f64>().is_ok_and(f64::is_finite) {
                write!(add, "  9\r\n{name}\r\n{code:>3}\r\n{value}\r\n")?;
            }
        }
        properties::header_groups(doc, &mut add)?;
        dxf.splice(end..end, add.buf);
        Ok(dxf)
    }

    /// Collects the DXF text and fails the write once it would grow past `limit`.
    struct CappedWriter {
        buf: Vec<u8>,
        limit: usize,
        exceeded: bool,
    }

    impl Write for CappedWriter {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            // Sticky: once over, every later write fails too.
            if self.exceeded || self.buf.len().saturating_add(b.len()) > self.limit {
                self.exceeded = true;
                return Err(std::io::Error::other("DXF size limit reached"));
            }
            self.buf.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Oldest DWG version written; older DXF input is written as this version.
    const MIN_DWG_VERSION: acadrust::DxfVersion = acadrust::DxfVersion::AC1018;

    /// Convert DXF bytes into a DWG file of the DXF's version, and at least the 2004 format
    /// (AC1018).
    pub fn dxf_to_dwg(dxf: &[u8]) -> Result<Vec<u8>, String> {
        convert(dxf, None)
    }

    /// [`dxf_to_dwg`] of an R2000 DXF in the code page Windows-1252, as Kition CAD writes it, whose DWG has
    /// `properties` too: `acadrust` skips most of them in a DXF.
    pub fn dxf_to_dwg_with(dxf: &[u8], properties: &Properties) -> Result<Vec<u8>, String> {
        convert(dxf, Some(properties))
    }

    /// What the DWG that [`dxf_to_dwg_with`] writes goes without of `properties`: how many bytes of which
    /// one, how many custom ones, and how many characters [`super::property_from_dwg`] gives another way.
    pub fn not_in_dwg(properties: &Properties) -> std::collections::BTreeMap<String, usize> {
        properties::fit(properties).1
    }

    fn convert(dxf: &[u8], properties: Option<&Properties>) -> Result<Vec<u8>, String> {
        let data = dxf.to_vec();
        let mut doc = std::panic::catch_unwind(move || acadrust::DxfReader::from_reader(Cursor::new(data)).and_then(|r| r.read()))
            .map_err(|_| "the DXF→DWG conversion failed".to_string())?
            .map_err(|e| format!("DXF: {e}"))?;
        // Write at least a 2004-format (AC1018) DWG: R2000 DWG has no true colours, transparency,
        // table styles or gradients, and readers can't tell its layouts apart reliably. The DXF
        // stays R2000; only the DWG is newer.
        if doc.version < MIN_DWG_VERSION {
            doc.version = MIN_DWG_VERSION;
        }
        if let Some(properties) = properties {
            properties::put(&mut doc, properties);
        }
        acadrust::DwgWriter::write_to_vec(&doc).map_err(|e| format!("DWG write: {e}"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{dwg_to_dxf, dwg_to_dxf_with, dxf_to_dwg, dxf_to_dwg_with, not_in_dwg};

#[cfg(target_arch = "wasm32")]
pub fn dwg_to_dxf(_bytes: &[u8]) -> Result<Vec<u8>, String> {
    Err("DWG files can't be opened in the web build yet; save as DXF".into())
}
#[cfg(target_arch = "wasm32")]
pub fn dwg_to_dxf_with(_bytes: &[u8], _limits: Limits) -> Result<Vec<u8>, String> {
    Err("DWG files can't be opened in the web build yet; save as DXF".into())
}
#[cfg(target_arch = "wasm32")]
pub fn dxf_to_dwg(_dxf: &[u8]) -> Result<Vec<u8>, String> {
    Err("DWG files can't be written in the web build yet; save as DXF".into())
}
#[cfg(target_arch = "wasm32")]
pub fn dxf_to_dwg_with(dxf: &[u8], _properties: &Properties) -> Result<Vec<u8>, String> {
    dxf_to_dwg(dxf)
}
#[cfg(target_arch = "wasm32")]
pub fn not_in_dwg(_properties: &Properties) -> std::collections::BTreeMap<String, usize> {
    std::collections::BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caret_of_a_dwg_has_a_space_only_where_it_needs_one() {
        for (dxf, text) in
            [("2^ 3", "2^3"), ("^ ", "^"), ("^ J", "^ J"), ("^J", "^J"), ("^  ", "^  "), ("^^^ ^ ^ ", "^^^ ^ ^"), ("^ ^Jx", "^ ^Jx"), ("a", "a")]
        {
            assert_eq!(property_from_dwg(dxf), text);
        }
    }

    #[test]
    fn detects_magic() {
        assert!(is_dwg(b"AC1032\0\0\0\0"));
        assert!(!is_dwg(b"  0\r\nSECTION"));
        assert_eq!(version(b"AC1018xxxx").as_deref(), Some("AC1018"));
    }

    #[test]
    fn garbage_is_an_error_not_a_crash() {
        assert!(dwg_to_dxf(b"AC1032 this is not a dwg file at all").is_err());
        assert!(dwg_to_dxf(b"").is_err());
    }

    /// A DXF, of text or binary, that has only a header with this link base.
    #[cfg(not(target_arch = "wasm32"))]
    fn with_link_base(base: &[u8], binary: bool) -> Vec<u8> {
        let groups: [(i16, &[u8]); 10] = [
            (0, b"SECTION"),
            (2, b"HEADER"),
            (9, b"$ACADVER"),
            (1, b"AC1015"),
            (9, b"$DWGCODEPAGE"),
            (3, b"ANSI_1252"),
            (9, b"$HYPERLINKBASE"),
            (1, base),
            (0, b"ENDSEC"),
            (0, b"EOF"),
        ];
        let mut file = if binary { b"AutoCAD Binary DXF\r\n\x1a\0".to_vec() } else { Vec::new() };
        for (code, value) in groups {
            if binary {
                file.extend_from_slice(&code.to_le_bytes());
                file.extend_from_slice(value);
                file.push(0);
            } else {
                file.extend_from_slice(format!("{code:>3}\r\n").as_bytes());
                file.extend_from_slice(value);
                file.extend_from_slice(b"\r\n");
            }
        }
        file
    }

    /// The link base of another program's DXF is read in the code page the file names, and from a binary
    /// file too.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_link_base_of_any_dxf_is_in_the_dwg() {
        for (base, binary, told) in [
            (b"https://example.com/caf\xe9/".as_slice(), false, "https://example.com/caf\\U+00E9/"),
            (b"https://example.com/site/".as_slice(), true, "https://example.com/site/"),
        ] {
            let dwg = dxf_to_dwg(&with_link_base(base, binary)).unwrap();
            let dxf = String::from_utf8(dwg_to_dxf(&dwg).unwrap()).unwrap();
            assert!(dxf.contains(&format!("$HYPERLINKBASE\r\n  1\r\n{told}\r\n")), "binary: {binary}");
        }
    }
}
