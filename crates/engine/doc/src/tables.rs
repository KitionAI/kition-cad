//! Symbol tables and non-graphical objects: layers, linetypes, text and dimension styles,
//! blocks, layouts, named views and UCSs.

use std::sync::Arc;

use kition_cad_color::Color;
use kition_cad_geom::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::{EntityStore, Lineweight};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layer {
    pub name: String,
    /// Always an index or true colour (never ByLayer/ByBlock).
    pub color: Color,
    pub linetype: String,
    pub lineweight: Lineweight,
    pub on: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    /// 0..=90 percent; stored as `opacity`, a fraction from 0.1 to 1.
    #[serde(rename = "opacity", with = "crate::stored::opacity")]
    pub transparency: u8,
    pub description: String,
    pub plot_style: String,
    /// Frozen in viewports created from now on (New VP Freeze; DXF layer flag 2).
    pub vp_freeze_new: bool,
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            name: "0".into(),
            color: Color::Index(7),
            linetype: "Continuous".into(),
            lineweight: Lineweight::Default,
            on: true,
            frozen: false,
            locked: false,
            plot: true,
            transparency: 0,
            description: String::new(),
            plot_style: "Normal".into(),
            vp_freeze_new: false,
        }
    }
}

impl Layer {
    pub fn new(name: &str) -> Self {
        Layer { name: name.into(), ..Default::default() }
    }
    pub fn visible(&self) -> bool {
        self.on && !self.frozen
    }
}

/// A linetype element: dash (> 0), gap (< 0) or dot (0); optional embedded text/shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashElement {
    pub length: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default)]
    pub scale: f64,
    /// Rotation of embedded text or a shape, in radians; stored in degrees.
    #[serde(default, with = "crate::stored::degrees")]
    pub rotation: f64,
    #[serde(default)]
    pub offset: Vec2,
    /// The rotation of embedded text or a shape is absolute (`A=`) instead of relative to the
    /// line direction (`R=`).
    #[serde(default)]
    pub absolute: bool,
}

