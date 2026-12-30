//! DXF data shared by the reader and the writer beyond plain entity geometry:
//! dimension-variable group codes (DIMSTYLE records and the `ACAD` "DSTYLE" override xdata,
//! both per the DXF Reference), arrowhead block names, extended-data helpers and the
//! Kition CAD-owned payloads (exact associativity, table flags, hatch gradients, parametric
//! constraints).
//!
//! Kition CAD's own data lives under the registered application `KITION_CAD` (xdata) and the
//! named-object-dictionary entries `KITION_CAD_CONSTRAINTS`, `KITION_CAD_LAYERSTATES`,
//! `KITION_CAD_PLOTSTYLES`, `KITION_CAD_CURRENTCOLOR` and, in the DXF written for a DWG,
//! `KITION_CAD_STYLEFONTS` (XRECORDs). Other readers keep or ignore them.

use std::collections::{BTreeMap, HashMap};

use kition_cad_color::{Color, Rgb, nearest_aci};
use kition_cad_doc::{AssocSnap, Constraint, DimAssoc, DimStyle, HVal, Handle, Header, LayerState, Parametric, PlotStyleTable};
use kition_cad_dxf::Tag;
use kition_cad_render::Arrowhead;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Registered application name of Kition CAD's extended data.
pub(crate) const APP: &str = "KITION_CAD";
pub(crate) const RECORD_ID_APP: &str = "KITION_CAD_ID";

pub(crate) fn dictionary_names(tags: &[Tag]) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for (kind, record) in kition_cad_dxf::records(tags) {
        if kind != "DICTIONARY" {
            continue;
        }
        let mut name = None;
        for tag in record {
            if tag.code == 3 {
                name = Some(tag.str());
            }
            if matches!(tag.code, 350 | 360)
                && let Some(name) = name.take()
            {
                out.insert(tag.str().to_ascii_uppercase(), name);
            }
        }
    }
    out
}

pub(crate) fn named_record(kind: &str, tags: &[Tag], names: &std::collections::HashMap<String, String>) -> Option<(&'static str, String)> {
    let (ty, code) = match kind {
        "LAYER" => ("layer", 2),
        "LTYPE" => ("linetype", 2),
        "STYLE" => ("textstyle", 2),
        "DIMSTYLE" => ("dimstyle", 2),
        "VIEW" => ("view", 2),
        "UCS" => ("ucs", 2),
        "BLOCK" => ("block", 2),
        "LAYOUT" => ("layout", 1),
        "GROUP" => ("group", 0),
        "MLEADERSTYLE" => ("mleaderstyle", 0),
        "TABLESTYLE" => ("tablestyle", 0),
        _ => return None,
    };
    let tags = if kind == "LAYOUT" { tags.get(tags.iter().position(|t| t.code == 100 && t.str() == "AcDbLayout")?..)? } else { tags };
    let name = if code == 0 {
        let handle = tags.iter().find(|t| t.code == 5)?.str().to_ascii_uppercase();
        names.get(&handle)?.clone()
    } else {
        tags.iter().find(|t| t.code == code)?.str()
    };
    (!name.is_empty()).then_some((ty, name))
}

/// The two header variables of a custom drawing property, its name and its value. A header has the
/// pair again for each property, and the drawing has each by its number: `CUSTOMPROPERTYTAG1` and
/// `CUSTOMPROPERTY1`.
pub(crate) const CUSTOM_PROPERTY_TAG: &str = "CUSTOMPROPERTYTAG";
pub(crate) const CUSTOM_PROPERTY: &str = "CUSTOMPROPERTY";

/// The number of the custom property the header variable `key` belongs to, and whether it is its name.
pub(crate) fn custom_property(key: &str) -> Option<(u32, bool)> {
    let tag = key.strip_prefix(CUSTOM_PROPERTY_TAG);
    let number = tag.or_else(|| key.strip_prefix(CUSTOM_PROPERTY))?.parse().ok()?;
    Some((number, tag.is_some()))
}

/// The text of a drawing property, which a drawing may hold as a number. A point has none.
pub fn property_text(value: &HVal) -> Option<String> {
    match value {
        HVal::Str(text) => Some(text.clone()),
        HVal::Int(n) => Some(n.to_string()),
        HVal::Real(n) => Some(n.to_string()),
        HVal::Point(_) => None,
    }
}

/// The drawing properties of a header that have no text, counted by what they are: a drawing may hold a
/// point there, which no file has. A custom one is told by its number too, for two may begin alike.
pub(crate) fn properties_without_text(header: &Header) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for (key, _) in header.vars.iter().filter(|(key, value)| matches!(value, HVal::Point(_)) && crate::drawing_property(key).is_some()) {
        let name = key.strip_prefix(CUSTOM_PROPERTY).and_then(|number| property_text(header.get(&format!("{CUSTOM_PROPERTY_TAG}{number}"))?));
        let what = match name.filter(|name| !name.is_empty()) {
            Some(name) => format!("point of {key} ({})", name.chars().take(40).collect::<String>()),
            None => format!("point of {key}"),
        };
        let n = found.entry(what).or_insert(0_usize);
        *n = n.saturating_add(1);
    }
    found
}

/// The custom drawing properties of a header in their order, each a name and a value.
pub(crate) fn custom_properties(header: &Header) -> Vec<(String, String)> {
    let mut found: BTreeMap<u32, (String, String)> = BTreeMap::new();
    for (key, value) in &header.vars {
        let Some((number, is_name)) = custom_property(key) else { continue };
        let Some(text) = property_text(value) else { continue };
        let property = found.entry(number).or_default();
        if is_name {
            property.0 = text;
        } else {
            property.1 = text;
        }
    }
    found.into_values().collect()
}

