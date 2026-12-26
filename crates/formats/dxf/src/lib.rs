//! A standalone DXF tag reader and writer.
//!
//! DXF is a sequence of (group code, value) pairs. This crate parses ASCII and binary DXF into a
//! flat list of [`Tag`]s, splits them into sections and entities, and writes tags back. Mapping
//! tags to a drawing model is left to the caller. Written from Autodesk's published DXF
//! Reference; depends on nothing else in the workspace.
//!
//! A file's text is UTF-8 from R2007 on, and before that in the code page its `$DWGCODEPAGE`
//! names; [`parse_text`] says when it could not be read for certain.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::fmt::Write as _;

use encoding_rs::Encoding;

#[derive(Debug, thiserror::Error)]
pub enum DxfError {
    #[error("not a DXF file")]
    NotDxf,
    #[error("line {line}: bad group code `{text}`")]
    BadCode { line: usize, text: String },
    #[error("unexpected end of file")]
    Eof,
    /// More group codes than [`MAX_TAGS`]: `tags` is the count found (or the count read when the
    /// limit was reached), `limit` the maximum.
    #[error("drawing too large: {tags} DXF group codes, more than the {limit} Kition CAD reads")]
    TooLarge { tags: usize, limit: usize },
}

pub type Result<T> = std::result::Result<T, DxfError>;

/// A typed group value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Real(f64),
    Int(i64),
    Bool(bool),
    /// Binary chunk (310–319, 1004) as hex text.
    Hex(String),
}

impl Value {
    pub fn as_str(&self) -> String {
        match self {
            Value::Str(s) | Value::Hex(s) => s.clone(),
            Value::Real(r) => format_real(*r),
            Value::Int(i) => i.to_string(),
            Value::Bool(b) => i64::from(*b).to_string(),
        }
    }
    pub fn as_f64(&self) -> f64 {
        match self {
            Value::Real(r) if r.is_finite() => *r,
            Value::Int(i) => *i as f64,
            Value::Str(s) => s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0),
            Value::Bool(b) => f64::from(u8::from(*b)),
            _ => 0.0,
        }
    }
    pub fn as_i64(&self) -> i64 {
        match self {
            Value::Int(i) => *i,
            Value::Real(r) if r.is_finite() => *r as i64,
            Value::Str(s) => s.trim().parse::<i64>().unwrap_or_else(|_| s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0)),
            Value::Bool(b) => i64::from(*b),
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub code: i32,
    pub value: Value,
}

impl Tag {
    pub fn new(code: i32, value: Value) -> Self {
        Tag { code, value }
    }
    pub fn s(code: i32, v: impl Into<String>) -> Self {
        Tag { code, value: Value::Str(v.into()) }
    }
    pub fn f(code: i32, v: f64) -> Self {
        Tag { code, value: Value::Real(if v.is_finite() { v } else { 0.0 }) }
    }
    pub fn i(code: i32, v: i64) -> Self {
        Tag { code, value: Value::Int(v) }
    }
    /// A group read from its text the way the file reader types it (a raw group kept as text).
    pub fn from_text(code: i32, text: &str) -> Self {
        Tag { code, value: typed(code, text) }
    }
    pub fn str(&self) -> String {
        self.value.as_str()
    }
    pub fn f64(&self) -> f64 {
        self.value.as_f64()
    }
    pub fn i64(&self) -> i64 {
        self.value.as_i64()
    }
}

/// The value type for a group code (DXF Reference, "Group Code Value Types").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Str,
    Real,
    Int16,
    Int32,
    Int64,
    Bool,
    Hex,
}

pub fn kind_of(code: i32) -> Kind {
    match code {
        0..=9 => Kind::Str,
        10..=59 => Kind::Real,
        60..=79 => Kind::Int16,
        90..=99 => Kind::Int32,
        100..=109 => Kind::Str,
        110..=149 => Kind::Real,
        160..=169 => Kind::Int64,
        170..=179 => Kind::Int16,
        210..=239 => Kind::Real,
        270..=289 => Kind::Int16,
        290..=299 => Kind::Bool,
        300..=309 => Kind::Str,
        310..=319 => Kind::Hex,
        320..=369 => Kind::Str,
        370..=389 => Kind::Int16,
        390..=399 => Kind::Str,
        400..=409 => Kind::Int16,
        410..=419 => Kind::Str,
        420..=429 => Kind::Int32,
        430..=439 => Kind::Str,
        440..=449 => Kind::Int32,
        450..=459 => Kind::Int32,
        460..=469 => Kind::Real,
        470..=479 => Kind::Str,
        480..=481 => Kind::Str,
        999 => Kind::Str,
        1000..=1003 => Kind::Str,
        1004 => Kind::Hex,
        1005..=1009 => Kind::Str,
        1010..=1059 => Kind::Real,
        1060..=1070 => Kind::Int16,
        1071 => Kind::Int32,
        _ => Kind::Str,
    }
}

fn typed(code: i32, text: &str) -> Value {
    let t = text.trim();
    match kind_of(code) {
        Kind::Real => t.parse::<f64>().ok().filter(|v| v.is_finite()).map(Value::Real).unwrap_or(Value::Real(0.0)),
        Kind::Int16 | Kind::Int32 | Kind::Int64 => {
            t.parse::<i64>().map(Value::Int).unwrap_or_else(|_| Value::Int(t.parse::<f64>().map(|f| f as i64).unwrap_or(0)))
        }
        Kind::Bool => Value::Bool(t.parse::<i64>().unwrap_or(0) != 0),
        Kind::Hex => Value::Hex(t.to_string()),
        Kind::Str => Value::Str(text.trim_end_matches(['\r', '\n']).to_string()),
    }
}