impl DashElement {
    pub fn dash(length: f64) -> Self {
        DashElement { length, text: None, shape: None, style: None, scale: 1.0, rotation: 0.0, offset: Vec2::ZERO, absolute: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Linetype {
    pub name: String,
    pub description: String,
    pub pattern: Vec<DashElement>,
}

impl Linetype {
    pub fn continuous() -> Self {
        Linetype { name: "Continuous".into(), description: "Solid line".into(), pattern: Vec::new() }
    }
    pub fn simple(name: &str, description: &str, dashes: &[f64]) -> Self {
        Linetype { name: name.into(), description: description.into(), pattern: dashes.iter().map(|d| DashElement::dash(*d)).collect() }
    }
    pub fn pattern_length(&self) -> f64 {
        self.pattern.iter().map(|d| d.length.abs()).sum()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextStyle {
    pub name: String,
    /// Font file or family name (TTF family or a stroke-font name); stored as `fontFamily`.
    #[serde(rename = "fontFamily")]
    pub font: String,
    pub big_font: String,
    /// 0 = not fixed.
    pub height: f64,
    pub width_factor: f64,
    /// Radians; stored in degrees.
    #[serde(with = "crate::stored::degrees")]
    pub oblique: f64,
    pub backwards: bool,
    pub upside_down: bool,
    pub vertical: bool,
    pub annotative: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            name: "Standard".into(),
            font: "Kition CAD Stroke".into(),
            big_font: String::new(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            backwards: false,
            upside_down: false,
            vertical: false,
            annotative: false,
        }
    }
}

/// Dimension style variables (the subset that affects geometry and text).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DimStyle {
    pub name: String,
    /// DIMSCALE overall scale.
    pub scale: f64,
    /// DIMASZ arrow size.
    pub arrow_size: f64,
    /// DIMEXO extension line offset from origin.
    pub ext_offset: f64,
    /// DIMEXE extension beyond dimension line.
    pub ext_extend: f64,
    /// DIMTXT text height.
    pub text_height: f64,
    /// DIMGAP gap around text.
    pub text_gap: f64,
    /// DIMDEC decimal places.
    pub decimals: u8,
    /// DIMADEC angular decimals.
    pub angular_decimals: u8,
    /// DIMLFAC linear scale factor.
    pub linear_factor: f64,
    /// DIMTAD, the text's place across the dimension line; stored as a word ([`DIM_WORDS`]).
    #[serde(with = "crate::stored::text_above")]
    pub text_above: u8,
    /// DIMTIH / DIMTOH text inside/outside horizontal.
    pub text_inside_horizontal: bool,
    pub text_outside_horizontal: bool,
    /// DIMBLK arrowhead name ("" = closed filled).
    pub arrow_block: String,
    /// DIMTSZ tick size (> 0 replaces arrows with ticks).
    pub tick_size: f64,
    /// DIMCLRD / DIMCLRE / DIMCLRT.
    pub dim_line_color: Color,
    pub ext_line_color: Color,
    pub text_color: Color,
    pub text_style: String,
    /// DIMPOST prefix/suffix "<>" template.
    pub post: String,
    /// DIMCEN centre mark size (negative = lines).
    pub center_mark: f64,
    /// DIMZIN, the zeros numbers leave out; stored as an array of words
    /// ([`crate::ZERO_SUPPRESSION_WORDS`]).
    #[serde(with = "crate::stored::zero_suppression")]
    pub zero_suppression: u8,
    /// DIMLUNIT, the linear unit format; stored as a word ([`DIM_WORDS`]).
    #[serde(with = "crate::stored::linear_unit")]
    pub linear_unit: u8,
    /// DIMTOL / DIMLIM, DIMTP/DIMTM.
    pub tolerance: bool,
    pub tol_plus: f64,
    pub tol_minus: f64,
    /// DIMDLI baseline spacing.
    pub baseline_spacing: f64,
    pub annotative: bool,
    /// DIMBLK1 / DIMBLK2: per-end arrowheads ("" = use `arrow_block`).
    pub arrow_block1: String,
    pub arrow_block2: String,
    /// DIMDLE dimension line extension past the extension lines (ticks / oblique arrows).
    pub dim_line_extend: f64,
    /// DIMJUST, the text's place along the dimension line; stored as a word ([`DIM_WORDS`]).
    #[serde(with = "crate::stored::text_just")]
    pub text_just: u8,
    /// DIMRND rounding increment (0 = none).
    pub round: f64,
    /// DIMDSEP decimal separator.
    pub decimal_separator: String,
    /// DIMFRAC, how fractions stack; stored as a word ([`DIM_WORDS`]).
    #[serde(with = "crate::stored::fraction_format")]
    pub fraction_format: u8,
    /// DIMLIM: show limits (upper over lower) instead of the measurement.
    pub limits: bool,
    /// DIMTDEC tolerance decimals.
    pub tol_decimals: u8,
    /// DIMTFAC tolerance text height relative to the dimension text.
    pub tol_scale: f64,
    /// DIMTZIN, the zeros tolerance values leave out; stored like `zero_suppression`.
    #[serde(with = "crate::stored::zero_suppression")]
    pub tol_zero_suppression: u8,
    /// DIMALT alternate units, DIMALTF factor, DIMALTD decimals, DIMAPOST template.
    pub alt: bool,
    pub alt_factor: f64,
    pub alt_decimals: u8,
    pub alt_post: String,
    /// DIMALTRND rounding increment of alternate units (0 = none); DIMRND doesn't apply to them.
    pub alt_round: f64,
    /// DIMALTU, the alternate units' format; stored as a word ([`DIM_WORDS`]).
    #[serde(with = "crate::stored::alt_unit")]
    pub alt_unit: u8,
    /// DIMALTZ, the zeros alternate units leave out; stored like `zero_suppression`.
    #[serde(with = "crate::stored::zero_suppression")]
    pub alt_zero_suppression: u8,
    /// DIMAUNIT, the angle format; stored as a word ([`DIM_WORDS`]).
    #[serde(with = "crate::stored::angular_unit")]
    pub angular_unit: u8,
    /// DIMSE1 / DIMSE2 suppress extension lines.
    pub suppress_ext1: bool,
    pub suppress_ext2: bool,
}

/// DIMSTYLE system variable names and the [`DimStyle`] fields they set.
pub const DIMVARS: &[(&str, &str)] = &[
    ("DIMSCALE", "scale"),
    ("DIMASZ", "arrowSize"),
    ("DIMEXO", "extOffset"),
    ("DIMEXE", "extExtend"),
    ("DIMTXT", "textHeight"),
    ("DIMGAP", "textGap"),
    ("DIMDEC", "decimals"),
    ("DIMADEC", "angularDecimals"),
    ("DIMLFAC", "linearFactor"),
    ("DIMTAD", "textAbove"),
    ("DIMTIH", "textInsideHorizontal"),
    ("DIMTOH", "textOutsideHorizontal"),
    ("DIMBLK", "arrowBlock"),
    ("DIMBLK1", "arrowBlock1"),
    ("DIMBLK2", "arrowBlock2"),
    ("DIMTSZ", "tickSize"),
    ("DIMCLRD", "dimLineColor"),
    ("DIMCLRE", "extLineColor"),
    ("DIMCLRT", "textColor"),
    ("DIMTXSTY", "textStyle"),
    ("DIMPOST", "post"),
    ("DIMCEN", "centerMark"),
    ("DIMZIN", "zeroSuppression"),
    ("DIMLUNIT", "linearUnit"),
    ("DIMTOL", "tolerance"),
    ("DIMTP", "tolPlus"),
    ("DIMTM", "tolMinus"),
    ("DIMDLI", "baselineSpacing"),
    ("DIMDLE", "dimLineExtend"),
    ("DIMJUST", "textJust"),
    ("DIMRND", "round"),
    ("DIMDSEP", "decimalSeparator"),
    ("DIMFRAC", "fractionFormat"),
    ("DIMLIM", "limits"),
    ("DIMTDEC", "tolDecimals"),
    ("DIMTFAC", "tolScale"),
    ("DIMTZIN", "tolZeroSuppression"),
    ("DIMALT", "alt"),
    ("DIMALTF", "altFactor"),
    ("DIMALTD", "altDecimals"),
    ("DIMAPOST", "altPost"),
    ("DIMALTRND", "altRound"),
    ("DIMALTU", "altUnit"),
    ("DIMALTZ", "altZeroSuppression"),
    ("DIMAUNIT", "angularUnit"),
    ("DIMSE1", "suppressExt1"),
    ("DIMSE2", "suppressExt2"),
];

/// The dimension style settings that DXF and the DIM* system variables hold as integer codes.
/// The drawing stores each as a word, commands take the word and readouts give it; the codes
/// are the DXF codec's and the system variables' business. `(field, [(code, word)])`.
pub const DIM_WORDS: &[(&str, &[(u8, &str)])] = &[
    ("textAbove", &[(0, "center"), (1, "above"), (2, "outside"), (3, "jis"), (4, "below")]),
    ("linearUnit", &[(1, "scientific"), (2, "decimal"), (3, "engineering"), (4, "architectural"), (5, "fractional"), (6, "system")]),
    (
        "textJust",
        &[
            (0, "center"),
            (1, "nearFirstExtensionLine"),
            (2, "nearSecondExtensionLine"),
            (3, "overFirstExtensionLine"),
            (4, "overSecondExtensionLine"),
        ],
    ),
    ("fractionFormat", &[(0, "horizontal"), (1, "diagonal"), (2, "notStacked")]),
    (
        "altUnit",
        &[
            (1, "scientific"),
            (2, "decimal"),
            (3, "engineering"),
            (4, "architecturalStacked"),
            (5, "fractionalStacked"),
            (6, "architectural"),
            (7, "fractional"),
            (8, "system"),
        ],
    ),
    ("angularUnit", &[(0, "decimalDegrees"), (1, "degreesMinutesSeconds"), (2, "gradians"), (3, "radians"), (4, "surveyor")]),
];

/// The dimension style settings that DXF and the DIM* system variables hold as zero suppression
/// bits; the drawing stores each as an array of words ([`crate::ZERO_SUPPRESSION_WORDS`]).
pub const ZERO_SUPPRESSION_FIELDS: &[&str] = &["zeroSuppression", "tolZeroSuppression", "altZeroSuppression"];

impl Default for DimStyle {
    fn default() -> Self {
        DimStyle {
            name: "Standard".into(),
            scale: 1.0,
            arrow_size: 0.18,
            ext_offset: 0.0625,
            ext_extend: 0.18,
            text_height: 0.18,
            text_gap: 0.09,
            decimals: 4,
            angular_decimals: 0,
            linear_factor: 1.0,
            text_above: 0,
            text_inside_horizontal: true,
            text_outside_horizontal: true,
            arrow_block: String::new(),
            tick_size: 0.0,
            dim_line_color: Color::ByBlock,
            ext_line_color: Color::ByBlock,
            text_color: Color::ByBlock,
            text_style: "Standard".into(),
            post: String::new(),
            center_mark: 0.09,
            zero_suppression: 0,
            linear_unit: 2,
            tolerance: false,
            tol_plus: 0.0,
            tol_minus: 0.0,
            baseline_spacing: 0.38,
            annotative: false,
            arrow_block1: String::new(),
            arrow_block2: String::new(),
            dim_line_extend: 0.0,
            text_just: 0,
            round: 0.0,
            decimal_separator: ".".into(),
            fraction_format: 0,
            limits: false,
            tol_decimals: 4,
            tol_scale: 1.0,
            tol_zero_suppression: 0,
            alt: false,
            alt_factor: 25.4,
            alt_decimals: 2,
            alt_post: String::new(),
            alt_round: 0.0,
            alt_unit: 2,
            alt_zero_suppression: 0,
            angular_unit: 0,
            suppress_ext1: false,
            suppress_ext2: false,
        }
    }
}

impl DimStyle {
    /// The words a field stored as a word takes, with their codes (`textAbove`, `linearUnit`, ...).
    pub fn words(field: &str) -> Option<&'static [(u8, &'static str)]> {
        DIM_WORDS.iter().find(|(f, _)| *f == field).map(|(_, w)| *w)
    }

    /// The word of a code of a field stored as a word (`textAbove` 1 -> `above`).
    pub fn word(field: &str, code: i64) -> Option<&'static str> {
        DimStyle::words(field)?.iter().find(|(c, _)| i64::from(*c) == code).map(|(_, w)| *w)
    }