/// Named-object-dictionary key of the constraint XRECORD.
pub(crate) const CONSTRAINTS_KEY: &str = "KITION_CAD_CONSTRAINTS";
pub(crate) const RECORD_IDS_KEY: &str = "KITION_CAD_RECORD_IDS";
/// Named-object-dictionary key of the saved layer states XRECORD.
pub(crate) const LAYER_STATES_KEY: &str = "KITION_CAD_LAYERSTATES";
/// Named-object-dictionary key of the drawing's plot style tables XRECORD.
pub(crate) const PLOT_STYLES_KEY: &str = "KITION_CAD_PLOTSTYLES";
/// Named-object-dictionary key of the XRECORD with the exact colour new objects take.
pub(crate) const CURRENT_COLOR_KEY: &str = "KITION_CAD_CURRENTCOLOR";
/// Named-object-dictionary key of the text styles' own fonts XRECORD (DWG only).
pub(crate) const STYLE_FONTS_KEY: &str = "KITION_CAD_STYLEFONTS";
/// Named-object-dictionary key of the plot style names dictionary (DXF Reference): its entries
/// name `ACDBPLACEHOLDER` objects, and layers and objects point at them with group 390.
pub(crate) const PLOT_STYLE_NAMES_KEY: &str = "ACAD_PLOTSTYLENAME";
/// Most plot style tables and plot style names read from a file.
pub(crate) const MAX_PLOT_STYLE_TABLES: usize = 1000;
pub(crate) const MAX_PLOT_STYLE_NAMES: usize = 100_000;

/// Caps for hostile input.
pub(crate) const MAX_XDATA_ITEMS: usize = 4096;
pub(crate) const MAX_PAYLOAD: usize = 64 << 20;
pub(crate) const MAX_CONSTRAINTS: usize = 1_000_000;
pub(crate) const MAX_LAYER_STATES: usize = 100_000;
pub(crate) const MAX_STYLE_FONTS: usize = 100_000;

/// How a dimension variable is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum K {
    /// A setting the drawing stores as a word ([`kition_cad_doc::DIM_WORDS`]) or as an array of
    /// words (the zero suppression bits, [`kition_cad_doc::ZERO_SUPPRESSION_WORDS`]), the integer
    /// code in the file.
    Word(&'static str),
    Real,
    Int,
    Bool,
    Str,
    /// ACI colour number (0 ByBlock, 256 ByLayer).
    Color,
    /// A character stored as its code (DIMDSEP).
    Char,
    /// Handle of a STYLE record (DIMTXSTY).
    TextStyle,
    /// Handle of an arrowhead BLOCK_RECORD (DIMBLK, DIMBLK1, DIMBLK2).
    Block,
}

/// [`DimStyle`] field (camelCase) → DIMSTYLE group code (DXF Reference, DIMSTYLE table). The
/// same codes identify variables in the DSTYLE override xdata.
/// DIMTXSTY: the group code of a dimension style's text style handle.
pub(crate) const DIMTXSTY: i32 = 340;

pub(crate) const DIM_CODES: &[(&str, i32, K)] = &[
    ("post", 3, K::Str),
    ("altPost", 4, K::Str),
    ("scale", 40, K::Real),
    ("arrowSize", 41, K::Real),
    ("extOffset", 42, K::Real),
    ("baselineSpacing", 43, K::Real),
    ("extExtend", 44, K::Real),
    ("round", 45, K::Real),
    ("dimLineExtend", 46, K::Real),
    ("tolPlus", 47, K::Real),
    ("tolMinus", 48, K::Real),
    ("textHeight", 140, K::Real),
    ("centerMark", 141, K::Real),
    ("tickSize", 142, K::Real),
    ("altFactor", 143, K::Real),
    ("linearFactor", 144, K::Real),
    ("tolScale", 146, K::Real),
    ("textGap", 147, K::Real),
    ("altRound", 148, K::Real),
    ("tolerance", 71, K::Bool),
    ("limits", 72, K::Bool),
    ("textInsideHorizontal", 73, K::Bool),
    ("textOutsideHorizontal", 74, K::Bool),
    ("suppressExt1", 75, K::Bool),
    ("suppressExt2", 76, K::Bool),
    ("textAbove", 77, K::Word("textAbove")),
    ("zeroSuppression", 78, K::Word("zeroSuppression")),
    ("alt", 170, K::Bool),
    ("altDecimals", 171, K::Int),
    ("dimLineColor", 176, K::Color),
    ("extLineColor", 177, K::Color),
    ("textColor", 178, K::Color),
    ("angularDecimals", 179, K::Int),
    ("decimals", 271, K::Int),
    ("tolDecimals", 272, K::Int),
    ("altUnit", 273, K::Word("altUnit")),
    ("angularUnit", 275, K::Word("angularUnit")),
    ("fractionFormat", 276, K::Word("fractionFormat")),
    ("linearUnit", 277, K::Word("linearUnit")),
    ("decimalSeparator", 278, K::Char),
    ("textJust", 280, K::Word("textJust")),
    ("tolZeroSuppression", 284, K::Word("tolZeroSuppression")),
    ("altZeroSuppression", 285, K::Word("altZeroSuppression")),
    ("textStyle", DIMTXSTY, K::TextStyle),
    ("arrowBlock", 342, K::Block),
    ("arrowBlock1", 343, K::Block),
    ("arrowBlock2", 344, K::Block),
];

/// DIMSAH: separate arrow blocks in use.
pub(crate) const DIMSAH: i32 = 173;

