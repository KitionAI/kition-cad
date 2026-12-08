//! Parametric drawing data: geometric and dimensional constraints, user parameters and the
//! parametric settings (GEOMCONSTRAINT, DIMCONSTRAINT, PARAMETERS, CONSTRAINTSETTINGS).
//!
//! Only the data lives here; the solver is `kition-cad-constraints`.

use serde::{Deserialize, Serialize};

use crate::Handle;

/// Which part of an entity a constraint refers to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "index")]
pub enum Sub {
    /// The object itself (a line, circle, arc, point).
    #[default]
    Whole,
    Start,
    End,
    Mid,
    Center,
    /// Polyline vertex `i`.
    Vertex(u32),
    /// Polyline segment `i` (from vertex `i` to the next one), treated as a line.
    Segment(u32),
}

impl Sub {
    /// Parse `start`, `end`, `mid`, `center`, `whole`, `v3` / `vertex3`, `s2` / `seg2` / `segment2`.
    pub fn parse(t: &str) -> Option<Sub> {
        let l = t.trim().to_ascii_lowercase();
        Some(match l.as_str() {
            "" | "whole" | "object" | "o" => Sub::Whole,
            "start" | "s" => Sub::Start,
            "end" | "e" => Sub::End,
            "mid" | "midpoint" | "m" => Sub::Mid,
            "center" | "centre" | "c" => Sub::Center,
            _ => {
                for (p, vertex) in [("vertex", true), ("segment", false), ("seg", false), ("v", true)] {
                    if let Some(n) = l.strip_prefix(p) {
                        let i: u32 = n.trim().parse().ok()?;
                        return Some(if vertex { Sub::Vertex(i) } else { Sub::Segment(i) });
                    }
                }
                return None;
            }
        })
    }
    pub fn label(self) -> String {
        match self {
            Sub::Whole => "whole".into(),
            Sub::Start => "start".into(),
            Sub::End => "end".into(),
            Sub::Mid => "mid".into(),
            Sub::Center => "center".into(),
            Sub::Vertex(i) => format!("v{i}"),
            Sub::Segment(i) => format!("seg{i}"),
        }
    }
}

/// A reference to (part of) an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GeomRef {
    #[serde(rename = "id")]
    pub handle: Handle,
    #[serde(default)]
    pub sub: Sub,
}

impl GeomRef {
    pub fn new(handle: Handle, sub: Sub) -> Self {
        GeomRef { handle, sub }
    }
    pub fn whole(handle: Handle) -> Self {
        GeomRef { handle, sub: Sub::Whole }
    }
}

/// Axis of a linear dimensional constraint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DistAxis {
    #[default]
    Aligned,
    Horizontal,
    Vertical,
}

/// Constraint types. Stored as `{"kind":"parallel"}`, a distance as
/// `{"kind":"distance","axis":"horizontal"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "KindForm", from = "KindForm")]
pub enum ConstraintKind {
    // geometric
    Coincident,
    Collinear,
    Concentric,
    Fix,
    Parallel,
    Perpendicular,
    Horizontal,
    Vertical,
    Tangent,
    /// G2 continuity; solved as tangency for now.
    Smooth,
    Symmetric,
    Equal,
    // dimensional
    Distance(DistAxis),
    /// Degrees.
    Angular,
    Radius,
    Diameter,
}

/// A constraint type as it is stored.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum KindForm {
    Coincident,
    Collinear,
    Concentric,
    Fix,
    Parallel,
    Perpendicular,
    Horizontal,
    Vertical,
    Tangent,
    Smooth,
    Symmetric,
    Equal,
    Distance { axis: DistAxis },
    Angular,
    Radius,
    Diameter,
}

impl From<ConstraintKind> for KindForm {
    fn from(k: ConstraintKind) -> Self {
        match k {
            ConstraintKind::Coincident => KindForm::Coincident,
            ConstraintKind::Collinear => KindForm::Collinear,
            ConstraintKind::Concentric => KindForm::Concentric,
            ConstraintKind::Fix => KindForm::Fix,
            ConstraintKind::Parallel => KindForm::Parallel,
            ConstraintKind::Perpendicular => KindForm::Perpendicular,
            ConstraintKind::Horizontal => KindForm::Horizontal,
            ConstraintKind::Vertical => KindForm::Vertical,
            ConstraintKind::Tangent => KindForm::Tangent,
            ConstraintKind::Smooth => KindForm::Smooth,
            ConstraintKind::Symmetric => KindForm::Symmetric,
            ConstraintKind::Equal => KindForm::Equal,
            ConstraintKind::Distance(axis) => KindForm::Distance { axis },
            ConstraintKind::Angular => KindForm::Angular,
            ConstraintKind::Radius => KindForm::Radius,
            ConstraintKind::Diameter => KindForm::Diameter,
        }
    }
}

impl From<KindForm> for ConstraintKind {
    fn from(k: KindForm) -> Self {
        match k {
            KindForm::Coincident => ConstraintKind::Coincident,
            KindForm::Collinear => ConstraintKind::Collinear,
            KindForm::Concentric => ConstraintKind::Concentric,
            KindForm::Fix => ConstraintKind::Fix,
            KindForm::Parallel => ConstraintKind::Parallel,
            KindForm::Perpendicular => ConstraintKind::Perpendicular,
            KindForm::Horizontal => ConstraintKind::Horizontal,
            KindForm::Vertical => ConstraintKind::Vertical,
            KindForm::Tangent => ConstraintKind::Tangent,
            KindForm::Smooth => ConstraintKind::Smooth,
            KindForm::Symmetric => ConstraintKind::Symmetric,
            KindForm::Equal => ConstraintKind::Equal,
            KindForm::Distance { axis } => ConstraintKind::Distance(axis),
            KindForm::Angular => ConstraintKind::Angular,
            KindForm::Radius => ConstraintKind::Radius,
            KindForm::Diameter => ConstraintKind::Diameter,
        }
    }
}

