//! How values whose Rust form is not their stored form are written (`KitModel` M28, M29; KitLinks
//! LR-S1): ratios kept as whole percentages are written as fractions, file paths as stored links,
//! pairs, corners, sides and spans as objects with named members, constraint type names as lower
//! camelCase words.

use kition_cad_color::Color;
use kition_cad_geom::Vec2;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A whole percentage (0 to 100) written as a fraction (0 to 1, `KitModel` M29); read back rounded
/// to the whole percent the drawing (and DXF) holds.
pub(crate) mod percent {
    use super::*;

    pub fn serialize<S: Serializer>(p: &u8, s: S) -> Result<S::Ok, S::Error> {
        (f64::from(*p) / 100.0).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
        let x = f64::deserialize(d)?;
        if !(0.0..=1.0).contains(&x) {
            return Err(serde::de::Error::custom(format!("{x} is not a fraction from 0 to 1")));
        }
        Ok((x * 100.0).round() as u8)
    }
}

/// A transparency kept as a whole percentage (0 to 90, as DXF holds it) written as an opacity: a
/// fraction from 0.1 to 1, 1 being opaque; read back rounded to the whole percent.
pub(crate) mod opacity {
    use super::*;

    pub fn serialize<S: Serializer>(p: &u8, s: S) -> Result<S::Ok, S::Error> {
        crate::entity::opacity_of(*p).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
        crate::entity::transparency_of(f64::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// An angle the Rust model keeps in radians written in degrees (counter-clockwise, y up): the
/// shortest decimal that reads back as the same radians, so a value read and written again is the
/// same angle to the bit.
pub(crate) mod degrees {
    use super::*;

    pub fn to_degrees(r: f64) -> f64 {
        if !r.is_finite() {
            return r;
        }
        let d = r.to_degrees();
        for places in 0..=15 {
            if let Ok(c) = format!("{d:.places$}").parse::<f64>()
                && c.to_radians() == r
            {
                return c;
            }
        }
        [d, d.next_up(), d.next_down()].into_iter().find(|c| c.to_radians() == r).unwrap_or(d)
    }

    pub fn serialize<S: Serializer>(r: &f64, s: S) -> Result<S::Ok, S::Error> {
        to_degrees(*r).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(f64::deserialize(d)?.to_radians())
    }
}

/// An MText attachment point the Rust model keeps as its DXF code (1 to 9) written as a word of
/// the nine positions: `topLeft`, `top`, `topRight`, `left`, `center`, `right`, `bottomLeft`,
/// `bottom`, `bottomRight`.
pub(crate) mod attach {
    use super::*;

    /// The words, in the order of the codes 1 to 9.
    pub const WORDS: [&str; 9] = ["topLeft", "top", "topRight", "left", "center", "right", "bottomLeft", "bottom", "bottomRight"];

    pub fn serialize<S: Serializer>(code: &u8, s: S) -> Result<S::Ok, S::Error> {
        WORDS[usize::from(code.clamp(&1, &9) - 1)].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
        let word = String::deserialize(d)?;
        WORDS
            .iter()
            .position(|w| *w == word)
            .map(|i| i as u8 + 1)
            .ok_or_else(|| serde::de::Error::custom(format!("attach {word:?} is not one of {}", WORDS.join(", "))))
    }
}

/// A dimension style setting the Rust model keeps as its DXF code written as its word
/// ([`crate::DIM_WORDS`]). A code no word names (only the Rust model can hold one) is written as
/// the default's word.
fn dim_word_out<S: Serializer>(field: &str, code: u8, s: S) -> Result<S::Ok, S::Error> {
    match crate::DimStyle::word(field, i64::from(code)) {
        Some(w) => w.serialize(s),
        None => {
            let default = serde_json::to_value(crate::DimStyle::default()).ok();
            default.as_ref().and_then(|v| v.get(field)).and_then(serde_json::Value::as_str).unwrap_or_default().serialize(s)
        }
    }
}

fn dim_word_in<'de, D: Deserializer<'de>>(field: &str, d: D) -> Result<u8, D::Error> {
    let word = String::deserialize(d)?;
    crate::DimStyle::code(field, &word).ok_or_else(|| {
        let words: Vec<&str> = crate::DimStyle::words(field).unwrap_or_default().iter().map(|(_, w)| *w).collect();
        serde::de::Error::custom(format!("`{field}` is {word:?}: write one of {}", words.join(", ")))
    })
}

macro_rules! dim_word_field {
    ($($module:ident = $field:literal),* $(,)?) => {$(
        pub(crate) mod $module {
            use serde::{Deserializer, Serializer};

            pub fn serialize<S: Serializer>(code: &u8, s: S) -> Result<S::Ok, S::Error> {
                super::dim_word_out($field, *code, s)
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
                super::dim_word_in($field, d)
            }
        }
    )*};
}

dim_word_field!(
    text_above = "textAbove",
    linear_unit = "linearUnit",
    text_just = "textJust",
    fraction_format = "fractionFormat",
    alt_unit = "altUnit",
    angular_unit = "angularUnit",
);

/// A hatch's island style, by its DXF code (group 75).
pub const HATCH_STYLE_WORDS: &[(u8, &str)] = &[(0, "normal"), (1, "outer"), (2, "ignore")];

/// An image's resolution unit, by its DXF code (IMAGEDEF group 281).
pub const RESOLUTION_UNIT_WORDS: &[(u8, &str)] = &[(0, "none"), (2, "centimeters"), (5, "inches")];

/// A block's insertion units, by the drawing's `INSUNITS` code.
pub const INSERT_UNIT_WORDS: &[(u8, &str)] = &[
    (0, "unitless"),
    (1, "inches"),
    (2, "feet"),
    (3, "miles"),
    (4, "millimeters"),
    (5, "centimeters"),
    (6, "meters"),
    (7, "kilometers"),
    (8, "microinches"),
    (9, "mils"),
    (10, "yards"),
    (11, "angstroms"),
    (12, "nanometers"),
    (13, "microns"),
    (14, "decimeters"),
    (15, "decameters"),
    (16, "hectometers"),
    (17, "gigameters"),
    (18, "astronomicalUnits"),
    (19, "lightYears"),
    (20, "parsecs"),
    (21, "usSurveyFeet"),
    (22, "usSurveyInches"),
    (23, "usSurveyYards"),
    (24, "usSurveyMiles"),
];

/// The code `words` gives for `code` if it names one, else the first word's (the formats' "none").
pub fn known_code(words: &[(u8, &str)], code: i64) -> u8 {
    words.iter().find(|(c, _)| i64::from(*c) == code).map_or(words[0].0, |(c, _)| *c)
}

/// A setting the Rust model keeps as a file format's integer code written as a word of a table
/// (`(code, word)`); a code the table does not name is written as its first word.
fn code_word_out<S: Serializer>(words: &[(u8, &str)], code: u8, s: S) -> Result<S::Ok, S::Error> {
    words.iter().find(|(c, _)| *c == code).unwrap_or(&words[0]).1.serialize(s)
}

fn code_word_in<'de, D: Deserializer<'de>>(name: &str, words: &[(u8, &str)], d: D) -> Result<u8, D::Error> {
    let word = String::deserialize(d)?;
    words.iter().find(|(_, w)| *w == word).map(|(c, _)| *c).ok_or_else(|| {
        let all: Vec<&str> = words.iter().map(|(_, w)| *w).collect();
        serde::de::Error::custom(format!("`{name}` is {word:?}: write one of {}", all.join(", ")))
    })
}

macro_rules! code_word_field {
    ($($module:ident = $name:literal, $words:ident);* $(;)?) => {$(
        pub(crate) mod $module {
            use serde::{Deserializer, Serializer};

            pub fn serialize<S: Serializer>(code: &u8, s: S) -> Result<S::Ok, S::Error> {
                super::code_word_out(super::$words, *code, s)
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
                super::code_word_in($name, super::$words, d)
            }
        }
    )*};
}

code_word_field!(
    hatch_style = "style", HATCH_STYLE_WORDS;
    resolution_units = "resolutionUnits", RESOLUTION_UNIT_WORDS;
    insert_units = "units", INSERT_UNIT_WORDS;
);

/// An image's display flags, by their DXF bits (IMAGE group 70).
pub const IMAGE_DISPLAY_WORDS: &[(u16, &str)] = &[(1, "shown"), (2, "shownWhenNotAligned"), (4, "clipped"), (8, "transparent")];

/// A 3D face's hidden edges, by their DXF bits (3DFACE group 70).
pub const HIDDEN_EDGE_WORDS: &[(u16, &str)] = &[(1, "first"), (2, "second"), (4, "third"), (8, "fourth")];

/// What a dimension style's zero suppression (DIMZIN, DIMTZIN, DIMALTZ) leaves out, one word per
/// kind of zero. The words are flags here; [`zero_suppression_words`] and
/// [`zero_suppression_code`] turn them into the format's code, whose low two bits are one choice
/// of four (0 leaves out zero feet and zero inches, 1 neither, 2 zero inches, 3 zero feet).
pub const ZERO_SUPPRESSION_WORDS: &[(u16, &str)] = &[(1, "zeroFeet"), (2, "zeroInches"), (4, "leadingZeros"), (8, "trailingZeros")];

/// The words of the bits `code` has set, in the table's order; bits the table does not name are
/// left out.
pub fn flag_words(words: &[(u16, &'static str)], code: u16) -> Vec<&'static str> {
    words.iter().filter(|(bit, _)| code & bit != 0).map(|(_, w)| *w).collect()
}

/// The bits a list of words sets, or the first word the table does not name.
pub fn flag_code<'a>(words: &[(u16, &str)], list: &'a [String]) -> Result<u16, &'a str> {
    list.iter().try_fold(0u16, |code, w| words.iter().find(|(_, x)| *x == w.as_str()).map(|(bit, _)| code | *bit).ok_or(w.as_str()))
}

/// The words of a zero suppression code (DIMZIN bits).
pub fn zero_suppression_words(code: u8) -> Vec<&'static str> {
    // The low two bits are a choice: 0 both zeros left out, 1 neither, 2 inches, 3 feet.
    let feet_inches = [3, 0, 2, 1][usize::from(code & 3)];
    flag_words(ZERO_SUPPRESSION_WORDS, feet_inches | u16::from(code & 12))
}

/// The zero suppression code (DIMZIN bits) of a list of words, or the first word that is not one.
pub fn zero_suppression_code(list: &[String]) -> Result<u8, &str> {
    let flags = flag_code(ZERO_SUPPRESSION_WORDS, list)?;
    let mode = [1, 3, 2, 0][usize::from(flags & 3)];
    Ok(mode | (flags & 12) as u8)
}

fn word_set_error<E: serde::de::Error>(name: &str, words: &[(u16, &str)], bad: &str) -> E {
    let all: Vec<&str> = words.iter().map(|(_, w)| *w).collect();
    E::custom(format!("`{name}` holds {bad:?}: write an array of {}", all.join(", ")))
}

/// A set of flags the Rust model keeps as a file format's bits written as an array of words.
macro_rules! flag_set_field {
    ($($module:ident = $name:literal, $words:ident, $int:ty);* $(;)?) => {$(
        pub(crate) mod $module {
            use serde::{Deserialize, Deserializer, Serialize, Serializer};

            pub fn serialize<S: Serializer>(code: &$int, s: S) -> Result<S::Ok, S::Error> {
                super::flag_words(super::$words, u16::from(*code)).serialize(s)
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<$int, D::Error> {
                let list = Vec::<String>::deserialize(d)?;
                let code = super::flag_code(super::$words, &list).map_err(|w| super::word_set_error::<D::Error>($name, super::$words, w))?;
                Ok(code as $int)
            }
        }
    )*};
}

flag_set_field!(
    image_display = "display", IMAGE_DISPLAY_WORDS, u16;
    hidden_edges = "hiddenEdges", HIDDEN_EDGE_WORDS, u8;
);

/// A dimension style's zero suppression bits (DIMZIN) written as an array of words
/// ([`ZERO_SUPPRESSION_WORDS`]).
pub(crate) mod zero_suppression {
    use super::*;

    pub fn serialize<S: Serializer>(code: &u8, s: S) -> Result<S::Ok, S::Error> {
        zero_suppression_words(*code).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
        let list = Vec::<String>::deserialize(d)?;
        zero_suppression_code(&list).map_err(|w| word_set_error::<D::Error>("zeroSuppression", ZERO_SUPPRESSION_WORDS, w))
    }
}

/// A flag the Rust model keeps as its opposite (`visible`) written as `hidden`.
pub(crate) mod inverted {
    use super::*;

    pub fn serialize<S: Serializer>(b: &bool, s: S) -> Result<S::Ok, S::Error> {
        (!*b).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        Ok(!bool::deserialize(d)?)
    }
}

/// A stored link (KitLinks LR-S1, `kition_kdm::link::Link`): `{"kind":…,"target":{"path":…}}`.
#[derive(Serialize, Deserialize)]
struct Link {
    kind: String,
    target: Target,
}

#[derive(Serialize, Deserialize)]
struct Target {
    path: String,
}

fn link_out<S: Serializer>(kind: &str, path: &str, s: S) -> Result<S::Ok, S::Error> {
    Link { kind: kind.to_owned(), target: Target { path: path.to_owned() } }.serialize(s)
}

fn link_in<'de, D: Deserializer<'de>>(kind: &str, d: D) -> Result<String, D::Error> {
    let link = Link::deserialize(d)?;
    if link.kind != kind {
        return Err(serde::de::Error::custom(format!("a `{}` link where a `{kind}` link is stored", link.kind)));
    }
    Ok(link.target.path)
}

/// A raster image's file: a `media` link (a file the drawing needs to draw). An empty path is
/// left out (`skip_serializing_if = "String::is_empty"`).
pub(crate) mod media_link {
    use super::*;

    pub fn serialize<S: Serializer>(path: &str, s: S) -> Result<S::Ok, S::Error> {
        link_out("media", path, s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        link_in("media", d)
    }
}

/// An external reference's drawing file: an `embed` link (the drawing shows it inline).
pub(crate) mod embed_link {
    use super::*;

    pub fn serialize<S: Serializer>(path: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
        link_out("embed", path.as_deref().unwrap_or_default(), s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
        link_in("embed", d).map(Some)
    }
}

/// A viewport's layer colour overrides: `[{"layer":…,"color":…}]`.
pub(crate) mod layer_colors {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct LayerColor {
        layer: String,
        color: Color,
    }

    pub fn serialize<S: Serializer>(v: &[(String, Color)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|(layer, color)| LayerColor { layer: layer.clone(), color: *color }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, Color)>, D::Error> {
        Ok(Vec::<LayerColor>::deserialize(d)?.into_iter().map(|c| (c.layer, c.color)).collect())
    }
}

/// A layout's saved paper-space view: `{"center":{…},"height":…}`.
pub(crate) mod layout_view {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct View {
        center: Vec2,
        height: f64,
    }

    pub fn serialize<S: Serializer>(v: &Option<(Vec2, f64)>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some((center, height)) => View { center: *center, height: *height }.serialize(s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(Vec2, f64)>, D::Error> {
        let v = View::deserialize(d)?;
        Ok(Some((v.center, v.height)))
    }
}

/// Values the Rust model keeps in a fixed order written as an object whose members are `names`, in
/// that order.
fn named_out<S: Serializer, T: Serialize>(names: &[&str], values: &[&T], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut m = s.serialize_map(Some(names.len()))?;
    for (name, value) in names.iter().zip(values) {
        m.serialize_entry(name, value)?;
    }
    m.end()
}

/// The members `names` of an object, in that order: every one is required and no other is read.
fn named_in<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(names: [&str; N], d: D) -> Result<[T; N], D::Error> {
    let mut m = std::collections::BTreeMap::<String, T>::deserialize(d)?;
    if let Some(k) = m.keys().find(|k| !names.contains(&k.as_str())) {
        return Err(serde::de::Error::custom(format!("`{k}` is not one of the members {}", names.join(", "))));
    }
    let values: Vec<T> = names
        .iter()
        .map(|n| m.remove(*n).ok_or_else(|| serde::de::Error::custom(format!("the member `{n}` is missing (write {})", names.join(", ")))))
        .collect::<Result<_, D::Error>>()?;
    values.try_into().map_err(|_| serde::de::Error::custom("wrong number of members"))
}

/// A solid's, trace's or 3D face's four corners: `{"first","second","third","fourth"}`.
pub(crate) mod corners {
    use super::*;
    use kition_cad_geom::Vec3;

    const NAMES: [&str; 4] = ["first", "second", "third", "fourth"];

    pub fn serialize<S: Serializer>(c: &[Vec3; 4], s: S) -> Result<S::Ok, S::Error> {
        named_out(&NAMES, &[&c[0], &c[1], &c[2], &c[3]], s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Vec3; 4], D::Error> {
        named_in(NAMES, d)
    }
}

/// A page's margins the Rust model keeps as `[left, bottom, right, top]` (DXF's order), written as
/// `{"left","top","right","bottom"}`.
pub(crate) mod margins {
    use super::*;

    const NAMES: [&str; 4] = ["left", "top", "right", "bottom"];

    pub fn serialize<S: Serializer>(m: &[f64; 4], s: S) -> Result<S::Ok, S::Error> {
        named_out(&NAMES, &[&m[0], &m[3], &m[2], &m[1]], s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 4], D::Error> {
        let [left, top, right, bottom] = named_in(NAMES, d)?;
        Ok([left, bottom, right, top])
    }
}

/// The rows and columns a merged table cell spans: `{"rowSpan","columnSpan"}`.
pub(crate) mod cell_span {
    use super::*;

    const NAMES: [&str; 2] = ["rowSpan", "columnSpan"];

    pub fn serialize<S: Serializer>(v: &Option<(u32, u32)>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some((rows, columns)) => named_out(&NAMES, &[rows, columns], s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(u32, u32)>, D::Error> {
        let [rows, columns] = named_in(NAMES, d)?;
        Ok(Some((rows, columns)))
    }
}

/// A hatch pattern line's step from one line of its family to the next: `{"shift","spacing"}`,
/// the shift along the line and the spacing across it.
pub(crate) mod pattern_step {
    use super::*;

    const NAMES: [&str; 2] = ["shift", "spacing"];

    pub fn serialize<S: Serializer>(v: &(f64, f64), s: S) -> Result<S::Ok, S::Error> {
        named_out(&NAMES, &[&v.0, &v.1], s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<(f64, f64), D::Error> {
        let [shift, spacing] = named_in(NAMES, d)?;
        Ok((shift, spacing))
    }
}

/// Constraint type names (`ConstraintKind::name`, `HorizontalDistance`) written as lower camelCase
/// words (`horizontalDistance`).
pub(crate) mod type_words {
    use super::*;

    fn with_first(word: &str, f: impl Fn(char) -> String) -> String {
        let mut chars = word.chars();
        chars.next().map(|c| f(c) + chars.as_str()).unwrap_or_default()
    }

    pub fn serialize<S: Serializer>(v: &[String], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|w| with_first(w, |c| c.to_lowercase().collect())))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
        Ok(Vec::<String>::deserialize(d)?.iter().map(|w| with_first(w, |c| c.to_uppercase().collect())).collect())
    }
}