/// The dimension variables a DIMSTYLE record may set and a [`DimStyle`] has no field for (DXF
/// Reference, DIMSTYLE table): the group code, the variable, and its value where a record leaves it
/// out. One whose group is a handle (320 to 369) names nothing there.
const DIM_WITHOUT_FIELD: &[(i32, &str, f64)] = &[
    (49, "DIMFXL", 1.0),
    (50, "DIMJOGANG", std::f64::consts::FRAC_PI_4),
    (69, "DIMTFILL", 0.0),
    (79, "DIMAZIN", 0.0),
    (90, "DIMARCSYM", 0.0),
    (145, "DIMTVP", 0.0),
    (172, "DIMTOFL", 0.0),
    (174, "DIMTIX", 0.0),
    (175, "DIMSOXD", 0.0),
    (270, "DIMUNIT", 2.0),
    (274, "DIMALTTD", 2.0),
    (279, "DIMTMOVE", 0.0),
    (281, "DIMSD1", 0.0),
    (282, "DIMSD2", 0.0),
    (283, "DIMTOLJ", 1.0),
    (286, "DIMALTTZ", 0.0),
    (287, "DIMFIT", 3.0),
    (288, "DIMUPT", 0.0),
    (289, "DIMATFIT", 3.0),
    (290, "DIMFXLON", 0.0),
    (294, "DIMTXTDIRECTION", 0.0),
    (341, "DIMLDRBLK", 0.0),
    (345, "DIMLTYPE", 0.0),
    (346, "DIMLTEX1", 0.0),
    (347, "DIMLTEX2", 0.0),
    (371, "DIMLWD", -2.0),
    (372, "DIMLWE", -2.0),
];

/// The variables a DIMSTYLE record sets, to another value than it has unsaid, that the drawing's
/// style does not hold.
pub(crate) fn settings_without_field(tags: &[Tag]) -> impl Iterator<Item = &'static str> {
    tags.iter().take_while(|t| t.code < 1000).filter_map(|t| {
        let (code, name, unsaid) = DIM_WITHOUT_FIELD.iter().find(|(code, ..)| *code == t.code)?;
        let set = if (320..370).contains(code) { !t.str().trim().trim_start_matches('0').is_empty() } else { (t.f64() - unsaid).abs() > 1e-9 };
        set.then_some(*name)
    })
}

/// The dimension variables of a header that no style has, with their value where a file leaves them
/// out (DXF Reference, HEADER section).
const HEADER_DIM_WITHOUT_FIELD: &[(&str, f64)] =
    &[("DIMALTMZF", 100.0), ("DIMASO", 1.0), ("DIMASSOC", 2.0), ("DIMMZF", 100.0), ("DIMSAH", 0.0), ("DIMSHO", 1.0), ("DIMTFILLCLR", 0.0)];

/// The `$DIM*` variables a header sets, to another value than they have unsaid, that a DXF of ours
/// does not have: the current settings for new dimensions ([`kition_cad_doc::DIMVARS`] has those it
/// writes).
pub(crate) fn header_settings_without_field(tags: &[Tag]) -> impl Iterator<Item = String> {
    tags.windows(2).filter_map(|pair| {
        let [variable, value] = pair else { return None };
        let name = variable.str().trim().trim_start_matches('$').to_ascii_uppercase();
        if variable.code != 9 || !name.starts_with("DIM") || name == "DIMSTYLE" || kition_cad_doc::DIMVARS.iter().any(|(held, _)| *held == name) {
            return None;
        }
        let set = match &value.value {
            kition_cad_dxf::Value::Str(text) | kition_cad_dxf::Value::Hex(text) => {
                !matches!(text.trim().to_ascii_uppercase().as_str(), "" | "BYBLOCK")
            }
            _ => {
                let of_style = DIM_WITHOUT_FIELD.iter().find(|(_, variable, _)| *variable == name).map(|(.., unsaid)| *unsaid);
                let unsaid = of_style.or_else(|| HEADER_DIM_WITHOUT_FIELD.iter().find(|(variable, _)| *variable == name).map(|(_, unsaid)| *unsaid));
                (value.f64() - unsaid.unwrap_or(0.0)).abs() > 1e-9
            }
        };
        set.then_some(name)
    })
}

/// The names of the blocks of a file: whether it has one, and of which its handles are.
pub(crate) struct Blocks<'a> {
    /// Whether the file has a block of the name.
    pub has: &'a dyn Fn(&str) -> bool,
    /// The handle of each BLOCK_RECORD (upper case) and the name of its block.
    pub by_handle: &'a HashMap<String, String>,
}

/// The first group of `code` in a DIMSTYLE record.
fn setting(tags: &[Tag], code: i32) -> String {
    tags.iter().take_while(|t| t.code < 1000).find(|t| t.code == code).map(|t| t.str().trim().to_owned()).unwrap_or_default()
}

/// Whether `name`, which a DIMSTYLE record before R2000 has in group 5, may be the record's handle and
/// not the name of its arrow block: the handle is in group 105, but some programs write it in 5, as
/// other records have it. A block of that name tells that it is one.
fn may_be_handle(tags: &[Tag], name: &str, blocks: &Blocks) -> bool {
    !tags.iter().any(|t| t.code == 105) && Handle::parse_hex(name).is_some() && !(blocks.has)(name)
}

/// The names of the arrow blocks of a DIMSTYLE record: for both ends (DIMBLK) and for each (DIMBLK1,
/// DIMBLK2). It gives their handles ([`DIM_CODES`], 342 to 344), or their names in the groups 5, 6 and 7,
/// as files before R2000 do.
fn arrow_blocks(tags: &[Tag], release: &str, blocks: &Blocks) -> [String; 3] {
    let by_handle = |code: i32| {
        let handle = setting(tags, code).to_ascii_uppercase();
        if handle.is_empty() || handle == "0" { String::new() } else { blocks.by_handle.get(&handle).cloned().unwrap_or_default() }
    };
    let mut found = [342, 343, 344].map(by_handle);
    if release < "AC1015" {
        let both = setting(tags, 5);
        let both = if may_be_handle(tags, &both, blocks) { String::new() } else { both };
        for (block, name) in found.iter_mut().zip([both, setting(tags, 6), setting(tags, 7)]) {
            if !name.is_empty() {
                *block = name;
            }
        }
    }
    found
}

