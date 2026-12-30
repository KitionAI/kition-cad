//! The drawing properties (title, author, ..., the custom ones) between a DWG and the header of its
//! DXF. A DWG has them in a section of its own, which `acadrust` reads and writes; a DXF has a header
//! variable for each: `acadrust` leaves them out of the DXF it writes, and puts none it reads there in
//! that section of the DWG.

use std::collections::BTreeMap;
use std::io::{self, Write};

use acadrust::document::{CadDocument, SummaryInfo};
use acadrust::io::dxf::code_page::{encode_legacy_string, encoding_from_code_page};

use super::{Properties, caret_takes};

const CUSTOM_NAME: &str = "$CUSTOMPROPERTYTAG";
const CUSTOM_VALUE: &str = "$CUSTOMPROPERTY";

/// The bytes a DWG holds of one property's text.
const PROPERTY_LIMIT: usize = 65_534;

/// The custom properties `acadrust` reads of a DWG. No more are written, so that a DWG is read whole.
const CUSTOM_LIMIT: usize = 256;

/// The most a DWG's own header holds of a text, whose length is a signed 16-bit number there.
const HEADER_LIMIT: usize = 32_767;

/// What is told of the characters [`characters`] marks.
const CHANGED: &str = "that read back another way (control characters, spaces after ^)";

/// The properties with a header variable of their own.
fn fields(info: &mut SummaryInfo) -> [(&'static str, &mut String); 8] {
    [
        ("$TITLE", &mut info.title),
        ("$SUBJECT", &mut info.subject),
        ("$AUTHOR", &mut info.author),
        ("$KEYWORDS", &mut info.keywords),
        ("$COMMENTS", &mut info.comments),
        ("$LASTSAVEDBY", &mut info.last_saved_by),
        ("$REVISIONNUMBER", &mut info.revision_number),
        ("$HYPERLINKBASE", &mut info.hyperlink_base),
    ]
}

/// Writes the properties of a DWG as header variables of a DXF, until `out` takes no more. An empty one
/// is left out: a DWG has all of them, also those nobody filled in.
pub(crate) fn header_groups(doc: &mut CadDocument, out: &mut impl Write) -> io::Result<()> {
    let info = &mut doc.summary_info;
    if info.hyperlink_base.is_empty() {
        info.hyperlink_base.clone_from(&doc.header.hyperlink_base);
    }
    for (name, text) in fields(info) {
        if !text.is_empty() {
            group(name, text, out)?;
        }
    }
    for (name, value) in &info.custom_properties {
        group(CUSTOM_NAME, name, out)?;
        group(CUSTOM_VALUE, value, out)?;
    }
    Ok(())
}

/// A header variable with a text, all ASCII: a control character as a caret and a letter (`^J`) and a
/// caret as `^ `, as a DXF has them, and a backslash or another character as `\U+XXXX`.
fn group(name: &str, text: &str, out: &mut impl Write) -> io::Result<()> {
    write!(out, "  9\r\n{name}\r\n  1\r\n")?;
    for c in text.chars() {
        match c {
            '^' => out.write_all(b"^ ")?,
            '\0'..='\x1f' => write!(out, "^{}", char::from_u32(u32::from(c) + 0x40).unwrap_or_default())?,
            '\\' | '\u{80}'.. => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(out, "\\U+{unit:04X}")?;
                }
            }
            c => write!(out, "{c}")?,
        }
    }
    out.write_all(b"\r\n")
}

/// `properties` as a DWG written from an R2000 DXF has them, and what it goes without, counted: what
/// [`super::dxf_to_dwg_with`] writes is what [`super::not_in_dwg`] tells.
pub(crate) fn fit(properties: &Properties) -> (SummaryInfo, BTreeMap<String, usize>) {
    let mut info = SummaryInfo::default();
    let mut lost: BTreeMap<String, usize> = BTreeMap::new();
    let mut lose = |what: String, count: usize| {
        if count > 0 {
            let all = lost.entry(what).or_insert(0);
            *all = all.saturating_add(count);
        }
    };
    for (name, text) in &properties.own {
        if let Some((_, field)) = fields(&mut info).into_iter().find(|(variable, _)| variable.strip_prefix('$') == Some(*name)) {
            let (kept, left, changed) = held(text);
            *field = kept;
            lose(format!("bytes of {name}"), left);
            lose(format!("characters of {name} {CHANGED}"), changed);
        }
    }
    for (name, value) in &properties.custom {
        if name.is_empty() && value.is_empty() {
            lose("custom property (no name, no value)".into(), 1);
        } else if info.custom_properties.len() >= CUSTOM_LIMIT {
            lose(format!("custom property (past {CUSTOM_LIMIT})"), 1);
        } else {
            let short: String = name.chars().take(40).collect();
            let ((name, left_of_name, changed_of_name), (value, left_of_value, changed_of_value)) = (held(name), held(value));
            lose(format!("bytes of the custom property {short}"), left_of_name.saturating_add(left_of_value));
            lose(format!("characters of the custom property {short} {CHANGED}"), changed_of_name.saturating_add(changed_of_value));
            info.custom_properties.push((name, value));
        }
    }
    (info, lost)
}

/// Puts the properties into `doc`, whose text is written in the code page Windows-1252.
pub(crate) fn put(doc: &mut CadDocument, properties: &Properties) {
    let info = fit(properties).0;
    let base = &info.hyperlink_base;
    doc.header.hyperlink_base = if size(base) > HEADER_LIMIT { String::new() } else { base.clone() };
    doc.summary_info = info;
}

