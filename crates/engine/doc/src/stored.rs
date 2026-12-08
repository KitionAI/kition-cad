//! How values whose Rust form is not their stored form are written (`KitModel` M28, M29; KitLinks
//! LR-S1): ratios kept as whole percentages are written as fractions, file paths as stored links,
//! pairs as objects with named members, constraint type names as lower camelCase words.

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