/// Whether a DIMSTYLE record has an arrow block of its own for each end (DIMSAH).
fn separate_arrows(tags: &[Tag]) -> bool {
    tags.iter().find(|t| t.code == DIMSAH).is_some_and(|t| t.i64() != 0)
}

/// The style's fields for the arrow blocks of its record ([`arrow_blocks`]). DIMBLK1 and DIMBLK2 count
/// while DIMSAH is on, and then an end without a block is the closed filled arrow, not DIMBLK.
pub(crate) fn arrow_fields(tags: &[Tag], release: &str, blocks: &Blocks) -> [(&'static str, String); 3] {
    let [both, first, second] = arrow_blocks(tags, release, blocks);
    let end = |name: String| match (separate_arrows(tags), name.is_empty() && !both.is_empty()) {
        (false, _) => String::new(),
        (true, true) => "_ClosedFilled".to_owned(),
        (true, false) => name,
    };
    let (first, second) = (end(first), end(second));
    [("arrowBlock", both), ("arrowBlock1", first), ("arrowBlock2", second)]
}

/// The arrow blocks a record has that a DXF of ours goes without: no block of the drawing and no arrow
/// of the format has the name, what stands for the name may be a handle, or DIMSAH leaves the block of
/// an end unused, and it is another one than DIMBLK.
pub(crate) fn arrows_not_kept(tags: &[Tag], release: &str, blocks: &Blocks) -> Vec<&'static str> {
    let [both, first, second] = arrow_blocks(tags, release, blocks);
    let separate = separate_arrows(tags);
    let gone = |name: &str| !name.is_empty() && !(blocks.has)(name) && arrow_block_name(name).is_none();
    let end = |name: &str| if separate { gone(name) } else { !name.is_empty() && !name.eq_ignore_ascii_case(&both) };
    let unclear = release < "AC1015" && may_be_handle(tags, &setting(tags, 5), blocks);
    [("DIMBLK", unclear || gone(&both)), ("DIMBLK1", end(&first)), ("DIMBLK2", end(&second))]
        .into_iter()
        .filter_map(|(variable, lost)| lost.then_some(variable))
        .collect()
}

pub(crate) fn dim_code(field: &str) -> Option<(i32, K)> {
    DIM_CODES.iter().find(|(f, _, _)| *f == field).map(|(_, c, k)| (*c, *k))
}
pub(crate) fn dim_field(code: i32) -> Option<(&'static str, K)> {
    DIM_CODES.iter().find(|(_, c, _)| *c == code).map(|(f, _, k)| (*f, *k))
}

/// The canonical JSON of a dimension-variable value (as a serialised [`DimStyle`] holds it),
/// or `None` when the value is unusable for the field.
/// `key` is a field or a DIM* variable name (under which a setting stored as a word may be its
/// code).
pub(crate) fn canonical(key: &str, v: &Value) -> Option<Value> {
    let field = DimStyle::field_name(key)?;
    let mut st = DimStyle::default();
    let mut m = serde_json::Map::new();
    m.insert(key.to_string(), v.clone());
    if !st.apply_fields(&m).is_empty() {
        return None;
    }
    serde_json::to_value(&st).ok()?.get(field).cloned()
}

/// A dimension variable encoded for a group: real, integer, string or handle.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DimVal {
    Real(f64),
    Int(i64),
    Str(String),
    Handle(String),
}

/// Encode a canonical field value. `style` / `block` map names to handles.
pub(crate) fn encode(kind: K, v: &Value, style: &dyn Fn(&str) -> Option<String>, block: &dyn Fn(&str) -> Option<String>) -> Option<DimVal> {
    Some(match kind {
        K::Real => DimVal::Real(v.as_f64().filter(|x| x.is_finite())?),
        K::Int => DimVal::Int(v.as_i64()?),
        K::Word(field) => DimVal::Int(DimStyle::code_of_stored(field, v)?),
        K::Bool => DimVal::Int(i64::from(v.as_bool()?)),
        K::Str => DimVal::Str(v.as_str()?.to_string()),
        K::Color => DimVal::Int(i64::from(serde_json::from_value::<Color>(v.clone()).ok()?.to_aci())),
        K::Char => DimVal::Int(i64::from(u32::from(v.as_str()?.chars().next().unwrap_or('.')))),
        // A text style the drawing does not define (AUDIT's `missingTextStyle`) is written as the null
        // handle, so the file keeps the broken reference instead of a style it never named.
        K::TextStyle => DimVal::Handle(style(v.as_str()?).unwrap_or_else(|| "0".to_string())),
        K::Block => {
            let name = v.as_str()?;
            DimVal::Handle(if name.trim().is_empty() { "0".to_string() } else { block(name)? })
        }
    })
}

/// Decode a group value into the JSON a [`DimStyle`] field takes. `styles` / `blocks` map
/// upper-case handles to names.
pub(crate) fn decode(kind: K, t: &Tag, styles: &HashMap<String, String>, blocks: &HashMap<String, String>) -> Option<Value> {
    Some(match kind {
        K::Real => {
            let x = t.f64();
            if !x.is_finite() {
                return None;
            }
            serde_json::json!(x)
        }
        K::Int => serde_json::json!(t.i64()),
        // A code no word names is left out: the style keeps its default.
        K::Word(field) => DimStyle::stored_of_code(field, t.i64())?,
        K::Bool => Value::Bool(t.i64() != 0),
        K::Str => Value::String(t.str()),
        K::Color => serde_json::to_value(Color::from_aci(i16::try_from(t.i64()).ok()?)).ok()?,
        K::Char => Value::String(char::from_u32(u32::try_from(t.i64()).ok()?).filter(|c| !c.is_control())?.to_string()),
        // A handle that names no STYLE record is read as no style (""), which the check reports.
        K::TextStyle => Value::String(styles.get(&t.str().trim().to_ascii_uppercase()).cloned().unwrap_or_default()),
        K::Block => {
            let h = t.str().trim().to_ascii_uppercase();
            if h.is_empty() || h == "0" { Value::String(String::new()) } else { Value::String(blocks.get(&h)?.clone()) }
        }
    })
}