/// The byte order mark some programs begin a UTF-8 file with. It is no part of the first group code.
const UTF8_MARK: &[u8] = b"\xef\xbb\xbf";
const BINARY_SENTINEL: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\0";
/// Most group codes read from one file. A `Tag` takes 40 bytes plus its text, so this bounds the
/// tag list to a few GB; real drawings stay far below (a 10 MB DWG is typically a few million).
pub const MAX_TAGS: usize = 50_000_000;

/// Why the text of a file is a guess: its characters may not be the ones it was written with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextDoubt {
    /// It names a code page this reader does not know.
    UnknownCodePage(String),
    /// It is not UTF-8 and names no code page.
    NoCodePage,
    /// Some of its bytes are no character of the encoding it is in, which this names.
    InvalidBytes(String),
}

/// The encoding of a `$DWGCODEPAGE`.
fn code_page(name: &str) -> Option<&'static Encoding> {
    Some(match name.trim().to_ascii_uppercase().as_str() {
        "ANSI_874" => encoding_rs::WINDOWS_874,
        "ANSI_932" => encoding_rs::SHIFT_JIS,
        "ANSI_936" => encoding_rs::GBK,
        "ANSI_949" => encoding_rs::EUC_KR,
        "ANSI_950" => encoding_rs::BIG5,
        "ANSI_1250" => encoding_rs::WINDOWS_1250,
        "ANSI_1251" => encoding_rs::WINDOWS_1251,
        "ANSI_1252" => encoding_rs::WINDOWS_1252,
        "ANSI_1253" => encoding_rs::WINDOWS_1253,
        "ANSI_1254" => encoding_rs::WINDOWS_1254,
        "ANSI_1255" => encoding_rs::WINDOWS_1255,
        "ANSI_1256" => encoding_rs::WINDOWS_1256,
        "ANSI_1257" => encoding_rs::WINDOWS_1257,
        "ANSI_1258" => encoding_rs::WINDOWS_1258,
        _ => return None,
    })
}

/// The groups of an ASCII file as their codes and bytes: the encoding of the text depends on what
/// some of them say.
fn raw_groups(bytes: &[u8]) -> impl Iterator<Item = (i32, &[u8])> {
    let mut lines = bytes.split(|b| *b == b'\n').map(<[u8]>::trim_ascii);
    std::iter::from_fn(move || {
        let code = lines.find(|line| !line.is_empty())?;
        Some((std::str::from_utf8(code).ok()?.parse::<i32>().ok()?, lines.next()?))
    })
}

/// The text of a header variable: in the HEADER section, the group of `code` after the group 9 that
/// names it. Comments (999) may stand anywhere, and a value may read like a name.
fn header_text<'a>(groups: impl Iterator<Item = (i32, &'a [u8])>, name: &str, code: i32) -> Option<String> {
    let mut groups = groups.filter(|(code, _)| *code != 999);
    loop {
        groups.find(|group| *group == (0, b"SECTION".as_slice()))?;
        if groups.next()? == (2, b"HEADER".as_slice()) {
            break;
        }
    }
    let mut header = groups.take_while(|group| *group != (0, b"ENDSEC".as_slice()));
    header.find(|group| *group == (9, name.as_bytes()))?;
    let (_, value) = header.next().filter(|(found, _)| *found == code)?;
    Some(value.iter().map(|&b| char::from(b)).collect())
}

/// The first release (`$ACADVER`) whose files are UTF-8: R2007.
const UTF8_SINCE: &str = "AC1021";

/// How to read a file that is not valid UTF-8, and why that is uncertain. `header` gives the text of
/// a header variable, whose value is a group of that code.
fn legacy_encoding(header: impl Fn(&str, i32) -> Option<String>) -> (&'static Encoding, Option<TextDoubt>) {
    let page = header("$DWGCODEPAGE", 3).filter(|name| !name.is_empty());
    let known = page.as_deref().and_then(code_page);
    let doubt = if header("$ACADVER", 1).is_some_and(|release| release.as_str() >= UTF8_SINCE) {
        Some(TextDoubt::InvalidBytes(encoding_rs::UTF_8.name().into()))
    } else {
        match (page, known) {
            (_, Some(_)) => None,
            (Some(name), None) => Some(TextDoubt::UnknownCodePage(name)),
            (None, None) => Some(TextDoubt::NoCodePage),
        }
    };
    (known.unwrap_or(encoding_rs::WINDOWS_1252), doubt)
}

/// Parse a DXF file (ASCII or binary).
pub fn parse(bytes: &[u8]) -> Result<Vec<Tag>> {
    parse_with_limit(bytes, MAX_TAGS)
}

/// [`parse`], and why the text read may not be the file's.
pub fn parse_text(bytes: &[u8]) -> Result<(Vec<Tag>, Option<TextDoubt>)> {
    parse_text_with_limit(bytes, MAX_TAGS)
}

/// [`parse`] with an explicit group-code limit. For ASCII DXF the limit is checked up front from
/// the line count, before the text is decoded or any tag allocated, so an oversized file fails in
/// milliseconds instead of after it has filled memory.
pub fn parse_with_limit(bytes: &[u8], max_tags: usize) -> Result<Vec<Tag>> {
    Ok(parse_text_with_limit(bytes, max_tags)?.0)
}