impl ConstraintKind {
    pub fn is_dimensional(self) -> bool {
        matches!(self, ConstraintKind::Distance(_) | ConstraintKind::Angular | ConstraintKind::Radius | ConstraintKind::Diameter)
    }
    /// The classic CAD name (`Coincident`, `Horizontal`, `Aligned`, …).
    pub fn name(self) -> &'static str {
        match self {
            ConstraintKind::Coincident => "Coincident",
            ConstraintKind::Collinear => "Collinear",
            ConstraintKind::Concentric => "Concentric",
            ConstraintKind::Fix => "Fix",
            ConstraintKind::Parallel => "Parallel",
            ConstraintKind::Perpendicular => "Perpendicular",
            ConstraintKind::Horizontal => "Horizontal",
            ConstraintKind::Vertical => "Vertical",
            ConstraintKind::Tangent => "Tangent",
            ConstraintKind::Smooth => "Smooth",
            ConstraintKind::Symmetric => "Symmetric",
            ConstraintKind::Equal => "Equal",
            ConstraintKind::Distance(DistAxis::Aligned) => "Aligned",
            ConstraintKind::Distance(DistAxis::Horizontal) => "HorizontalDistance",
            ConstraintKind::Distance(DistAxis::Vertical) => "VerticalDistance",
            ConstraintKind::Angular => "Angular",
            ConstraintKind::Radius => "Radius",
            ConstraintKind::Diameter => "Diameter",
        }
    }
    /// The word commands take and readouts answer for this kind (`coincident`, `horizontalDistance`),
    /// as the constraint settings' `autoTypes` list it.
    pub fn word(self) -> &'static str {
        match self {
            ConstraintKind::Coincident => "coincident",
            ConstraintKind::Collinear => "collinear",
            ConstraintKind::Concentric => "concentric",
            ConstraintKind::Fix => "fix",
            ConstraintKind::Parallel => "parallel",
            ConstraintKind::Perpendicular => "perpendicular",
            ConstraintKind::Horizontal => "horizontal",
            ConstraintKind::Vertical => "vertical",
            ConstraintKind::Tangent => "tangent",
            ConstraintKind::Smooth => "smooth",
            ConstraintKind::Symmetric => "symmetric",
            ConstraintKind::Equal => "equal",
            ConstraintKind::Distance(DistAxis::Aligned) => "aligned",
            ConstraintKind::Distance(DistAxis::Horizontal) => "horizontalDistance",
            ConstraintKind::Distance(DistAxis::Vertical) => "verticalDistance",
            ConstraintKind::Angular => "angular",
            ConstraintKind::Radius => "radius",
            ConstraintKind::Diameter => "diameter",
        }
    }
    /// Default parameter name prefix for dimensional constraints (`d`, `ang`, `rad`, `dia`).
    pub fn name_prefix(self) -> &'static str {
        match self {
            ConstraintKind::Angular => "ang",
            ConstraintKind::Radius => "rad",
            ConstraintKind::Diameter => "dia",
            _ => "d",
        }
    }
}

/// A constraint between entity parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Constraint {
    /// Unique per drawing.
    pub id: u32,
    pub kind: ConstraintKind,
    pub refs: Vec<GeomRef>,
    /// Dimensional constraints: the parameter name (`d1`, `rad1`, …).
    #[serde(default)]
    pub name: String,
    /// Dimensional constraints: the expression (`10`, `d1*2`, `width/2+1`). Lengths are in drawing
    /// units, angles in degrees.
    #[serde(default)]
    pub expr: String,
}

/// A user parameter (Parameters Manager).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub name: String,
    pub expr: String,
    #[serde(default)]
    pub description: String,
}

/// Constraint inference and display options (CONSTRAINTSETTINGS, CONSTRAINTBAR, DCDISPLAY).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParametricSettings {
    /// CONSTRAINTINFER: infer constraints while drawing.
    pub infer: bool,
    /// AUTOCONSTRAIN distance tolerance (drawing units).
    pub distance_tolerance: f64,
    /// AUTOCONSTRAIN angle tolerance (degrees).
    pub angle_tolerance: f64,
    /// Constraint types AUTOCONSTRAIN may apply (names as in [`ConstraintKind::name`]), stored
    /// as lower camelCase words.
    #[serde(with = "crate::stored::type_words")]
    pub auto_types: Vec<String>,
    /// Constraint bars shown for all objects.
    pub bars_visible: bool,
    /// Objects whose bars are individually hidden (when `bars_visible`) or shown (otherwise).
    pub bar_exceptions: Vec<Handle>,
    /// Dynamic dimensional constraints shown.
    pub dims_visible: bool,
    pub dim_exceptions: Vec<Handle>,
    /// Constraint bar transparency, percent; stored as `barOpacity`, a fraction from 0.1 to 1.
    #[serde(rename = "barOpacity", with = "crate::stored::opacity")]
    pub bar_transparency: u8,
}

impl Default for ParametricSettings {
    fn default() -> Self {
        ParametricSettings {
            infer: false,
            distance_tolerance: 0.05,
            angle_tolerance: 1.0,
            auto_types: ["Coincident", "Collinear", "Parallel", "Perpendicular", "Horizontal", "Vertical", "Tangent", "Concentric", "Equal"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            bars_visible: true,
            bar_exceptions: Vec::new(),
            dims_visible: true,
            dim_exceptions: Vec::new(),
            bar_transparency: 50,
        }
    }
}

/// User parameters plus parametric settings, stored on the drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Parametric {
    pub parameters: Vec<Parameter>,
    pub settings: ParametricSettings,
}