/// Block names of the arrowheads (the DIMBLK names of the DXF Reference); geometry is ours.
pub(crate) const ARROWS: &[(Arrowhead, &str)] = &[
    (Arrowhead::ClosedFilled, "_ClosedFilled"),
    (Arrowhead::ClosedBlank, "_ClosedBlank"),
    (Arrowhead::Closed, "_Closed"),
    (Arrowhead::Dot, "_Dot"),
    (Arrowhead::DotSmall, "_DotSmall"),
    (Arrowhead::DotBlank, "_DotBlank"),
    (Arrowhead::Oblique, "_Oblique"),
    (Arrowhead::ArchTick, "_ArchTick"),
    (Arrowhead::Open, "_Open"),
    (Arrowhead::Open90, "_Open90"),
    (Arrowhead::Open30, "_Open30"),
    (Arrowhead::Origin, "_Origin"),
    (Arrowhead::Origin2, "_Origin2"),
    (Arrowhead::Small, "_Small"),
    (Arrowhead::BoxFilled, "_BoxFilled"),
    (Arrowhead::BoxBlank, "_BoxBlank"),
    (Arrowhead::DatumFilled, "_DatumFilled"),
    (Arrowhead::DatumBlank, "_DatumBlank"),
    (Arrowhead::Integral, "_Integral"),
    (Arrowhead::None, "_None"),
];

/// True for a standard arrowhead block name (case-insensitive).
pub(crate) fn is_standard_arrow(name: &str) -> bool {
    ARROWS.iter().any(|(_, n)| n.eq_ignore_ascii_case(name))
}

/// The block an arrow name is written as when no user block has that name: names starting
/// with `_` are kept (block names are case-insensitive), other recognised names become the
/// standard name; unrecognised names (which draw as closed filled) give `None`.
pub(crate) fn arrow_block_name(name: &str) -> Option<(String, Arrowhead)> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    let kind = Arrowhead::parse(n);
    let norm: String = n.trim_start_matches('_').chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    if kind == Arrowhead::ClosedFilled && !matches!(norm.as_str(), "closedfilled" | "filled") {
        return None;
    }
    let std_name = ARROWS.iter().find(|(k, _)| *k == kind).map(|(_, s)| s.to_string())?;
    let keep = n.starts_with('_') && n.chars().skip(1).all(|c| c.is_ascii_alphanumeric());
    Some((if keep { n.to_string() } else { std_name }, kind))
}

/// Applications whose xdata carries layer properties: transparency and description.
pub(crate) const LAYER_TRANSPARENCY_APP: &str = "AcCmTransparency";
pub(crate) const LAYER_DESCRIPTION_APP: &str = "AcAecLayerStandard";

/// A transparency percentage (0..=90) as an `AcCmTransparency` value: the alpha with the
/// "by alpha" flag (0x02 in the top byte).
pub(crate) fn transparency_to_dxf(percent: u8) -> i64 {
    let t = u32::from(percent.min(90));
    i64::from(0x0200_0000 | ((100 - t) * 255 / 100))
}

/// The percentage of an `AcCmTransparency` value; `None` unless it is "by alpha".
pub(crate) fn transparency_from_dxf(v: i64) -> Option<u8> {
    if (v >> 24) & 0xff != 2 {
        return None;
    }
    let alpha = u32::try_from(v & 0xff).ok()?;
    let opaque = (alpha * 100 + 127) / 255;
    u8::try_from(100u32.saturating_sub(opaque).min(90)).ok()
}

/// An xdata string cut to the 255 bytes a `1000` group may hold, at a character boundary.
pub(crate) fn xdata_str(s: &str) -> &str {
    let mut end = s.len().min(255);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.get(..end).unwrap_or_default()
}

/// The extended data of one application: the groups after its `1001` up to the next `1001`.
pub(crate) fn xdata<'a>(tags: &'a [Tag], app: &str) -> &'a [Tag] {
    let Some(start) = tags.iter().position(|t| t.code == 1001 && t.str().trim().eq_ignore_ascii_case(app)) else { return &[] };
    let rest = tags.get(start + 1..).unwrap_or(&[]);
    let end = rest.iter().position(|t| t.code == 1001).unwrap_or(rest.len());
    rest.get(..end).unwrap_or(&[])
}

/// The groups inside `1000 <name>` `1002 {` … `1002 }` of an xdata run (nested braces kept).
pub(crate) fn xdata_list<'a>(x: &'a [Tag], name: &str) -> &'a [Tag] {
    let Some(at) = x.iter().position(|t| t.code == 1000 && t.str().trim().eq_ignore_ascii_case(name)) else { return &[] };
    let Some(open) = x.get(at + 1).filter(|t| t.code == 1002 && t.str().trim() == "{") else { return &[] };
    let _ = open;
    let body = x.get(at + 2..).unwrap_or(&[]);
    let mut depth = 0usize;
    for (i, t) in body.iter().enumerate() {
        if t.code == 1002 {
            match t.str().trim() {
                "{" => depth += 1,
                "}" if depth == 0 => return body.get(..i).unwrap_or(&[]),
                "}" => depth -= 1,
                _ => {}
            }
        }
    }
    body
}