fn parse_text_with_limit(bytes: &[u8], max_tags: usize) -> Result<(Vec<Tag>, Option<TextDoubt>)> {
    if let Some(body) = bytes.strip_prefix(BINARY_SENTINEL) {
        return parse_binary_text(body, max_tags);
    }
    let (marked, bytes) = bytes.strip_prefix(UTF8_MARK).map_or((false, bytes), |rest| (true, rest));
    // Every group code takes two lines (code, value).
    let tags = bytes.iter().filter(|&&b| b == b'\n').count().div_ceil(2);
    if tags > max_tags {
        return Err(DxfError::TooLarge { tags, limit: max_tags });
    }
    // Valid UTF-8 is what it is, whatever code page an old file names.
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((parse_ascii_with_limit(text, max_tags)?, None));
    }
    let (encoding, doubt) =
        if marked { (encoding_rs::UTF_8, None) } else { legacy_encoding(|name, code| header_text(raw_groups(bytes), name, code)) };
    let (text, invalid) = encoding.decode_without_bom_handling(bytes);
    let tags = parse_ascii_with_limit(&text, max_tags)?;
    Ok((tags, doubt.or_else(|| invalid.then(|| TextDoubt::InvalidBytes(encoding.name().into())))))
}

/// The four hex digits of a `\U+XXXX` escape starting at `chars[i]`, if there is one.
fn escape_at(chars: &[char], i: usize) -> Option<u32> {
    if chars.get(i) != Some(&'\\') || chars.get(i + 1) != Some(&'U') || chars.get(i + 2) != Some(&'+') {
        return None;
    }
    let hex = chars.get(i + 3..i + 7)?;
    if !hex.iter().all(char::is_ascii_hexdigit) {
        return None;
    }
    hex.iter().try_fold(0u32, |acc, c| Some(acc * 16 + c.to_digit(16)?))
}

/// The character of the `\M+nXXXX` escape starting at `chars[i]`, if there is one: the bytes XXXX
/// of a character in the East Asian code page n names (1 Shift JIS, 2 Big5, 3 Korean, 5 GBK; 4 is
/// Johab, which this reader does not know). A character of one byte has 00 before it.
fn multibyte_at(chars: &[char], i: usize) -> Option<char> {
    let ['\\', 'M', '+', page, hex @ ..] = chars.get(i..i + 8)? else { return None };
    let encoding = match page {
        '1' => encoding_rs::SHIFT_JIS,
        '2' => encoding_rs::BIG5,
        '3' => encoding_rs::EUC_KR,
        '5' => encoding_rs::GBK,
        _ => return None,
    };
    let code = hex.iter().try_fold(0u16, |code, c| Some((code << 4) | u16::try_from(c.to_digit(16)?).ok()?))?;
    let bytes = code.to_be_bytes();
    let text = encoding.decode_without_bom_handling_and_without_replacement(bytes.strip_prefix(&[0]).unwrap_or(&bytes))?;
    let mut found = text.chars();
    found.next().filter(|c| !c.is_control() && found.next().is_none())
}

/// How many of the groups at the start of `tags` hold one text: a long one comes in pieces, each in a
/// group 3 (or 2, in the cells of a table), and ends in a group 1 (DXF Reference, MTEXT, ACAD_TABLE).
fn pieces(tags: &[Tag]) -> usize {
    let Some(code) = tags.first().map(|t| t.code).filter(|code| matches!(*code, 2 | 3)) else { return tags.len().min(1) };
    let same = tags.iter().take_while(|t| t.code == code).count();
    same + usize::from(tags.get(same).is_some_and(|t| t.code == 1))
}

/// The character of a text at `chars[i]`, and how many of them it takes: more than one for the escapes
/// that a DXF before R2007 has for characters outside its code page. They are `\U+XXXX` (four hex
/// digits, one UTF-16 code unit; a character above U+FFFF is a surrogate pair of them) and `\M+nXXXX`
/// ([`multibyte_at`]). A malformed escape and an unpaired surrogate are the text they are.
fn character_at(chars: &[char], i: usize) -> Option<(char, usize)> {
    if let Some(ch) = multibyte_at(chars, i) {
        return Some((ch, 8));
    }
    if let Some(unit) = escape_at(chars, i) {
        if let Some(ch) = char::from_u32(unit) {
            return Some((ch, 7));
        }
        if (0xD800..0xDC00).contains(&unit)
            && let Some(low) = escape_at(chars, i + 7).filter(|u| (0xDC00..0xE000).contains(u))
            && let Some(ch) = char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))
        {
            return Some((ch, ESCAPE));
        }
    }
    chars.get(i).map(|ch| (*ch, 1))
}

/// The most characters an escape has ([`character_at`]).
const ESCAPE: usize = 14;

/// The texts of `tags` with their escapes read ([`character_at`]). A program that cuts a long text
/// may cut an escape: it is read across the [`pieces`], and the first of them has its character.
fn unescape(mut tags: &mut [Tag]) {
    while !tags.is_empty() {
        let length = pieces(tags);
        let (text, rest) = std::mem::take(&mut tags).split_at_mut(length);
        unescape_text(text);
        tags = rest;
    }
}