/// The characters of a drawing property, whose text has a control character as a caret and a letter, as
/// its DXF does, whether [`super::property_from_dwg`] gives each another way, and its bytes in `text`: a
/// control character that is one itself comes back as a caret and a letter, and `^ ` as `^` where that
/// reads the same.
fn characters(text: &str) -> impl Iterator<Item = (char, bool, usize)> {
    let mut chars = text.chars().peekable();
    std::iter::from_fn(move || {
        let c = chars.next()?;
        if c != '^' {
            return Some((c, c < ' ', c.len_utf8()));
        }
        Some(match chars.next_if(|next| caret_takes(*next)) {
            Some(' ') => (c, !chars.peek().is_some_and(|next| caret_takes(*next) || *next < ' '), 2),
            Some(letter) => (char::from_u32(u32::from(letter) - 0x40).unwrap_or(letter), false, 2),
            None => (c, false, 1),
        })
    })
}

/// The bytes `text` takes in the code page Windows-1252, where another character is an escape.
fn size(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    encoding_from_code_page("ANSI_1252").map_or(text.len(), |encoding| encode_legacy_string(text, encoding).len())
}

/// The property `text` as a DWG holds it, at most [`PROPERTY_LIMIT`] bytes of it and no character in
/// part, the bytes of the rest, and how many of the characters it holds read back another way. A
/// backslash a reader would take for the start of an escape is one itself, and so is a NUL, which a
/// reader takes for the end of the text.
fn held(text: &str) -> (String, usize, usize) {
    let plain: String = characters(text).map(|(c, ..)| c).collect();
    let (mut out, mut all, mut kept) = (String::with_capacity(plain.len()), 0_usize, 0_usize);
    let (mut end, mut kept_end) = (0_usize, 0_usize);
    let (mut rest, mut bytes) = (plain.as_str(), [0; 4]);
    for (c, _, length) in characters(text) {
        end = end.saturating_add(length);
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
        let piece = match c {
            '\\' if rest.starts_with("U+") || rest.starts_with("M+") => "\\U+005C",
            '\0' => "\\U+0000",
            c => c.encode_utf8(&mut bytes),
        };
        all = all.saturating_add(size(piece));
        if all <= PROPERTY_LIMIT {
            out.push_str(piece);
            kept = all;
            kept_end = end;
        }
    }
    // Counted in what is held: what follows a caret there is not what follows it in a longer text.
    let changed = characters(text.get(..kept_end).unwrap_or_default()).filter(|(_, another_way, _)| *another_way).count();
    (out, all.saturating_sub(kept), changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of the one variable [`group`] writes.
    fn written(text: &str) -> String {
        let mut out = Vec::new();
        group("$TITLE", text, &mut out).unwrap();
        String::from_utf8(out)
            .unwrap()
            .strip_prefix("  9\r\n$TITLE\r\n  1\r\n")
            .and_then(|rest| rest.strip_suffix("\r\n"))
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn a_text_is_one_ascii_line_of_a_dxf() {
        for (text, line) in [
            ("one\r\n\ttwo", "one^M^J^Itwo"),
            ("2^3 ^", "2^ 3 ^ "),
            ("S\u{fc}d \u{1f600}", "S\\U+00FCd \\U+D83D\\U+DE00"),
            ("\\U+0041", "\\U+005CU+0041"),
        ] {
            assert_eq!(written(text), line);
        }
        for (line, text) in [("one^M^J^Itwo", "one\r\n\ttwo"), ("2^ 3 ^ ", "2^3 ^"), ("a^b ^", "a^b ^"), ("\\U+0041", "\\U+0041"), ("a^@", "a\0")] {
            assert_eq!(characters(line).map(|(c, ..)| c).collect::<String>(), text);
        }
    }

    #[test]
    fn a_text_is_cut_between_characters() {
        // One byte in the code page, and seven for a character it does not have.
        assert_eq!((size("S\u{fc}d"), size("\u{56fe}")), (3, 7));
        let exact = "a".repeat(PROPERTY_LIMIT);
        assert_eq!(held(&exact), (exact.clone(), 0, 0));
        let (cut, rest, _) = held(&"\u{56fe}".repeat(10_000));
        assert_eq!((cut.chars().count(), rest), (9_362, 4_466));
        // The backslash is an escape of seven bytes, and the six that follow it are text.
        let filled = "a".repeat(65_528);
        assert_eq!(held(&format!("{filled}\\U+0041")), (filled.clone(), 13, 0));
        assert_eq!(held("a^@"), ("a\\U+0000".to_owned(), 0, 0));
        assert_eq!(held("a\0"), ("a\\U+0000".to_owned(), 0, 1));
        // Only what is held can read back another way.
        assert_eq!(held(&format!("{filled}\n12345\n")), (format!("{filled}\n12345"), 1, 1));
        // The letter that keeps the space of a caret is not held.
        let filled = "a".repeat(PROPERTY_LIMIT - 1);
        assert_eq!(held(&format!("{filled}^ J")), (format!("{filled}^"), 1, 1));
        assert_eq!(held(&format!("{filled}^J")), (format!("{filled}\n"), 0, 0));
    }

    /// Takes `room` bytes, and counts all it is given.
    struct Room {
        room: usize,
        given: usize,
    }

    impl Write for Room {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.given += bytes.len();
            if self.given > self.room { Err(io::Error::other("full")) } else { Ok(bytes.len()) }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn nothing_more_is_encoded_once_there_is_no_room() {
        let mut doc = CadDocument::new();
        // Each backslash is seven bytes in a DXF: more than 100 MB in all.
        doc.summary_info.custom_properties = vec![("Path".to_owned(), "\\".repeat(60_000)); 256];
        let mut out = Room { room: 1_000, given: 0 };
        assert!(header_groups(&mut doc, &mut out).is_err());
        assert!((1_001..1_100).contains(&out.given), "{}", out.given);
    }
}