/// Owner handle of a record: the first 330 outside `102 {…}` groups.
pub(crate) fn owner(tags: &[Tag]) -> Option<String> {
    let mut in_group = false;
    for t in tags {
        match t.code {
            102 => in_group = t.str().trim_start().starts_with('{'),
            330 if !in_group => return Some(t.str()),
            c if c >= 1000 => return None,
            _ => {}
        }
    }
    None
}

/// Per-dimension overrides from the `ACAD` "DSTYLE" xdata: `1070 <code>` followed by the value.
pub(crate) fn read_dstyle(tags: &[Tag], styles: &HashMap<String, String>, blocks: &HashMap<String, String>) -> serde_json::Map<String, Value> {
    let list = xdata_list(xdata(tags, "ACAD"), "DSTYLE");
    let mut out = serde_json::Map::new();
    let mut it = list.iter().take(MAX_XDATA_ITEMS * 2);
    while let Some(t) = it.next() {
        if t.code != 1070 {
            continue;
        }
        let code = t.i64();
        let Some(v) = it.next() else { break };
        let Some((field, kind)) = i32::try_from(code).ok().and_then(dim_field) else { continue };
        if let Some(val) = decode(kind, v, styles, blocks).and_then(|j| canonical(field, &j)) {
            out.insert(field.to_string(), val);
        }
    }
    out
}

/// Whether the `ACAD` xdata of a dimension is what [`read_dstyle`] reads of it and nothing else: its
/// overrides, each of a variable the drawing has.
pub(crate) fn only_overrides(x: &[Tag]) -> bool {
    let known = |code: i64| i32::try_from(code).is_ok_and(|code| code == DIMSAH || dim_field(code).is_some());
    let [name, open, list @ .., close] = x else { return false };
    let named = name.code == 1000 && name.str().trim().eq_ignore_ascii_case("DSTYLE") && open.code == 1002 && close.code == 1002;
    named && list.chunks(2).all(|pair| matches!(pair, [code, _] if code.code == 1070 && known(code.i64())))
}

/// Xdata marker of the paper-space viewport (id 1) the writer adds to layouts that have none;
/// Kition CAD keeps that viewport implicit, so the reader drops it.
pub(crate) const PAPER_VIEW: &str = "PAPERVIEW";

/// True for a VIEWPORT record carrying the [`PAPER_VIEW`] marker as the first string of its Kition CAD
/// xdata, where the writer puts it. Later strings are layer names (VPFROZEN, VPCOLORS), so a layer
/// called PAPERVIEW does not count.
pub(crate) fn is_paper_view(tags: &[Tag]) -> bool {
    xdata(tags, APP).iter().find(|t| t.code == 1000).is_some_and(|t| t.str().trim().eq_ignore_ascii_case(PAPER_VIEW))
}

/// Snap kinds in Kition CAD's ASSOC xdata.
fn snap_code(s: &AssocSnap) -> i64 {
    match s {
        AssocSnap::Start => 0,
        AssocSnap::End => 1,
        AssocSnap::Mid => 2,
        AssocSnap::Center => 3,
        AssocSnap::OnCircle { .. } => 4,
        AssocSnap::Intersection { .. } => 5,
        AssocSnap::Vertex { .. } => 6,
    }
}

/// Exact associativity as Kition CAD xdata groups: per link `1000 point`, `1005 object`,
/// `1070 snap` and the snap's argument (`1040 angle`, `1005 other object`, `1071 vertex`).
pub(crate) fn assoc_xdata(assoc: &[DimAssoc]) -> Vec<Tag> {
    let mut v = vec![Tag::s(1000, "ASSOC"), Tag::s(1002, "{")];
    for a in assoc {
        v.push(Tag::s(1002, "{"));
        v.push(Tag::s(1000, a.point.clone()));
        v.push(Tag::s(1005, a.handle.hex()));
        v.push(Tag::i(1070, snap_code(&a.snap)));
        match &a.snap {
            AssocSnap::OnCircle { angle } => v.push(Tag::f(1040, *angle)),
            AssocSnap::Intersection { other } => v.push(Tag::s(1005, other.hex())),
            AssocSnap::Vertex { index } => v.push(Tag::i(1071, i64::try_from(*index).unwrap_or(i64::from(i32::MAX)).min(i64::from(i32::MAX)))),
            _ => {}
        }
        v.push(Tag::s(1002, "}"));
    }
    v.push(Tag::s(1002, "}"));
    v
}

/// An arc-length dimension as Kition CAD xdata: `1000 ARCLEN`, `1002 {`, the arc centre as an xdata
/// point (`1010`/`1020`/`1030`), `1002 }`. The record itself stays a standard aligned dimension
/// (DXF has no arc-length DIMENSION type), so other programs still read it.
pub(crate) fn arclen_xdata(center: kition_cad_geom::Vec3) -> Vec<Tag> {
    vec![Tag::s(1000, "ARCLEN"), Tag::s(1002, "{"), Tag::f(1010, center.x), Tag::f(1020, center.y), Tag::f(1030, center.z), Tag::s(1002, "}")]
}

/// The arc centre written by [`arclen_xdata`]; None for other dimensions and other writers.
pub(crate) fn read_arclen(tags: &[Tag]) -> Option<kition_cad_geom::Vec3> {
    let list = xdata_list(xdata(tags, APP), "ARCLEN");
    let g = |c: i32| list.iter().find(|t| t.code == c).map(Tag::f64).filter(|v| v.is_finite());
    Some(kition_cad_geom::Vec3::new(g(1010)?, g(1020)?, g(1030).unwrap_or(0.0)))
}

/// A viewport's frozen layer names as Kition CAD xdata: `1000 VPFROZEN`, `1002 {`, one `1000` per layer, `1002 }`.
pub(crate) fn frozen_xdata(layers: &[String]) -> Vec<Tag> {
    let mut v = vec![Tag::s(1000, "VPFROZEN"), Tag::s(1002, "{")];
    v.extend(layers.iter().map(|l| Tag::s(1000, l.clone())));
    v.push(Tag::s(1002, "}"));
    v
}