fn unescape_text(text: &mut [Tag]) {
    let mut pieces: Vec<&mut String> = text.iter_mut().filter_map(|t| if let Value::Str(s) = &mut t.value { Some(s) } else { None }).collect();
    if !pieces.iter().any(|piece| piece.contains('\\')) {
        return;
    }
    let chars: Vec<char> = pieces.iter().flat_map(|piece| piece.chars()).collect();
    let (mut at, mut end) = (0, 0);
    for piece in &mut pieces {
        end += piece.chars().count();
        piece.clear();
        while at < end
            && let Some((ch, length)) = character_at(&chars, at)
        {
            piece.push(ch);
            at += length;
        }
    }
}

pub fn parse_ascii(text: &str) -> Result<Vec<Tag>> {
    parse_ascii_with_limit(text, MAX_TAGS)
}

#[allow(clippy::while_let_loop)]
fn parse_ascii_with_limit(text: &str, max_tags: usize) -> Result<Vec<Tag>> {
    let mut tags = Vec::new();
    let mut lines = text.lines().enumerate();
    loop {
        let Some((ln, code_line)) = lines.next() else { break };
        let ct = code_line.trim();
        if ct.is_empty() {
            continue;
        }
        let code: i32 = ct.parse().map_err(|_| DxfError::BadCode { line: ln + 1, text: ct.chars().take(40).collect() })?;
        let Some((_, val)) = lines.next() else { return Err(DxfError::Eof) };
        tags.push(Tag { code, value: typed(code, val) });
        if tags.len() > max_tags {
            return Err(DxfError::TooLarge { tags: tags.len(), limit: max_tags });
        }
        if code == 0 && tags.last().is_some_and(|t| t.str() == "EOF") {
            break;
        }
    }
    if tags.is_empty() {
        return Err(DxfError::NotDxf);
    }
    unescape(&mut tags);
    Ok(tags)
}

struct Cur<'a> {
    b: &'a [u8],
    p: usize,
    encoding: &'static Encoding,
    /// A string had bytes that are no character of `encoding`.
    invalid: bool,
}

impl Cur<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.p.checked_add(n).ok_or(DxfError::Eof)?;
        let s = self.b.get(self.p..end).ok_or(DxfError::Eof)?;
        self.p = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(*self.take(1)?.first().ok_or(DxfError::Eof)?)
    }
    fn i16(&mut self) -> Result<i16> {
        let s = self.take(2)?;
        Ok(i16::from_le_bytes([s[0], s[1]]))
    }
    fn i32(&mut self) -> Result<i32> {
        let s = self.take(4)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn i64(&mut self) -> Result<i64> {
        let s = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(i64::from_le_bytes(a))
    }
    fn f64(&mut self) -> Result<f64> {
        let s = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(f64::from_le_bytes(a))
    }
    fn cstr(&mut self) -> Result<String> {
        let start = self.p;
        while self.p < self.b.len() && self.b.get(self.p) != Some(&0) {
            self.p += 1;
        }
        let (s, invalid) = self.encoding.decode_without_bom_handling(self.b.get(start..self.p).unwrap_or(&[]));
        self.invalid |= invalid;
        if self.p >= self.b.len() {
            return Err(DxfError::Eof);
        }
        self.p += 1;
        Ok(s.into_owned())
    }
}

/// Binary DXF (R13+: 2-byte group codes).
pub fn parse_binary(b: &[u8]) -> Result<Vec<Tag>> {
    Ok(parse_binary_text(b, MAX_TAGS)?.0)
}

fn parse_binary_text(b: &[u8], max_tags: usize) -> Result<(Vec<Tag>, Option<TextDoubt>)> {
    let (tags, invalid) = parse_binary_in(b, max_tags, encoding_rs::UTF_8)?;
    if !invalid {
        return Ok((tags, None));
    }
    let groups = || tags.iter().map(|t| (t.code, if let Value::Str(s) = &t.value { s.as_bytes() } else { b"".as_slice() }));
    let (encoding, doubt) = legacy_encoding(|name, code| header_text(groups(), name, code));
    drop(tags);
    let (tags, invalid) = parse_binary_in(b, max_tags, encoding)?;
    Ok((tags, doubt.or_else(|| invalid.then(|| TextDoubt::InvalidBytes(encoding.name().into())))))
}

/// The tags with their strings read in `encoding`, and whether all of them are valid in it.
fn parse_binary_in(b: &[u8], max_tags: usize, encoding: &'static Encoding) -> Result<(Vec<Tag>, bool)> {
    let mut c = Cur { b, p: 0, encoding, invalid: false };
    let mut tags = Vec::new();
    while c.p < b.len() {
        let mut code = i32::from(c.i16()?);
        if code == 255 {
            code = i32::from(c.i16()?);
        }
        let v = match kind_of(code) {
            Kind::Str => Value::Str(c.cstr()?),
            Kind::Real => Value::Real(c.f64()?),
            Kind::Int16 => Value::Int(i64::from(c.i16()?)),
            Kind::Int32 => Value::Int(i64::from(c.i32()?)),
            Kind::Int64 => Value::Int(c.i64()?),
            Kind::Bool => Value::Bool(c.u8()? != 0),
            Kind::Hex => {
                let n = usize::from(c.u8()?);
                let bytes = c.take(n)?;
                let mut s = String::with_capacity(n * 2);
                for x in bytes {
                    let _ = write!(s, "{x:02X}");
                }
                Value::Hex(s)
            }
        };
        let eof = code == 0 && matches!(&v, Value::Str(s) if s == "EOF");
        tags.push(Tag { code, value: v });
        if tags.len() > max_tags {
            return Err(DxfError::TooLarge { tags: tags.len(), limit: max_tags });
        }
        if eof {
            break;
        }
    }
    unescape(&mut tags);
    Ok((tags, c.invalid))
}

