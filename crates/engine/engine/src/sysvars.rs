//! System variables: session settings plus drawing header variables, by name.

use serde_json::{Value, json};

use crate::{EngineError, Result, Session};

const SESSION_VARS: &[&str] = &[
    "OSMODE",
    "OSNAPHATCH",
    "ORTHOMODE",
    "POLARMODE",
    "POLARANG",
    "POLARADDANG",
    "AUTOSNAP",
    "GRIDMODE",
    "SNAPMODE",
    "SNAPUNIT",
    "GRIDUNIT",
    "GRIDMAJOR",
    "DYNMODE",
    "DYNPIFORMAT",
    "DYNPICOORDS",
    "LWDISPLAY",
    "QPMODE",
    "PICKBOX",
    "APERTURE",
    "PICKFIRST",
    "PICKADD",
    "GRIPSIZE",
    "CURSORSIZE",
    "MAXARRAY",
    "LASTPOINT",
    "FONTALT",
    "FONTFALLBACK",
];

/// Whether a variable is profile/session state rather than a stored drawing header.
pub fn is_session_var(name: &str) -> bool {
    SESSION_VARS.iter().any(|n| n.eq_ignore_ascii_case(name.trim()))
}

pub fn get(s: &Session, name: &str) -> Option<Value> {
    let n = name.trim().to_ascii_uppercase();
    let st = &s.settings;
    let v = match n.as_str() {
        "OSMODE" => json!(st.osmode),
        "OSNAPHATCH" => json!(i32::from(st.osnaphatch)),
        "ORTHOMODE" => json!(i32::from(st.orthomode)),
        "POLARMODE" => json!(st.polar_flags),
        "POLARADDANG" => json!(st.polaraddang.iter().map(|a| format!("{}", (a.to_degrees() * 1e6).round() / 1e6)).collect::<Vec<_>>().join(";")),
        // Marker, tooltip and tracking tooltip always on (1 + 4 + 32); polar 8, tracking 16.
        "AUTOSNAP" => json!(37 + 8 * u32::from(st.polarmode) + 16 * u32::from(st.otrack)),
        "POLARANG" => json!(st.polarang.to_degrees()),
        "GRIDMODE" => json!(i32::from(st.gridmode)),
        "SNAPMODE" => json!(i32::from(st.snapmode)),
        "SNAPUNIT" => json!([st.snapunit.x, st.snapunit.y]),
        "GRIDUNIT" => json!([st.gridunit.x, st.gridunit.y]),
        "GRIDMAJOR" => json!(st.gridmajor),
        "DYNMODE" => json!(i32::from(st.dynmode)),
        "DYNPIFORMAT" => json!(i32::from(st.dynpi_cartesian)),
        "DYNPICOORDS" => json!(i32::from(st.dynpi_absolute)),
        "LWDISPLAY" => json!(i32::from(st.lwdisplay)),
        "QPMODE" => json!(i32::from(st.qpmode)),
        "PICKBOX" => json!(st.pickbox),
        "APERTURE" => json!(st.aperture),
        "PICKFIRST" => json!(i32::from(st.pickfirst)),
        "PICKADD" => json!(i32::from(st.pickadd)),
        "GRIPSIZE" => json!(st.gripsize),
        "CURSORSIZE" => json!(st.cursorsize),
        "MAXARRAY" => json!(st.maxarray),
        "LASTPOINT" => json!([s.last_point.x, s.last_point.y, 0.0]),
        // Held in radians (as `$ANGBASE` in DXF); reported in degrees, like POLARANG.
        "ANGBASE" => json!(s.doc().ok()?.header.f64("ANGBASE", 0.0).to_degrees()),
        // Process-wide font substitution (profile settings, not saved in the drawing).
        "FONTALT" => json!(kition_cad_fonts::ttf::font_alt()),
        "FONTFALLBACK" => json!(kition_cad_fonts::ttf::fallback_fonts()),
        "CMDNAMES" => json!(s.running.as_ref().map(|r| crate::cmd::typed_name(&r.id).to_ascii_uppercase()).unwrap_or_default()),
        "DWGNAME" => json!(s.state().map(|d| d.title.clone()).unwrap_or_default()),
        "DBMOD" => json!(s.state().map(|d| i32::from(d.is_dirty())).unwrap_or(0)),
        "CTAB" => json!(
            s.state()
                .map(|d| match &d.space {
                    kition_cad_doc::Space::Model => "Model".to_string(),
                    kition_cad_doc::Space::Paper(n) => n.clone(),
                })
                .unwrap_or_default()
        ),
        "VIEWCTR" => {
            let v = s.state().ok()?.view();
            json!([v.center.x, v.center.y, 0.0])
        }
        "VIEWSIZE" => json!(s.state().ok()?.view().height),
        "EXTMIN" | "EXTMAX" => {
            let d = s.doc().ok()?;
            let e = d.extents(&s.space());
            let p = if n == "EXTMIN" { e.min } else { e.max };
            json!([p.x, p.y, 0.0])
        }
        _ => {
            let d = s.doc().ok()?;
            if let Some(text) = kition_cad_io::drawing_property(&n).and_then(|p| kition_cad_io::property_text(d.header.get(&p)?)) {
                return Some(json!(text));
            }
            // DIMSCALE reads the person's own scale when they have one (`Drawing::my_dim_var`).
            match d.my_dim_var(&n) {
                Some(h) => header_value(h),
                // A dimension variable the header doesn't carry reads from the current style.
                None => {
                    let field = kition_cad_doc::DIMVARS.iter().find(|(v, _)| *v == n)?.1;
                    let st = d.dim_style(&d.header.str("DIMSTYLE", "Standard"))?;
                    let v = serde_json::to_value(st).ok()?.get(field)?.clone();
                    // A setting the style stores as a word or an array of words is its code in
                    // the variable.
                    match kition_cad_doc::DimStyle::code_of_stored(field, &v) {
                        Some(c) => json!(c),
                        None => v,
                    }
                }
            }
        }
    };
    Some(v)
}