/// The frozen layer names written by [`frozen_xdata`]; empty for files from other writers.
pub(crate) fn read_frozen(tags: &[Tag]) -> Vec<String> {
    let list = xdata_list(xdata(tags, APP), "VPFROZEN");
    list.iter().take(MAX_XDATA_ITEMS).filter(|t| t.code == 1000).map(Tag::str).collect()
}

/// A viewport's layer colour overrides as Kition CAD xdata: `1000 VPCOLORS`, `1002 {`, then per override
/// `1000 layer` and `1000 colour` (the [`Color::name`] text, which keeps true colours), `1002 }`.
pub(crate) fn layer_colors_xdata(colors: &[(String, Color)]) -> Vec<Tag> {
    let mut v = vec![Tag::s(1000, "VPCOLORS"), Tag::s(1002, "{")];
    for (layer, color) in colors {
        v.push(Tag::s(1000, layer.clone()));
        v.push(Tag::s(1000, color.name()));
    }
    v.push(Tag::s(1002, "}"));
    v
}

/// The overrides written by [`layer_colors_xdata`]; empty for files from other writers, bad pairs are skipped.
pub(crate) fn read_layer_colors(tags: &[Tag]) -> Vec<(String, Color)> {
    let list = xdata_list(xdata(tags, APP), "VPCOLORS");
    let names: Vec<String> = list.iter().take(MAX_XDATA_ITEMS * 2).filter(|t| t.code == 1000).map(Tag::str).collect();
    names.as_chunks::<2>().0.iter().filter_map(|[name, color]| Some((name.clone(), Color::parse(color)?))).collect()
}

const POINT_NAMES: [&str; 5] = ["defpt", "p13", "p14", "p15", "p16"];

/// Associativity links from Kition CAD xdata; malformed links are skipped.
pub(crate) fn read_assoc(tags: &[Tag]) -> Vec<DimAssoc> {
    let list = xdata_list(xdata(tags, APP), "ASSOC");
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(t) = list.get(i) {
        if out.len() >= MAX_XDATA_ITEMS {
            break;
        }
        i += 1;
        if !(t.code == 1002 && t.str().trim() == "{") {
            continue;
        }
        let end = list.get(i..).and_then(|r| r.iter().position(|x| x.code == 1002)).map(|p| i + p).unwrap_or(list.len());
        let body = list.get(i..end).unwrap_or(&[]);
        i = end + 1;
        let point = body.iter().find(|x| x.code == 1000).map(Tag::str).unwrap_or_default();
        let Some(point) = POINT_NAMES.iter().find(|p| **p == point.trim()) else { continue };
        let handles: Vec<Handle> = body.iter().filter(|x| x.code == 1005).filter_map(|x| Handle::parse_hex(&x.str())).collect();
        let Some(&handle) = handles.first() else { continue };
        let Some(code) = body.iter().find(|x| x.code == 1070).map(Tag::i64) else { continue };
        let snap = match code {
            0 => AssocSnap::Start,
            1 => AssocSnap::End,
            2 => AssocSnap::Mid,
            3 => AssocSnap::Center,
            4 => match body.iter().find(|x| x.code == 1040).map(Tag::f64).filter(|a| a.is_finite()) {
                Some(angle) => AssocSnap::OnCircle { angle },
                None => continue,
            },
            5 => match handles.get(1) {
                Some(&other) => AssocSnap::Intersection { other },
                None => continue,
            },
            6 => match body.iter().find(|x| x.code == 1071).and_then(|x| usize::try_from(x.i64()).ok()) {
                Some(index) => AssocSnap::Vertex { index },
                None => continue,
            },
            _ => continue,
        };
        out.push(DimAssoc { point: point.to_string(), handle, snap });
    }
    out
}

/// The parametric payload stored in the `KITION_CAD_CONSTRAINTS` XRECORD.
#[derive(Serialize, Deserialize)]
struct Payload {
    version: u32,
    #[serde(default)]
    constraints: Vec<Constraint>,
    #[serde(default)]
    parametric: Parametric,
}

/// JSON chunks (≤ 250 characters) for the constraint XRECORD, or `None` when the drawing has
/// no parametric data.
pub(crate) fn constraint_chunks(constraints: &[Constraint], parametric: &Parametric) -> Option<Vec<String>> {
    if constraints.is_empty() && *parametric == Parametric::default() {
        return None;
    }
    let json = serde_json::to_string(&Payload { version: 1, constraints: constraints.to_vec(), parametric: parametric.clone() }).ok()?;
    Some(json_chunks(&json))
}

/// JSON text split into XRECORD strings of at most 250 characters. Backslashes are written as
/// `\u005c` so no chunk contains a DXF `\U+` escape.
pub(crate) fn json_chunks(json: &str) -> Vec<String> {
    let mut safe = String::with_capacity(json.len());
    let mut it = json.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('\\') => safe.push_str("\\u005c"),
                Some(n) => {
                    safe.push('\\');
                    safe.push(n);
                }
                None => safe.push('\\'),
            }
        } else {
            safe.push(c);
        }
    }
    let chars: Vec<char> = safe.chars().collect();
    chars.chunks(250).map(|c| c.iter().collect()).collect()
}

/// The saved layer states stored in the `KITION_CAD_LAYERSTATES` XRECORD.
#[derive(Serialize, Deserialize)]
struct LayerStatesPayload {
    version: u32,
    #[serde(default)]
    states: Vec<LayerState>,
}

/// JSON chunks for the layer states XRECORD, or `None` when the drawing has no saved layer
/// states.
pub(crate) fn layer_state_chunks(states: &[LayerState]) -> Option<Vec<String>> {
    if states.is_empty() {
        return None;
    }
    let json = serde_json::to_string(&LayerStatesPayload { version: 1, states: states.to_vec() }).ok()?;
    Some(json_chunks(&json))
}