/// Format a real the way DXF writers usually do (shortest round-trip, with a decimal point).
pub fn format_real(v: f64) -> String {
    if !v.is_finite() {
        return "0.0".into();
    }
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") { s } else { format!("{s}.0") }
}

/// Write tags as ASCII DXF (CRLF line ends, codes right-aligned to 3 as is conventional).
///
/// The output is pure ASCII: non-ASCII characters in strings are written as `\U+XXXX` escapes,
/// the pre-R2007 convention, so it is correct whatever `$DWGCODEPAGE` the header declares. So is a
/// backslash that would begin such an escape and is the text's own.
pub fn write_ascii(tags: &[Tag]) -> String {
    let mut out = String::with_capacity(tags.len() * 16);
    let mut last = 0;
    for (i, t) in tags.iter().enumerate() {
        if i == last {
            last += pieces(tags.get(i..).unwrap_or_default());
        }
        let _ = write!(out, "{:>3}\r\n", t.code);
        match &t.value {
            Value::Str(s) => escape_unicode(s, tags.get(i + 1..last).unwrap_or_default(), &mut out),
            Value::Real(r) => out.push_str(&format_real(*r)),
            Value::Int(i) => out.push_str(&i.to_string()),
            Value::Bool(b) => out.push_str(&i64::from(*b).to_string()),
            Value::Hex(h) => out.push_str(h),
        }
        out.push_str("\r\n");
    }
    out
}

/// Escape a string for a pre-R2007 DXF, whose text is in the `$DWGCODEPAGE` code page: ASCII
/// stays as it is and every other character becomes `\U+XXXX` (a surrogate pair of escapes
/// above U+FFFF), so the bytes are valid in any code page. Line breaks become spaces. A backslash
/// that a reader would take for an escape, with the text of `next`, its later [`pieces`], becomes one
/// itself.
fn escape_unicode(s: &str, next: &[Tag], out: &mut String) {
    let chars: Vec<char> = if s.contains('\\') {
        let more = next.iter().flat_map(|t| if let Value::Str(s) = &t.value { s.chars() } else { "".chars() });
        s.chars().chain(more.take(ESCAPE)).collect()
    } else {
        Vec::new()
    };
    let escape = |c: char, out: &mut String| {
        let mut units = [0u16; 2];
        for u in c.encode_utf16(&mut units) {
            let _ = write!(out, "\\U+{u:04X}");
        }
    };
    for (i, c) in s.chars().enumerate() {
        match c {
            '\r' | '\n' => out.push(' '),
            '\\' if character_at(&chars, i).is_some_and(|(_, length)| length > 1) => escape(c, out),
            c if c.is_ascii() => out.push(c),
            c => escape(c, out),
        }
    }
}

/// A section: `0 SECTION / 2 NAME ... 0 ENDSEC`.
#[derive(Clone, Debug, Default)]
pub struct Section {
    pub name: String,
    pub tags: Vec<Tag>,
}