/// A header variable's value as `variable.get` answers it: a point is `[x, y, z]`, as
/// LASTPOINT and EXTMIN are.
fn header_value(h: &kition_cad_doc::HVal) -> Value {
    match h {
        kition_cad_doc::HVal::Int(i) => json!(i),
        kition_cad_doc::HVal::Real(r) => json!(r),
        kition_cad_doc::HVal::Str(t) => json!(t),
        kition_cad_doc::HVal::Point(p) => json!([p.x, p.y, p.z]),
    }
}

fn as_bool(v: &Value) -> Option<bool> {
    v.as_bool().or_else(|| v.as_i64().map(|i| i != 0)).or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()).map(|i| i != 0))
}
/// QPMODE is -1/0 (off), 1 or 2 (on); booleans work too.
fn as_i(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_bool().map(i64::from)).or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}
fn as_f64(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(crate::units::parse_distance)).filter(|f| f.is_finite())
}
fn as_pt(v: &Value) -> Option<kition_cad_geom::Vec2> {
    crate::cmd::point_value(v).or_else(|| as_f64(v).map(|f| kition_cad_geom::Vec2::new(f, f)))
}
/// A header point: `[x, y]` or `[x, y, z]` (z 0 when left out), or `x,y` typed.
fn as_pt3(v: &Value) -> Option<kition_cad_geom::Vec3> {
    let z = match v.as_array().and_then(|a| a.get(2)) {
        Some(z) => z.as_f64().filter(|z| z.is_finite())?,
        None => 0.0,
    };
    as_pt(v).map(|p| p.to3(z))
}

/// Variables `get` reports from session or drawing state that `set` can't change.
const READ_ONLY: &[&str] = &["CMDNAMES", "DWGNAME", "DBMOD", "CTAB", "LASTPOINT", "VIEWCTR", "VIEWSIZE", "EXTMIN", "EXTMAX"];

pub fn is_read_only(name: &str) -> bool {
    READ_ONLY.iter().any(|r| r.eq_ignore_ascii_case(name.trim()))
}