/// Parse the layer states XRECORD text; `None` when it is not a payload we understand.
pub(crate) fn parse_layer_states(text: &str) -> Option<Vec<LayerState>> {
    if text.len() > MAX_PAYLOAD {
        return None;
    }
    let p: LayerStatesPayload = serde_json::from_str(text).ok()?;
    if p.version != 1 || p.states.len() > MAX_LAYER_STATES {
        return None;
    }
    Some(p.states)
}

/// The drawing's plot style tables stored in the `KITION_CAD_PLOTSTYLES` XRECORD.
#[derive(Serialize, Deserialize)]
struct PlotStylesPayload {
    version: u32,
    #[serde(default)]
    tables: Vec<PlotStyleTable>,
}

/// JSON chunks for the plot style tables XRECORD, or `None` when the drawing keeps none.
pub(crate) fn plot_style_chunks(tables: &[PlotStyleTable]) -> Option<Vec<String>> {
    if tables.is_empty() {
        return None;
    }
    let json = serde_json::to_string(&PlotStylesPayload { version: 1, tables: tables.to_vec() }).ok()?;
    Some(json_chunks(&json))
}

/// Parse the plot style tables XRECORD text (tables sanitized); `None` when it is not a
/// payload we understand.
pub(crate) fn parse_plot_styles(text: &str) -> Option<Vec<PlotStyleTable>> {
    if text.len() > MAX_PAYLOAD {
        return None;
    }
    let p: PlotStylesPayload = serde_json::from_str(text).ok()?;
    if p.version != 1 || p.tables.len() > MAX_PLOT_STYLE_TABLES {
        return None;
    }
    Some(p.tables.into_iter().map(PlotStyleTable::sanitized).filter(|t| !t.name.is_empty()).collect())
}

/// The exact colour new objects take, in the `KITION_CAD_CURRENTCOLOR` XRECORD: `$CECOLOR` has a
/// place for a colour number alone.
#[derive(Serialize, Deserialize)]
struct CurrentColorPayload {
    version: u32,
    color: Color,
}

/// JSON chunks for the current colour XRECORD, or `None` when `$CECOLOR` says it all.
pub(crate) fn current_color_chunks(header: &Header) -> Option<Vec<String>> {
    let rgb = u32::try_from(header.get("CECOLOR_RGB")?.as_i64()?).ok()?;
    let json = serde_json::to_string(&CurrentColorPayload { version: 1, color: Color::True(Rgb::from_u32(rgb)) }).ok()?;
    Some(json_chunks(&json))
}

/// Parse the current colour XRECORD text; `None` when it is not a payload we understand, or
/// `$CECOLOR` is no longer the number nearest to it: another program set the colour since.
pub(crate) fn parse_current_color(text: &str, header: &Header) -> Option<Rgb> {
    if text.len() > MAX_PAYLOAD {
        return None;
    }
    let p: CurrentColorPayload = serde_json::from_str(text).ok()?;
    match p.color {
        Color::True(rgb) if p.version == 1 && header.i64("CECOLOR", 256) == i64::from(nearest_aci(rgb)) => Some(rgb),
        _ => None,
    }
}

/// Text styles whose font is Kition CAD's own, as (style name, font name), in the
/// `KITION_CAD_STYLEFONTS` XRECORD of the DXF written for a DWG. A DXF carries them as
/// `KITION_CAD` xdata on the STYLE record (`1000 FONT`), but a DWG conversion drops a table
/// record's application xdata while it keeps XRECORDs.
#[derive(Serialize, Deserialize)]
struct StyleFontsPayload {
    version: u32,
    #[serde(default)]
    fonts: Vec<(String, String)>,
}

/// JSON chunks for the style fonts XRECORD, or `None` when no style has a font of its own.
pub(crate) fn style_font_chunks(fonts: &[(String, String)]) -> Option<Vec<String>> {
    if fonts.is_empty() {
        return None;
    }
    let json = serde_json::to_string(&StyleFontsPayload { version: 1, fonts: fonts.to_vec() }).ok()?;
    Some(json_chunks(&json))
}

/// Parse the style fonts XRECORD text; `None` when it is not a payload we understand.
pub(crate) fn parse_style_fonts(text: &str) -> Option<Vec<(String, String)>> {
    if text.len() > MAX_PAYLOAD {
        return None;
    }
    let p: StyleFontsPayload = serde_json::from_str(text).ok()?;
    if p.version != 1 || p.fonts.len() > MAX_STYLE_FONTS {
        return None;
    }
    Some(p.fonts)
}

/// Parse the constraint XRECORD text; `None` when it is not a payload we understand.
pub(crate) fn parse_constraints(text: &str) -> Option<(Vec<Constraint>, Parametric)> {
    if text.len() > MAX_PAYLOAD {
        return None;
    }
    let p: Payload = serde_json::from_str(text).ok()?;
    if p.version != 1 || p.constraints.len() > MAX_CONSTRAINTS {
        return None;
    }
    Some((p.constraints, p.parametric))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dimvar_has_a_code() {
        for (_, field) in kition_cad_doc::DIMVARS {
            assert!(dim_code(field).is_some(), "{field} has no DXF group code");
        }
    }

    #[test]
    fn arrow_names() {
        assert_eq!(arrow_block_name("_DOT").map(|x| x.0).as_deref(), Some("_DOT"));
        assert_eq!(arrow_block_name("Architectural tick").map(|x| x.0).as_deref(), Some("_ArchTick"));
        assert!(arrow_block_name("").is_none());
        assert!(arrow_block_name("nonsense").is_none());
        assert!(is_standard_arrow("_dot"));
    }
}