/// Split a tag stream into sections.
pub fn sections(tags: &[Tag]) -> Vec<Section> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < tags.len() {
        let is_sec = tags.get(i).is_some_and(|t| t.code == 0 && t.str() == "SECTION");
        if is_sec {
            let name = tags.get(i + 1).filter(|t| t.code == 2).map(Tag::str).unwrap_or_default();
            let start = i + 2;
            let mut j = start;
            while j < tags.len() && !(tags.get(j).is_some_and(|t| t.code == 0 && t.str() == "ENDSEC")) {
                j += 1;
            }
            out.push(Section { name, tags: tags.get(start..j).unwrap_or(&[]).to_vec() });
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Split a run of tags into records starting at each code-0 tag: (type, tags after the 0).
pub fn records(tags: &[Tag]) -> Vec<(String, Vec<Tag>)> {
    let mut out: Vec<(String, Vec<Tag>)> = Vec::new();
    for t in tags {
        if t.code == 0 {
            out.push((t.str(), Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push(t.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_roundtrip() {
        let tags = vec![
            Tag::s(0, "SECTION"),
            Tag::s(2, "ENTITIES"),
            Tag::s(0, "LINE"),
            Tag::s(8, "0"),
            Tag::f(10, 1.5),
            Tag::f(20, 2.0),
            Tag::i(62, 1),
            Tag::s(0, "ENDSEC"),
            Tag::s(0, "EOF"),
        ];
        let text = write_ascii(&tags);
        let back = parse(text.as_bytes()).unwrap();
        assert_eq!(back, tags);
        let secs = sections(&back);
        assert_eq!(secs.len(), 1);
        assert_eq!(secs[0].name, "ENTITIES");
        let recs = records(&secs[0].tags);
        assert_eq!(recs[0].0, "LINE");
        assert_eq!(recs[0].1.len(), 4);
    }

    #[test]
    fn binary_parse() {
        let mut b = BINARY_SENTINEL.to_vec();
        let push_str = |b: &mut Vec<u8>, code: i16, s: &str| {
            b.extend_from_slice(&code.to_le_bytes());
            b.extend_from_slice(s.as_bytes());
            b.push(0);
        };
        push_str(&mut b, 0, "LINE");
        b.extend_from_slice(&10i16.to_le_bytes());
        b.extend_from_slice(&3.25f64.to_le_bytes());
        b.extend_from_slice(&62i16.to_le_bytes());
        b.extend_from_slice(&5i16.to_le_bytes());
        push_str(&mut b, 0, "EOF");
        let tags = parse(&b).unwrap();
        assert_eq!(tags[1], Tag::f(10, 3.25));
        assert_eq!(tags[2], Tag::i(62, 5));
    }

    #[test]
    fn malformed_inputs() {
        assert!(parse(b"").is_err());
        assert!(parse(b"abc\nxyz\n").is_err());
        assert!(parse(b"0\n").is_err());
        let mut b = BINARY_SENTINEL.to_vec();
        b.extend_from_slice(&10i16.to_le_bytes());
        b.extend_from_slice(&[1, 2, 3]);
        assert!(parse(&b).is_err());
        // Bad numbers become 0 rather than failing.
        let t = parse(b"10\nnotanumber\n0\nEOF\n").unwrap();
        assert_eq!(t[0].f64(), 0.0);
    }

    #[test]
    fn unicode_escapes_and_latin1() {
        let t = parse(b"1\nCaf\\U+00E9\n0\nEOF\n").unwrap();
        assert_eq!(t[0].str(), "Café");
        let t = parse(b"1\nCaf\xe9\n0\nEOF\n").unwrap();
        assert_eq!(t[0].str(), "Café");
    }

    /// A file of `release` with one text, whose bytes are given.
    fn text_file(release: &str, page: Option<&str>, text: &[u8]) -> Vec<u8> {
        let mut out = format!("0\r\nSECTION\r\n2\r\nHEADER\r\n9\r\n$ACADVER\r\n1\r\n{release}\r\n").into_bytes();
        if let Some(page) = page {
            out.extend_from_slice(format!("9\r\n$DWGCODEPAGE\r\n  3\r\n{page}\r\n").as_bytes());
        }
        out.extend_from_slice(b"0\r\nENDSEC\r\n1\r\n");
        out.extend_from_slice(text);
        out.extend_from_slice(b"\r\n0\r\nEOF\r\n");
        out
    }

    fn read_text(file: &[u8]) -> (String, Option<TextDoubt>) {
        let (tags, doubt) = parse_text(file).unwrap();
        (tags.iter().find(|t| t.code == 1 && !t.str().starts_with("AC10")).unwrap().str(), doubt)
    }

    #[test]
    fn text_is_read_in_the_code_page_the_file_names() {
        for (page, bytes, text) in [
            ("ANSI_936", b"\xbd\xa8\xd6\xfe".as_slice(), "建筑"),
            ("ansi_936", b"\x81\x5c \xbd\xa8", "乗 建"),
            ("ANSI_950", b"\xab\xd8\xbf\x76", "建築"),
            ("ANSI_932", b"\x8c\x9a\x92\x7a \x95\x5c", "建築 表"),
            ("ANSI_949", b"\xb0\xc7\xc3\xe0", "건축"),
            ("ANSI_1251", b"\xcf\xeb\xe0\xed", "План"),
            ("ANSI_1250", b"\xb9\xea", "ąę"),
            ("ANSI_1252", b"Caf\xe9 5\x80", "Café 5€"),
            ("ANSI_1253", b"\xd3\xf7", "Σχ"),
            ("ANSI_1254", b"\xde\xfd", "Şı"),
            ("ANSI_874", b"\xe1\xba", "แบ"),
        ] {
            assert_eq!(read_text(&text_file("AC1018", Some(page), bytes)), (text.into(), None), "{page}");
        }
    }

    #[test]
    fn a_file_that_is_utf8_is_read_as_utf8() {
        for (release, page) in [("AC1021", Some("ANSI_936")), ("AC1015", Some("ANSI_936")), ("AC1032", None), ("AC1009", Some("dos850"))] {
            assert_eq!(read_text(&text_file(release, page, "图 Café".as_bytes())), ("图 Café".into(), None), "{release}");
        }
    }

    /// Some programs begin a UTF-8 file with a byte order mark; the first group code was not a number
    /// then, and the file did not open.
    #[test]
    fn a_file_with_a_utf8_mark_is_utf8() {
        let marked = |release, page, text: &[u8]| [b"\xef\xbb\xbf".as_slice(), &text_file(release, page, text)].concat();
        for (release, page) in [("AC1021", Some("ANSI_936")), ("AC1032", None), ("AC1015", Some("ANSI_936"))] {
            let file = marked(release, page, "\u{56fe} Caf\u{e9}".as_bytes());
            assert_eq!(read_text(&file), ("\u{56fe} Caf\u{e9}".into(), None), "{release}");
            assert_eq!(parse(&file).unwrap(), parse(&text_file(release, page, "\u{56fe} Caf\u{e9}".as_bytes())).unwrap(), "{release}");
        }
        // One that is not all valid is still what the mark says, whatever page it names.
        let file = marked("AC1015", Some("ANSI_936"), b"\xe5\x9b\xbe \xff");
        assert_eq!(read_text(&file), ("\u{56fe} \u{fffd}".into(), Some(TextDoubt::InvalidBytes("UTF-8".into()))));
        assert!(parse(b"\xef\xbb\xbf").is_err());
    }

    #[test]
    fn text_that_is_a_guess_says_why() {
        let doubt = |release, page, bytes: &[u8]| read_text(&text_file(release, page, bytes)).1;
        assert_eq!(doubt("AC1009", Some("dos932"), b"\x8c\x9a"), Some(TextDoubt::UnknownCodePage("dos932".into())));
        assert_eq!(doubt("AC1009", None, b"\x8c\x9a"), Some(TextDoubt::NoCodePage));
        assert_eq!(doubt("AC1015", Some("ANSI_936"), b"\xbd\xa8 \xff"), Some(TextDoubt::InvalidBytes("GBK".into())));
        // A name nobody needed: every byte is ASCII.
        assert_eq!(doubt("AC1009", Some("dos932"), b"PLAN \\U+5EFA"), None);
        // R2007 and later are UTF-8; one that is not is shown in the page it names.
        let file = text_file("AC1024", Some("ANSI_936"), b"\xbd\xa8");
        assert_eq!(read_text(&file), ("建".into(), Some(TextDoubt::InvalidBytes("UTF-8".into()))));
    }

    #[test]
    fn a_binary_file_names_its_code_page_too() {
        let file = |page: &str| {
            let mut b = BINARY_SENTINEL.to_vec();
            // The second text alone is valid UTF-8 as well: the file is read in one encoding.
            let strings: [(i16, &[u8]); 7] =
                [(0, b"SECTION"), (2, b"HEADER"), (9, b"$DWGCODEPAGE"), (3, page.as_bytes()), (1, b"\xbd\xa8"), (1, b"\xc1\xaa"), (0, b"EOF")];
            for (code, text) in strings {
                b.extend_from_slice(&code.to_le_bytes());
                b.extend_from_slice(text);
                b.push(0);
            }
            b
        };
        let (tags, doubt) = parse_text(&file("ANSI_936")).unwrap();
        assert_eq!((tags[4].str(), tags[5].str(), doubt), ("建".into(), "联".into(), None));
        assert_eq!(parse_text(&file("mac-roman")).unwrap().1, Some(TextDoubt::UnknownCodePage("mac-roman".into())));
    }

    /// The bytes `$DWGCODEPAGE` alone name nothing: a comment or another value may hold them too.
    #[test]
    fn the_code_page_is_the_value_of_the_header_variable() {
        type Groups = &'static [(i16, &'static str)];
        const PAGE: Groups = &[(9, "$DWGCODEPAGE"), (3, "ANSI_936")];
        // What stands before the header and what is in it.
        let cases: [(&str, Groups, Groups); 6] = [
            ("a comment that names a page", &[(999, "$DWGCODEPAGE"), (999, "ANSI_1252")], PAGE),
            ("a comment that ends a section", &[(999, "ENDSEC")], PAGE),
            ("another section before", &[(0, "SECTION"), (2, "$DWGCODEPAGE"), (0, "ENDSEC")], PAGE),
            ("comments between", &[], &[(999, "9"), (9, "$DWGCODEPAGE"), (999, "ANSI_1252"), (3, "ANSI_936")]),
            ("a value like the name", &[], &[(9, "$PROJECTNAME"), (1, "$DWGCODEPAGE"), (9, "$DWGCODEPAGE"), (3, "ANSI_936")]),
            ("a value like the end", &[], &[(9, "$PROJECTNAME"), (1, "ENDSEC"), (9, "$DWGCODEPAGE"), (3, "ANSI_936")]),
        ];
        for (name, before, inside) in cases {
            let mut groups: Vec<(i16, &[u8])> = before.iter().map(|(code, value)| (*code, value.as_bytes())).collect();
            groups.extend([(0, b"SECTION".as_slice()), (999, b"ENDSEC".as_slice()), (2, b"HEADER".as_slice())]);
            groups.extend(inside.iter().map(|(code, value)| (*code, value.as_bytes())));
            groups.extend([(0, b"ENDSEC".as_slice()), (1, b"\xbd\xa8".as_slice()), (0, b"EOF".as_slice())]);
            let (mut ascii, mut binary) = (Vec::new(), BINARY_SENTINEL.to_vec());
            for (code, value) in groups {
                ascii.extend_from_slice(format!("{code:>3}\r\n").as_bytes());
                ascii.extend_from_slice(value);
                ascii.extend_from_slice(b"\r\n");
                binary.extend_from_slice(&code.to_le_bytes());
                binary.extend_from_slice(value);
                binary.push(0);
            }
            for file in [ascii, binary] {
                let (tags, doubt) = parse_text(&file).unwrap();
                assert_eq!((tags[tags.len() - 2].str(), doubt), ("\u{5efa}".into(), None), "{name}");
            }
        }
        // A name that is only in a text is no code page.
        let (_, doubt) = parse_text(b"0\nSECTION\n2\nENTITIES\n1\n$DWGCODEPAGE\n3\nANSI_936\n1\n\xbd\xa8\n0\nEOF\n").unwrap();
        assert_eq!(doubt, Some(TextDoubt::NoCodePage));
    }

    #[test]
    fn surrogate_pair_escapes() {
        let t = parse(b"1\n\\U+D83D\\U+DE00 \\u+56fe\\U+53f7\n0\nEOF\n").unwrap();
        assert_eq!(t[0].str(), "😀 \\u+56fe号");
    }

    /// Files of East Asian versions name a character by its code page and bytes.
    #[test]
    fn multibyte_escapes_are_the_character_they_name() {
        for (escaped, text) in [
            ("\\M+18C9A\\M+1927A \\M+100B1", "\u{5efa}\u{7bc9} \u{ff71}"),
            ("\\M+2ABD8\\M+2BF76", "\u{5efa}\u{7bc9}"),
            ("\\M+3B0C7\\M+3C3E0", "\u{ac74}\u{cd95}"),
            ("A\\M+5BDA8\\M+5d6fe\\U+0031", "A\u{5efa}\u{7b51}1"),
        ] {
            let t = parse(format!("1\n{escaped}\n0\nEOF\n").as_bytes()).unwrap();
            assert_eq!(t[0].str(), text, "{escaped}");
            let again = parse(write_ascii(&t).as_bytes()).unwrap();
            assert_eq!(again[0].str(), text, "{escaped}, written and read again");
        }
        // No such page, no such character, two characters, or no four digits: text like any other.
        for s in ["\\M+4B0A1", "\\M+6BDA8", "\\M+5FFFF", "\\M+14142", "\\M+10000", "\\M+5BDA", "\\M+5", "\\M+", "\\M+5BDG8", "\\M+\\U+0"] {
            let t = parse(format!("1\n{s}\n0\nEOF\n").as_bytes()).unwrap();
            assert_eq!(t[0].str(), s, "{s:?}");
        }
    }

    fn joined(tags: &[Tag]) -> String {
        tags.iter().filter(|t| matches!(t.code, 1..=3)).map(Tag::str).collect()
    }

    /// A long text comes in pieces of so many characters, wherever that cuts it.
    #[test]
    fn an_escape_cut_between_two_groups_of_a_text_is_read_whole() {
        for (groups, text) in [
            ("3\na\\M+5BD\n1\nA8b\n", "a\u{5efa}b"),
            ("2\n\\U+5E\n1\n73\\U+9762\n", "\u{5e73}\u{9762}"),
            ("3\n\\M\n3\n+5B\n3\nDA8\n1\n\n", "\u{5efa}"),
            ("3\n\\U+D83D\n1\n\\U+DE00.\n", "\u{1f600}."),
            // What stays cut, and groups that are not one text.
            ("3\n\\M+5BD\n1\nG8\n", "\\M+5BDG8"),
            ("1\n\\M+5BD\n1\nA8\n", "\\M+5BDA8"),
            ("3\n\\M+5BD\n40\n1.0\n1\nA8\n", "\\M+5BDA8"),
        ] {
            let t = parse(format!("{groups}0\nEOF\n").as_bytes()).unwrap();
            assert_eq!(joined(&t), text, "{groups:?}");
            assert_eq!(joined(&parse(write_ascii(&t).as_bytes()).unwrap()), text, "{groups:?}, written and read again");
        }
    }

    /// A backslash may be written as an escape, and so what follows it is not one.
    #[test]
    fn a_text_with_the_characters_of_an_escape_keeps_them() {
        for (groups, text) in [
            ("1\n\\U+005CM+5BDA8\n", "\\M+5BDA8"),
            ("1\n\\U+005CU+0041\\U+00E9\n", "\\U+0041\u{e9}"),
            ("1\n\\U+005CU+D83D\\U+DE00\n", "\\U+D83D\\U+DE00"),
            ("3\n\\U+005CM+5BD\n1\nA8\n", "\\M+5BDA8"),
        ] {
            let t = parse(format!("{groups}0\nEOF\n").as_bytes()).unwrap();
            assert_eq!(joined(&t), text, "{groups:?}");
            assert_eq!(joined(&parse(write_ascii(&t).as_bytes()).unwrap()), text, "{groups:?}, written and read again");
        }
        // Every other backslash is written as it is: a formatting code, or an escape no reader knows.
        assert!(write_ascii(&[Tag::s(1, "{\\H2.5;a}\\P\\M+4B0A1")]).contains("{\\H2.5;a}\\P\\M+4B0A1\r\n"));
    }

    #[test]
    fn hostile_escapes_stay_literal() {
        for s in [
            "\\U+",
            "\\U",
            "\\",
            "a\\U+ZZZZ",
            "\\U+12",
            "\\U+D800",
            "\\U+DC00",
            "\\U+D800\\U+0041",
            "\\U+D83D\\U+DE",
            "\\U++123",
            "\\U+-123",
            "x\\U+12\u{e9}4",
        ] {
            let t = parse(format!("1\n{s}\n0\nEOF\n").as_bytes()).unwrap();
            let expect = if s == "\\U+D800\\U+0041" { "\\U+D800A" } else { s };
            assert_eq!(t[0].str(), expect, "{s:?}");
        }
    }

    #[test]
    fn writes_non_ascii_as_escapes() {
        let tags = vec![Tag::s(1, "图号 Ä°ø 😀\r\nend"), Tag::s(1000, "Ø"), Tag::s(0, "EOF")];
        let text = write_ascii(&tags);
        assert!(text.is_ascii());
        assert!(text.contains("\\U+56FE\\U+53F7 \\U+00C4\\U+00B0\\U+00F8 \\U+D83D\\U+DE00  end\r\n"));
        let back = parse(text.as_bytes()).unwrap();
        assert_eq!(back[0].str(), "图号 Ä°ø 😀  end");
        assert_eq!(back[1].str(), "Ø");
    }

    #[test]
    fn binary_strings_unescape() {
        let mut b = BINARY_SENTINEL.to_vec();
        b.extend_from_slice(&1i16.to_le_bytes());
        b.extend_from_slice(b"\\U+56FE\\U+53F7\0");
        b.extend_from_slice(&0i16.to_le_bytes());
        b.extend_from_slice(b"EOF\0");
        assert_eq!(parse(&b).unwrap()[0].str(), "图号");
    }
}