pub fn set(s: &mut Session, name: &str, v: &Value) -> Result<()> {
    let n = name.trim().to_ascii_uppercase();
    if is_read_only(&n) {
        return Err(EngineError::BadParams { cmd: "variable.set".into(), msg: format!("{n} is read-only") });
    }
    let bad = || EngineError::BadParams { cmd: "variable.set".into(), msg: format!("invalid value for {n}") };
    // The value the variable reads already (what variable.get and variable.list answer) changes
    // nothing: a readout written back leaves the drawing and the settings as they are, even where
    // reading converts (degrees from radians, the person's own DIMSCALE).
    if get(s, &n).as_ref() == Some(v) {
        return Ok(());
    }
    // A drawing property is text, whatever it looks like.
    if let Some(property) = kition_cad_io::drawing_property(&n) {
        let text = match v {
            Value::String(t) => t.clone(),
            Value::Number(x) => x.as_f64().filter(|_| x.is_f64()).map_or_else(|| x.to_string(), |real| real.to_string()),
            Value::Bool(b) => b.to_string(),
            _ => return Err(bad()),
        };
        let held = get(s, &property);
        let held = held.as_ref().and_then(Value::as_str);
        // Zero is one number, with a sign or without.
        let is_zero = v.as_f64() == Some(0.0) && matches!(held, Some("0" | "-0"));
        if held != Some(text.as_str()) && !is_zero {
            s.doc_mut()?.header.set_str(&property, &text);
        }
        return Ok(());
    }
    // SETVAR DIMSCALE sets the drawing's (shared) DIMSCALE, which the person then draws with
    // again: their own scale from making a style current gives way (`Drawing::my_dim_var`).
    if n == "DIMSCALE" {
        let k = as_f64(v).ok_or_else(bad)?;
        let d = s.doc_mut()?;
        d.header.vars.remove(kition_cad_doc::OWN_DIMSCALE);
        d.header.set_f64("DIMSCALE", k);
        return Ok(());
    }
    let st = &mut s.settings;
    match n.as_str() {
        "OSMODE" => st.osmode = v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(bad)? as u32 & 0x7fff,
        "OSNAPHATCH" => st.osnaphatch = as_bool(v).ok_or_else(bad)?,
        "ORTHOMODE" => st.orthomode = as_bool(v).ok_or_else(bad)?,
        "POLARMODE" => st.polar_flags = as_i(v).filter(|b| (0..=15).contains(b)).ok_or_else(bad)? as u32,
        "POLARADDANG" => {
            let text = v.as_str().map(str::to_string).or_else(|| as_f64(v).map(|f| f.to_string())).ok_or_else(bad)?;
            let angles: Option<Vec<f64>> =
                text.split(';').map(str::trim).filter(|t| !t.is_empty()).map(|t| t.parse::<f64>().ok().filter(|a| a.is_finite())).collect();
            let angles = angles.filter(|a| a.len() <= 10).ok_or_else(bad)?;
            st.polaraddang = angles.into_iter().map(f64::to_radians).collect();
        }
        "AUTOSNAP" => {
            let bits = as_i(v).filter(|b| (0..=63).contains(b)).ok_or_else(bad)?;
            st.polarmode = bits & 8 != 0;
            st.otrack = bits & 16 != 0;
        }
        "POLARANG" => st.polarang = as_f64(v).filter(|a| *a > 0.0).ok_or_else(bad)?.to_radians(),
        "GRIDMODE" => st.gridmode = as_bool(v).ok_or_else(bad)?,
        "SNAPMODE" => st.snapmode = as_bool(v).ok_or_else(bad)?,
        "SNAPUNIT" => st.snapunit = as_pt(v).filter(|p| p.x > 0.0 && p.y > 0.0).ok_or_else(bad)?,
        "GRIDUNIT" => st.gridunit = as_pt(v).filter(|p| p.x > 0.0 && p.y > 0.0).ok_or_else(bad)?,
        "GRIDMAJOR" => st.gridmajor = as_f64(v).ok_or_else(bad)?.clamp(1.0, 100.0) as u32,
        "DYNMODE" => st.dynmode = as_bool(v).ok_or_else(bad)?,
        "DYNPIFORMAT" => st.dynpi_cartesian = as_bool(v).ok_or_else(bad)?,
        "DYNPICOORDS" => st.dynpi_absolute = as_bool(v).ok_or_else(bad)?,
        "LWDISPLAY" => st.lwdisplay = as_bool(v).ok_or_else(bad)?,
        "QPMODE" => st.qpmode = as_i(v).ok_or_else(bad)? > 0,
        "PICKBOX" => st.pickbox = as_f64(v).ok_or_else(bad)?.clamp(0.0, 50.0),
        "APERTURE" => st.aperture = as_f64(v).ok_or_else(bad)?.clamp(1.0, 50.0),
        "PICKFIRST" => st.pickfirst = as_bool(v).ok_or_else(bad)?,
        "PICKADD" => st.pickadd = as_bool(v).ok_or_else(bad)?,
        "GRIPSIZE" => st.gripsize = as_f64(v).ok_or_else(bad)?.clamp(1.0, 255.0),
        "CURSORSIZE" => st.cursorsize = as_f64(v).ok_or_else(bad)?.clamp(1.0, 100.0),
        "MAXARRAY" => st.maxarray = as_f64(v).ok_or_else(bad)?.clamp(100.0, 10_000_000.0) as u64,
        "FONTALT" => kition_cad_fonts::ttf::set_font_alt(v.as_str().ok_or_else(bad)?),
        "FONTFALLBACK" => kition_cad_fonts::ttf::set_fallback_fonts(v.as_str().ok_or_else(bad)?),
        // A number is in degrees; text is an angle typed in AUNITS (SETVAR at the command line).
        "ANGBASE" => {
            let a = match v {
                Value::String(t) => s.angle_settings().amount(t),
                _ => as_f64(v).map(f64::to_radians),
            };
            let a = a.filter(|a| a.is_finite()).ok_or_else(bad)?;
            s.doc_mut()?.header.set_f64("ANGBASE", kition_cad_geom::norm_angle(a));
        }
        _ => {
            let d = s.doc_mut()?;
            let val = match v {
                Value::Number(x) if x.is_i64() => kition_cad_doc::HVal::Int(x.as_i64().unwrap_or(0)),
                Value::Number(x) => kition_cad_doc::HVal::Real(x.as_f64().filter(|f| f.is_finite()).ok_or_else(bad)?),
                Value::String(t) => match t.trim().parse::<i64>() {
                    Ok(i) => kition_cad_doc::HVal::Int(i),
                    Err(_) => match t.trim().parse::<f64>() {
                        Ok(f) if f.is_finite() => kition_cad_doc::HVal::Real(f),
                        _ => kition_cad_doc::HVal::Str(t.clone()),
                    },
                },
                Value::Bool(b) => kition_cad_doc::HVal::Int(i64::from(*b)),
                Value::Array(_) => kition_cad_doc::HVal::Point(as_pt3(v).ok_or_else(bad)?),
                _ => return Err(bad()),
            };
            // Keep the header type stable for known numeric vars.
            match d.header.get(&n) {
                Some(kition_cad_doc::HVal::Real(_)) => {
                    d.header.set_f64(&n, val.as_f64().ok_or_else(bad)?);
                    return Ok(());
                }
                Some(kition_cad_doc::HVal::Int(_)) => {
                    let i = match val {
                        kition_cad_doc::HVal::Int(i) => i,
                        kition_cad_doc::HVal::Real(f) if f.fract() == 0.0 && f.abs() < 1e15 => f as i64,
                        _ => return Err(bad()),
                    };
                    d.header.set_i64(&n, i);
                    return Ok(());
                }
                // A point variable takes `x,y` typed at the command line too.
                Some(kition_cad_doc::HVal::Point(_)) => {
                    d.header.set(&n, kition_cad_doc::HVal::Point(as_pt3(v).ok_or_else(bad)?));
                    return Ok(());
                }
                // A text variable keeps text that reads as a number (layer `0`).
                Some(kition_cad_doc::HVal::Str(_)) if v.is_string() => {
                    d.header.set_str(&n, v.as_str().unwrap_or_default());
                    return Ok(());
                }
                _ => {}
            }
            d.header.set(&n, val);
        }
    }
    Ok(())
}

/// Every system variable the session and the drawing have, as `{variables: [{name, value}]}` in
/// name order: each entry is what `variable.get` answers for that name, and `variable.set` takes
/// it back.
pub fn list(s: &Session) -> Value {
    let variables: Vec<Value> = values(s).into_iter().map(|(name, value)| serde_json::json!({ "name": name, "value": value })).collect();
    serde_json::json!({ "variables": variables })
}

/// Every system variable by name, in name order.
pub fn values(s: &Session) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    for n in SESSION_VARS {
        if let Some(v) = get(s, n) {
            m.insert((*n).to_string(), v);
        }
    }
    if let Ok(d) = s.doc() {
        for (k, v) in d.header.vars.iter().filter(|(k, _)| !k.starts_with("KITION_CAD_")) {
            if m.contains_key(k.as_str()) {
                continue;
            }
            // The value `variable.get` answers for the name, so a listed entry reads the same.
            let value = get(s, k).unwrap_or_else(|| header_value(v));
            m.insert(k.clone(), value);
        }
    }
    m
}