    /// The code of a word of a field stored as a word (`textAbove` `above` -> 1).
    pub fn code(field: &str, word: &str) -> Option<u8> {
        DimStyle::words(field)?.iter().find(|(_, w)| *w == word).map(|(c, _)| *c)
    }

    /// The words a field stored as an array of words takes (the zero suppression fields).
    pub fn flag_words(field: &str) -> Option<&'static [(u16, &'static str)]> {
        ZERO_SUPPRESSION_FIELDS.contains(&field).then_some(crate::ZERO_SUPPRESSION_WORDS)
    }

    /// The stored form of a DIM* variable's code for a field stored as a word or as an array of
    /// words (`textAbove` 1 -> `"above"`, `zeroSuppression` 8 -> `["zeroFeet", "zeroInches",
    /// "trailingZeros"]`); `None` for other fields and codes no word names.
    pub fn stored_of_code(field: &str, code: i64) -> Option<serde_json::Value> {
        if let Some(w) = DimStyle::word(field, code) {
            return Some(serde_json::json!(w));
        }
        DimStyle::flag_words(field)?;
        let code = u8::try_from(code).ok().filter(|c| *c < 16)?;
        Some(serde_json::json!(crate::zero_suppression_words(code)))
    }

    /// The DIM* variable's code of the stored form of a field stored as a word or as an array of
    /// words; `None` for other fields and values that are not its words.
    pub fn code_of_stored(field: &str, v: &serde_json::Value) -> Option<i64> {
        if let Some(w) = v.as_str() {
            return DimStyle::code(field, w).map(i64::from);
        }
        DimStyle::flag_words(field)?;
        let list: Vec<String> = serde_json::from_value(v.clone()).ok()?;
        crate::zero_suppression_code(&list).ok().map(i64::from)
    }

    /// The field a name refers to: a camelCase field name or a DIM* variable name.
    pub fn field_name(name: &str) -> Option<&'static str> {
        DIMVARS
            .iter()
            .find(|(var, field)| var.eq_ignore_ascii_case(name) || field.eq_ignore_ascii_case(name))
            .map(|(_, f)| *f)
            .or_else(|| ["name", "annotative"].into_iter().find(|f| f.eq_ignore_ascii_case(name)))
    }

    /// The field a command parameter names: the stored camelCase field name exactly (`tickSize`,
    /// `arrowBlock`, `annotative`). The DIM* system variable names are not parameters.
    pub fn field(name: &str) -> Option<&'static str> {
        DIMVARS.iter().map(|(_, field)| *field).chain(["name", "annotative"]).find(|f| *f == name)
    }

    /// The stored field a DIM* system variable sets (`DIMTSZ` -> `tickSize`), if `name` is one.
    pub fn variable_field(name: &str) -> Option<&'static str> {
        DIMVARS.iter().find(|(var, _)| var.eq_ignore_ascii_case(name)).map(|(_, field)| *field)
    }

    /// Set fields from a JSON object of field or DIM* variable names (numbers, booleans as
    /// 0/1, colours as ACI numbers or names; a setting stored as a word or an array of words
    /// takes the word or the words, or its code under a DIM* variable name). Returns the names that were not recognised or
    /// had unusable values.
    pub fn apply_fields(&mut self, src: &serde_json::Map<String, serde_json::Value>) -> Vec<String> {
        use serde_json::Value;
        let mut rejected = Vec::new();
        let Ok(mut cur) = serde_json::to_value(&*self) else { return src.keys().cloned().collect() };
        for (k, v) in src {
            let Some(field) = DimStyle::field_name(k).filter(|f| *f != "name") else {
                rejected.push(k.clone());
                continue;
            };
            let Some(obj) = cur.as_object_mut() else { break };
            let Some(old) = obj.get(field).cloned() else {
                rejected.push(k.clone());
                continue;
            };
            // A DIM* system variable gives a setting stored as a word by its code.
            let code = match v {
                Value::Number(n) => n.as_i64(),
                Value::String(t) => t.trim().parse::<i64>().ok(),
                _ => None,
            };
            // ... and a setting stored as an array of words by its bits.
            let stored = code.filter(|_| DimStyle::variable_field(k).is_some()).and_then(|c| DimStyle::stored_of_code(field, c));
            let v = &stored.unwrap_or_else(|| v.clone());
            let coerced = match (&old, v) {
                (Value::Bool(_), Value::Number(n)) => Value::Bool(n.as_f64().is_some_and(|x| x != 0.0)),
                (Value::Bool(_), Value::String(t)) => Value::Bool(matches!(t.to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes")),
                (Value::Number(_), Value::String(t)) => match t.trim().parse::<f64>() {
                    Ok(x) => serde_json::json!(x),
                    Err(_) => v.clone(),
                },
                (Value::Number(_), Value::Bool(b)) => serde_json::json!(u8::from(*b)),
                (Value::String(_), Value::Number(n)) => Value::String(n.to_string()),
                (Value::Object(_), Value::Number(n)) => {
                    let c = n.as_i64().and_then(|i| i16::try_from(i).ok()).map(Color::from_aci);
                    c.and_then(|c| serde_json::to_value(c).ok()).unwrap_or_else(|| v.clone())
                }
                _ => v.clone(),
            };
            // Integers stored in u8 fields: round floats.
            let coerced = match (&old, &coerced) {
                (Value::Number(o), Value::Number(n)) if o.is_u64() && !n.is_u64() => {
                    serde_json::json!(n.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0).round().clamp(0.0, 255.0) as u64)
                }
                _ => coerced,
            };
            // Sizes that can't be negative (text height and tolerance scale: not zero either).
            let x = coerced.as_f64();
            let out_of_range = match field {
                "textHeight" | "tolScale" => x.is_some_and(|x| x <= 0.0),
                "scale" | "arrowSize" | "tickSize" => x.is_some_and(|x| x < 0.0),
                _ => false,
            };
            if out_of_range {
                rejected.push(k.clone());
                continue;
            }
            obj.insert(field.to_string(), coerced);
            match serde_json::from_value::<DimStyle>(cur.clone()) {
                Ok(ns) => *self = ns,
                Err(_) => {
                    rejected.push(k.clone());
                    if let Some(o) = cur.as_object_mut() {
                        o.insert(field.to_string(), old);
                    }
                }
            }
        }
        rejected
    }

    /// The overall scale: the style's DIMSCALE, else the drawing's `dimscale`, else 1. Zero means
    /// "scale to the layout viewport", which isn't computed here.
    pub fn effective_scale(&self, dimscale: f64) -> f64 {
        [self.scale, dimscale].into_iter().find(|k| *k > 0.0 && k.is_finite()).unwrap_or(1.0)
    }

    /// This style with a dimension's overrides applied.
    pub fn with_overrides(&self, o: &serde_json::Map<String, serde_json::Value>) -> DimStyle {
        let mut st = self.clone();
        if !o.is_empty() {
            st.apply_fields(o);
        }
        st
    }

    /// The ISO-25 style for metric drawings.
    pub fn iso25() -> Self {
        DimStyle {
            name: "ISO-25".into(),
            arrow_size: 2.5,
            ext_offset: 0.625,
            ext_extend: 1.25,
            text_height: 2.5,
            text_gap: 0.625,
            decimals: 2,
            text_above: 1,
            text_inside_horizontal: false,
            text_outside_horizontal: false,
            center_mark: 2.5,
            zero_suppression: 8,
            baseline_spacing: 3.75,
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MLeaderStyle {
    pub name: String,
    pub arrow_size: f64,
    pub text_height: f64,
    pub landing_gap: f64,
    pub dogleg: f64,
    pub text_style: String,
}

impl Default for MLeaderStyle {
    fn default() -> Self {
        MLeaderStyle { name: "Standard".into(), arrow_size: 0.18, text_height: 0.18, landing_gap: 0.09, dogleg: 0.36, text_style: "Standard".into() }
    }
}

impl MLeaderStyle {
    /// The Standard multileader style of a metric drawing, sized in millimetres.
    pub fn metric() -> Self {
        MLeaderStyle { arrow_size: 4.0, text_height: 4.0, landing_gap: 2.0, dogleg: 8.0, ..Default::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TableStyle {
    pub name: String,
    pub text_height: f64,
    pub margin: f64,
    pub title: bool,
    pub header: bool,
}

impl Default for TableStyle {
    fn default() -> Self {
        TableStyle { name: "Standard".into(), text_height: 0.18, margin: 0.06, title: true, header: true }
    }
}

impl TableStyle {
    /// The Standard table style of a metric drawing, sized in millimetres.
    pub fn metric() -> Self {
        TableStyle { text_height: 4.5, margin: 1.5, ..Default::default() }
    }
}

/// A block definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub name: String,
    pub base: Vec3,
    #[serde(skip)]
    pub entities: EntityStore,
    #[serde(default)]
    pub description: String,
    /// Anonymous (`*D12`, `*U3`…) blocks are generated geometry.
    #[serde(default)]
    pub anonymous: bool,
    /// An external reference's drawing file, stored as an `embed` link (`xref`).
    #[serde(rename = "xref", default, skip_serializing_if = "Option::is_none", with = "crate::stored::embed_link")]
    pub xref_path: Option<String>,
    #[serde(default)]
    pub explodable: bool,
    /// The insertion units as the `INSUNITS` code; stored as a word ([`crate::INSERT_UNIT_WORDS`]).
    #[serde(default, with = "crate::stored::insert_units")]
    pub units: u8,
}

impl Block {
    pub fn new(name: &str) -> Self {
        Block {
            name: name.into(),
            base: Vec3::ZERO,
            entities: EntityStore::new(),
            description: String::new(),
            anonymous: name.starts_with('*'),
            xref_path: None,
            explodable: true,
            units: 0,
        }
    }
}

/// Paper size and plot settings for a layout (page setup).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PageSetup {
    pub device: String,
    pub paper: String,
    /// Paper size in millimetres (portrait width/height before rotation), stored as `width` and
    /// `height`; the margins, kept `[left, bottom, right, top]`, as `margins`
    /// `{"left","top","right","bottom"}`, in millimetres too.
    #[serde(rename = "width")]
    pub width_mm: f64,
    #[serde(rename = "height")]
    pub height_mm: f64,
    #[serde(rename = "margins", with = "crate::stored::margins")]
    pub margins_mm: [f64; 4],
    pub landscape: bool,
    /// "layout" | "extents" | "display" | "window" | "limits".
    pub plot_area: String,
    pub scale_to_fit: bool,
    /// Paper units per drawing unit.
    pub scale: f64,
    pub plot_style_table: String,
    pub center: bool,
    pub lineweights: bool,
    /// Draw the layout on screen (and in its PNG/SVG exports) with its plot style table
    /// applied ("Display plot styles"; DXF plot layout flag 2).
    pub show_plot_styles: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        PageSetup {
            device: "None".into(),
            paper: "ANSI A (8.50 x 11.00 Inches)".into(),
            width_mm: 215.9,
            height_mm: 279.4,
            margins_mm: [6.35, 6.35, 6.35, 6.35],
            landscape: true,
            plot_area: "layout".into(),
            scale_to_fit: false,
            scale: 1.0,
            plot_style_table: String::new(),
            center: false,
            lineweights: true,
            show_plot_styles: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub name: String,
    pub tab_order: u32,
    pub page: PageSetup,
    #[serde(skip)]
    pub entities: EntityStore,
    /// Saved paper-space view (centre, height), stored as `{"center":…,"height":…}`.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::stored::layout_view")]
    pub view: Option<(Vec2, f64)>,
}

impl Layout {
    pub fn new(name: &str, tab_order: u32) -> Self {
        Layout { name: name.into(), tab_order, page: PageSetup::default(), entities: EntityStore::new(), view: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedView {
    pub name: String,
    pub center: Vec2,
    pub height: f64,
    pub width: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_state: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ucs {
    pub name: String,
    pub origin: Vec3,
    pub x_axis: Vec3,
    pub y_axis: Vec3,
}

/// A saved layer state (LAYERSTATE).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerState {
    pub name: String,
    pub layers: Vec<Layer>,
}

/// A named group of entities (GROUP).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub description: String,
    pub selectable: bool,
    pub members: Vec<crate::Handle>,
}

/// Shared ownership helper: blocks are cloned on write.
pub type BlockRef = Arc<Block>;
