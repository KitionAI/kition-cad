//! Layers: LAYER (programmatic sub-ids, -LAYER prompts), layer tools (LAYMCUR, LAYISO, LAYOFF, LAYFRZ…).

mod prompts;

use kition_cad_color::Color;
use kition_cad_doc::{Attrib, Drawing, Entity, EntityKind, EntityStore, Layer, Lineweight};
use serde_json::{Value, json};

use super::machines::SelectRun;
use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("layer.open", "Layers", run_list)
            .menu(&["Format", "Layers"])
            .alias(&["la", "layers", "-layer"])
            .params("{} → layers, states (typed -LAYER: option prompts)")
            .interactive(|_| Ok(Box::new(prompts::LayerM::default()))),
        CommandSpec::new("layer.add", "New Layer", run_new).params("{name, color?: {index} | {rgb}, linetype?, lineweight?: {kind: default} | {kind: width, width: integer (hundredths of a millimetre)}, current?: bool}"),
        CommandSpec::new("layer.set", "Set Layer Properties", run_set)
            .params("{name, on?, frozen?, locked?, plot?, color?: {index: 1..255} | {rgb: \"#RRGGBB\"}, linetype?, lineweight?: {kind: default} | {kind: width, width: integer (hundredths of a millimetre)}, opacity?: number (0.1 to 1, 1 opaque), description?, newVpFreeze?, plotStyle? (named plot style), newName?}"),
        CommandSpec::new("layer.setCurrent", "Make Current", run_current)
            .menu(&["Format", "Layer Tools", "Make Current"])
            .alias(&["clayer"])
            .params("{name}"),
        CommandSpec::new("layer.delete", "Delete Layer", run_delete).params("{name}"),
        CommandSpec::new("layer.makeObjectCurrent", "Make Object's Layer Current", run_laymcur).params("{ids?}"),
        CommandSpec::new("layer.match", "Layer Match", run_laymch).menu(&["Format", "Layer Tools", "Layer Match"]).params("{ids?, layer: string (the target layer's name)}"),
        CommandSpec::new("layer.changeToCurrent", "Change to Current Layer", run_laycur)
            .menu(&["Format", "Layer Tools", "Change to Current Layer"])
            .params("{ids?}")
            .interactive(|_| Ok(Box::new(SelectRun::new("layer.changeToCurrent", "LAYCUR")))),
        CommandSpec::new("layer.isolate", "Isolate Layer", run_layiso).menu(&["Format", "Layer Tools", "Isolate Layer"]).params("{ids?}"),
        CommandSpec::new("layer.unisolate", "Unisolate Layer", run_layuniso).menu(&["Format", "Layer Tools", "Unisolate Layer"]),
        CommandSpec::new("layer.freeze", "Freeze Layer", |s, p| set_obj_layers(s, p, |l| l.frozen = true))
            .menu(&["Format", "Layer Tools", "Freeze Layer"])
            .params("{ids?}")
            .interactive(|_| Ok(Box::new(SelectRun::single("layer.freeze", "LAYFRZ", "Select an object on the layer to be frozen")))),
        CommandSpec::new("layer.off", "Layer Off", |s, p| set_obj_layers(s, p, |l| l.on = false))
            .menu(&["Format", "Layer Tools", "Layer Off"])
            .params("{ids?}")
            .interactive(|_| Ok(Box::new(SelectRun::single("layer.off", "LAYOFF", "Select an object on the layer to be turned off")))),
        CommandSpec::new("layer.lock", "Lock Layer", |s, p| set_obj_layers(s, p, |l| l.locked = true))
            .menu(&["Format", "Layer Tools", "Lock Layer"])
            .params("{ids?}")
            .interactive(|_| Ok(Box::new(SelectRun::single("layer.lock", "LAYLCK", "Select an object on the layer to be locked")))),
        CommandSpec::new("layer.unlock", "Unlock Layer", |s, p| set_obj_layers(s, p, |l| l.locked = false))
            .menu(&["Format", "Layer Tools", "Unlock Layer"])
            .params("{ids?}")
            .interactive(|_| Ok(Box::new(SelectRun::single("layer.unlock", "LAYULK", "Select an object on the layer to be unlocked")))),
        CommandSpec::new("layer.allOn", "Turn All Layers On", |s, _| all_layers(s, |l| l.on = true)),
        CommandSpec::new("layer.thawAll", "Thaw All Layers", |s, _| all_layers(s, |l| l.frozen = false)),
        CommandSpec::new("layer.previous", "Previous Layer", run_layerp).menu(&["Format", "Layer Tools", "Previous Layer"]),
        CommandSpec::new("layerState.save", "Save Layer State", run_state_save).menu(&["Format", "Layer States Manager..."]).params("{name}"),
        CommandSpec::new("layerState.restore", "Restore Layer State", run_state_restore).params("{name}"),
        CommandSpec::new("layerState.list", "List Layer States", run_state_list).params("{} → states").noundo(),
        CommandSpec::new("layerState.delete", "Delete Layer State", run_state_delete).params("{name}"),
        CommandSpec::new("layerState.rename", "Rename Layer State", run_state_rename).params("{from, to}"),
        CommandSpec::new("layer.merge", "Layer Merge", merge::run_laymrg)
            .menu(&["Format", "Layer Tools", "Layer Merge"])
            .params("{from: [names], to} (the from layers' objects move to `to`, then the from layers are deleted)")
            .interactive(|_| Ok(Box::new(merge::LayerRemove::merge()))),
        CommandSpec::new("layer.deleteWithObjects", "Layer Delete", merge::run_laydel)
            .menu(&["Format", "Layer Tools", "Layer Delete"])
            .params("{names: [...]} (deletes the layers and every object on them)")
            .interactive(|_| Ok(Box::new(merge::LayerRemove::delete()))),
    ]
}

fn layer_json(l: &Layer, current: bool) -> Value {
    json!({
        "name": l.name, "on": l.on, "frozen": l.frozen, "locked": l.locked, "plot": l.plot,
        "color": color_json(l.color), "colorRgb": l.color.resolve(Color::Index(7), Color::Index(7)).hex(),
        "linetype": l.linetype, "lineweight": super::lineweight_json(l.lineweight), "opacity": kition_cad_doc::opacity_of(l.transparency),
        "description": l.description, "current": current, "newVpFreeze": l.vp_freeze_new, "plotStyle": l.plot_style,
    })
}

fn run_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let d = s.doc()?;
    let cur = d.header.str("CLAYER", "0");
    let used = used_layers(d);
    let layers: Vec<Value> = d
        .layers
        .iter()
        .map(|l| {
            let mut v = layer_json(l, l.name.eq_ignore_ascii_case(&cur));
            if let Some(o) = v.as_object_mut() {
                o.insert("used".into(), json!(used.contains(&l.name.to_ascii_lowercase())));
            }
            v
        })
        .collect();
    Ok(json!({ "layers": layers, "states": d.layer_states.iter().map(|st| st.name.clone()).collect::<Vec<_>>() }))
}

/// Lower-case names of layers that have objects on them (model, layouts and block definitions).
pub fn used_layers(d: &kition_cad_doc::Drawing) -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    let ents = d.model.iter().chain(d.layouts.iter().flat_map(|l| l.entities.iter())).chain(d.blocks.values().flat_map(|b| b.entities.iter()));
    for e in ents.take(5_000_000) {
        if !set.contains(&e.common.layer.to_ascii_lowercase()) {
            set.insert(e.common.layer.to_ascii_lowercase());
        }
    }
    set
}

/// A layer's lineweight: `{"kind": "default"}` or a width; a layer has no layer or block to follow.
fn parse_lw(cmd: &str, v: &Value) -> Result<Lineweight> {
    match super::lineweight_param(cmd, "lineweight", v)? {
        Lineweight::ByLayer | Lineweight::ByBlock => {
            Err(bad(cmd, format!(r#"`lineweight` is {v}: a layer's lineweight is {{"kind": "default"}} or {{"kind": "width", "width": 25}}"#)))
        }
        w => Ok(w),
    }
}

fn apply(l: &mut Layer, p: &Value) -> Result<()> {
    if let Some(v) = p.get("on").and_then(Value::as_bool) {
        l.on = v;
    }
    if let Some(v) = p.get("frozen").and_then(Value::as_bool) {
        l.frozen = v;
    }
    if let Some(v) = p.get("locked").and_then(Value::as_bool) {
        l.locked = v;
    }
    if let Some(v) = p.get("plot").and_then(Value::as_bool) {
        l.plot = v;
    }
    if let Some(v) = str_param(p, "plotStyle").map(str::trim) {
        if v.is_empty() || v.eq_ignore_ascii_case("bylayer") || v.eq_ignore_ascii_case("byblock") {
            return Err(bad("layer.open", "a layer's plot style is a style name (such as Normal)"));
        }
        l.plot_style = v.chars().take(255).collect();
    }
    if let Some(c) = color_param("layer.set", p, "color")? {
        if matches!(c, Color::ByLayer | Color::ByBlock) {
            return Err(bad("layer.set", r##"a layer's `color` is an index or true colour: {"index": 1 to 255} or {"rgb": "#RRGGBB"}"##));
        }
        l.color = c;
    }
    if let Some(lt) = str_param(p, "linetype") {
        l.linetype = lt.to_string();
    }
    if let Some(lw) = p.get("lineweight") {
        l.lineweight = parse_lw("layer.set", lw)?;
    }
    if let Some(v) = p.get("opacity") {
        let opacity = v.as_f64().ok_or_else(|| bad("layer.set", format!("`opacity` is {v}: write a number from 0.1 to 1 (1 opaque)")))?;
        l.transparency = kition_cad_doc::transparency_of(opacity).map_err(|why| bad("layer.set", format!("`opacity`: {why}")))?;
    }
    if let Some(v) = p.get("newVpFreeze").and_then(Value::as_bool) {
        l.vp_freeze_new = v;
    }
    if let Some(d) = str_param(p, "description") {
        l.description = d.to_string();
    }
    Ok(())
}

/// The loaded linetype named by `linetype`, if given: a layer cannot use ByLayer, ByBlock or a
/// linetype the drawing does not have.
fn loaded_linetype(d: &kition_cad_doc::Drawing, cmd: &str, p: &Value) -> Result<Option<String>> {
    let Some(lt) = str_param(p, "linetype") else { return Ok(None) };
    if lt.eq_ignore_ascii_case("ByLayer") || lt.eq_ignore_ascii_case("ByBlock") {
        return Err(bad(cmd, "a layer linetype cannot be ByLayer or ByBlock"));
    }
    let t = d.linetype(lt).ok_or_else(|| bad(cmd, format!("linetype `{lt}` is not loaded (load it with LINETYPE)")))?;
    Ok(Some(t.name.clone()))
}

fn valid_name(n: &str) -> bool {
    !n.trim().is_empty() && n.len() <= 255 && !n.chars().any(|c| "<>/\\\":;?*|,=`".contains(c))
}

fn run_new(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layer.add", "`name` is required"))?.to_string();
    if !valid_name(&name) {
        return Err(bad("layer.add", "invalid layer name"));
    }
    let d = s.doc_mut()?;
    if d.layer(&name).is_some() {
        return Err(bad("layer.add", format!("layer `{name}` already exists")));
    }
    let lt = loaded_linetype(d, "layer.add", p)?;
    let mut l = Layer::new(&name);
    apply(&mut l, p)?;
    if let Some(lt) = lt {
        l.linetype = lt;
    }
    d.layers.push(l);
    if bool_or(p, "current", false) {
        d.header.set_str("CLAYER", &name);
    }
    ok()
}

fn run_set(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layer.set", "`name` is required"))?.to_string();
    let new_name = str_param(p, "newName").map(str::to_string);
    // Validate on a copy before borrowing the drawing mutably, so a rejected call
    // leaves the layer untouched and records no undo step.
    let d = s.doc()?;
    let cur = d.header.str("CLAYER", "0");
    let mut updated = d.layer(&name).cloned().ok_or_else(|| bad("layer.set", format!("no layer `{name}`")))?;
    let old = updated.name.clone();
    let lt = loaded_linetype(d, "layer.set", p)?;
    apply(&mut updated, p)?;
    if let Some(lt) = lt {
        updated.linetype = lt;
    }
    if p.get("frozen").and_then(Value::as_bool) == Some(true) && old.eq_ignore_ascii_case(&cur) {
        return Err(bad("layer.set", "cannot freeze the current layer"));
    }
    if let Some(nn) = &new_name {
        if old == "0" || old.eq_ignore_ascii_case("Defpoints") {
            return Err(bad("layer.set", "cannot rename layer 0 or Defpoints"));
        }
        if !valid_name(nn) {
            return Err(bad("layer.set", "invalid layer name"));
        }
        if !nn.eq_ignore_ascii_case(&old) && d.layer(nn).is_some() {
            return Err(bad("layer.set", format!("layer `{nn}` already exists")));
        }
    }
    let d = s.doc_mut()?;
    let l = d.layer_mut(&old).ok_or_else(|| bad("layer.set", format!("no layer `{name}`")))?;
    *l = updated;
    if let Some(nn) = new_name {
        l.name = nn.clone();
        d.rename_record_id("layer", &old, &nn);
        rename_layer(d, &old, &nn);
    }
    ok()
}

/// Whether an entity names the layer `name`: its own, one of its attributes', or in a viewport's
/// lists of frozen and coloured layers.
fn names_layer(e: &Entity, name: &str) -> bool {
    let is = |n: &String| n.eq_ignore_ascii_case(name);
    let attribute = |a: &Attrib| a.props.layer.as_ref().is_some_and(is);
    is(&e.common.layer)
        || match &e.kind {
            EntityKind::AttDef(a) => attribute(a),
            EntityKind::Insert(i) => i.attribs.iter().any(attribute),
            EntityKind::MLeader(m) => m.block.iter().flat_map(|i| &i.attribs).any(attribute),
            EntityKind::Viewport(v) => v.frozen_layers.iter().any(is) || v.layer_colors.iter().any(|(n, _)| is(n)),
            _ => false,
        }
}

/// Names the layer `new` wherever the entity names `old` ([`names_layer`]).
pub(crate) fn rename_in(e: &mut Entity, old: &str, new: &str) {
    let to = |n: &mut String| {
        if n.eq_ignore_ascii_case(old) {
            *n = new.to_owned();
        }
    };
    let attributes = |list: &mut Vec<Attrib>| list.iter_mut().filter_map(|a| a.props.layer.as_mut()).for_each(to);
    to(&mut e.common.layer);
    match &mut e.kind {
        EntityKind::AttDef(a) => a.props.layer.iter_mut().for_each(to),
        EntityKind::Insert(i) => attributes(&mut i.attribs),
        EntityKind::MLeader(m) => m.block.iter_mut().for_each(|i| attributes(&mut i.attribs)),
        EntityKind::Viewport(v) => {
            v.frozen_layers.iter_mut().for_each(to);
            v.layer_colors.iter_mut().for_each(|(n, _)| to(n));
        }
        _ => {}
    }
}

/// The layer `old` is `new` everywhere the drawing names it: in model space, every layout and
/// every block definition ([`names_layer`]), in the saved layer states and the layers Layer
/// Previous and Unisolate go back to, and as the current layer.
fn rename_layer(d: &mut Drawing, old: &str, new: &str) {
    let repoint = |store: &mut EntityStore| {
        let users: Vec<_> = store.iter().filter(|e| names_layer(e, old)).map(|e| e.handle).collect();
        for h in users {
            store.modify(h, |e| rename_in(e, old, new));
        }
    };
    repoint(&mut d.model);
    d.layouts.iter_mut().for_each(|layout| repoint(&mut layout.entities));
    for block in d.blocks.values_mut() {
        if block.entities.iter().any(|e| names_layer(e, old)) {
            repoint(&mut std::sync::Arc::make_mut(block).entities);
        }
    }
    // A saved list that has a layer of the new name already keeps both as they were.
    let saved = |layers: &mut Vec<Layer>| {
        if old.eq_ignore_ascii_case(new) || !layers.iter().any(|l| l.name.eq_ignore_ascii_case(new)) {
            layers.iter_mut().filter(|l| l.name.eq_ignore_ascii_case(old)).for_each(|l| l.name = new.to_owned());
        }
    };
    d.layer_states.iter_mut().for_each(|state| saved(&mut state.layers));
    for kept in [PREVIOUS, ISOLATED] {
        if let Ok(mut layers) = serde_json::from_str::<Vec<Layer>>(&d.header.str(kept, "")) {
            saved(&mut layers);
            d.header.set_str(kept, &serde_json::to_string(&layers).unwrap_or_default());
        }
    }
    if d.header.str("CLAYER", "0").eq_ignore_ascii_case(old) {
        d.header.set_str("CLAYER", new);
    }
}

fn run_current(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layer.setCurrent", "`name` is required"))?.to_string();
    let d = s.doc_mut()?;
    let l = d.layer_mut(&name).ok_or_else(|| bad("layer.setCurrent", format!("no layer `{name}`")))?;
    l.frozen = false;
    let n = l.name.clone();
    prev_push(d);
    d.header.set_str("CLAYER", &n);
    ok()
}

/// The header variable that holds the layers Layer Previous goes back to.
const PREVIOUS: &str = "KITION_CAD_LAYERP";
/// The header variable that holds the layers Unisolate goes back to.
const ISOLATED: &str = "KITION_CAD_LAYISO";

fn prev_push(d: &mut kition_cad_doc::Drawing) {
    let snap = serde_json::to_string(&d.layers).unwrap_or_default();
    d.header.set_str(PREVIOUS, &snap);
}

fn run_layerp(s: &mut Session, _p: &Value) -> Result<Value> {
    let d = s.doc_mut()?;
    let snap = d.header.str(PREVIOUS, "");
    let layers: Vec<Layer> = serde_json::from_str(&snap).map_err(|_| bad("layer.previous", "No previous layer state."))?;
    d.layers = layers;
    Ok(json!({"message": "Restored previous layer states."}))
}

fn run_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layer.delete", "`name` is required"))?.to_string();
    let d = s.doc_mut()?;
    if d.layer(&name).is_none() {
        return Err(bad("layer.delete", format!("no layer `{name}`")));
    }
    if name == "0" || name.eq_ignore_ascii_case("Defpoints") || d.header.str("CLAYER", "0").eq_ignore_ascii_case(&name) {
        return Err(bad("layer.delete", "cannot delete layer 0, Defpoints or the current layer"));
    }
    let used = d.model.iter().any(|e| e.common.layer.eq_ignore_ascii_case(&name))
        || d.layouts.iter().any(|l| l.entities.iter().any(|e| e.common.layer.eq_ignore_ascii_case(&name)))
        || d.blocks.values().any(|b| b.entities.iter().any(|e| e.common.layer.eq_ignore_ascii_case(&name)));
    if used {
        return Err(bad("layer.delete", "layer has objects on it"));
    }
    d.layers.retain(|l| !l.name.eq_ignore_ascii_case(&name));
    ok()
}

fn obj_layers(s: &Session, p: &Value) -> Result<Vec<String>> {
    let hs = targets(s, p)?;
    let d = s.doc()?;
    let mut v: Vec<String> = hs.iter().filter_map(|h| d.entity(*h).map(|e| e.common.layer.clone())).collect();
    v.sort();
    v.dedup();
    Ok(v)
}

fn run_laymcur(s: &mut Session, p: &Value) -> Result<Value> {
    let ls = obj_layers(s, p)?;
    let l = ls.first().cloned().ok_or_else(|| bad("layer.makeObjectCurrent", "select an object"))?;
    s.doc_mut()?.header.set_str("CLAYER", &l);
    Ok(json!({ "message": format!("{l} is now the current layer.") }))
}

fn run_laymch(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    let layer = str_param(p, "layer").ok_or_else(|| bad("layer.match", "`layer` is required"))?.to_string();
    let d = s.doc_mut()?;
    d.ensure_layer(&layer);
    for h in &hs {
        d.modify_entity(*h, |e| e.common.layer = layer.clone())?;
    }
    Ok(json!({ "changed": hs.len() }))
}

fn run_laycur(s: &mut Session, p: &Value) -> Result<Value> {
    let hs = targets(s, p)?;
    let d = s.doc_mut()?;
    let cur = d.header.str("CLAYER", "0");
    for h in &hs {
        d.modify_entity(*h, |e| e.common.layer = cur.clone())?;
    }
    Ok(json!({ "changed": hs.len() }))
}

fn run_layiso(s: &mut Session, p: &Value) -> Result<Value> {
    let keep = obj_layers(s, p)?;
    if keep.is_empty() {
        return Err(bad("layer.isolate", "select objects on the layers to isolate"));
    }
    let d = s.doc_mut()?;
    prev_push(d);
    d.header.set_str(ISOLATED, &serde_json::to_string(&d.layers).unwrap_or_default());
    for l in &mut d.layers {
        if !keep.iter().any(|k| k.eq_ignore_ascii_case(&l.name)) {
            l.on = false;
        }
    }
    if let Some(k) = keep.first() {
        d.header.set_str("CLAYER", k);
    }
    Ok(json!({ "message": format!("Layer(s) {} have been isolated.", keep.join(", ")) }))
}

fn run_layuniso(s: &mut Session, _p: &Value) -> Result<Value> {
    let d = s.doc_mut()?;
    let snap = d.header.str(ISOLATED, "");
    let layers: Vec<Layer> = serde_json::from_str(&snap).map_err(|_| bad("layer.unisolate", "No isolated layers."))?;
    d.layers = layers;
    ok()
}

fn set_obj_layers(s: &mut Session, p: &Value, f: fn(&mut Layer)) -> Result<Value> {
    let ls = obj_layers(s, p)?;
    let d = s.doc_mut()?;
    let cur = d.header.str("CLAYER", "0");
    prev_push(d);
    for n in &ls {
        if let Some(l) = d.layer_mut(n) {
            let was_frozen = l.frozen;
            f(l);
            if l.frozen && !was_frozen && l.name.eq_ignore_ascii_case(&cur) {
                l.frozen = false;
            }
        }
    }
    s.set_selection(Vec::new());
    Ok(json!({ "layers": ls }))
}

fn all_layers(s: &mut Session, f: fn(&mut Layer)) -> Result<Value> {
    let d = s.doc_mut()?;
    prev_push(d);
    d.layers.iter_mut().for_each(f);
    ok()
}

fn run_state_save(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layerState.save", "`name` is required"))?.to_string();
    let d = s.doc_mut()?;
    let layers = d.layers.clone();
    d.layer_states.retain(|st| st.name != name);
    d.layer_states.push(kition_cad_doc::LayerState { name, layers });
    ok()
}

fn run_state_restore(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layerState.restore", "`name` is required"))?;
    let d = s.doc_mut()?;
    let st = d.layer_states.iter().find(|st| st.name == name).cloned().ok_or_else(|| bad("layerState.restore", "no such layer state"))?;
    for saved in st.layers {
        if let Some(l) = d.layer_mut(&saved.name) {
            *l = saved;
        }
    }
    ok()
}

fn run_state_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let d = s.doc()?;
    let states: Vec<Value> = d.layer_states.iter().map(|st| json!({ "name": st.name, "layers": st.layers.len() })).collect();
    let msg = if states.is_empty() {
        "No saved layer states.".to_string()
    } else {
        d.layer_states.iter().map(|st| st.name.clone()).collect::<Vec<_>>().join(", ")
    };
    Ok(json!({ "states": states, "message": msg }))
}

fn run_state_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("layerState.delete", "`name` is required"))?;
    let d = s.doc_mut()?;
    if !d.layer_states.iter().any(|st| st.name == name) {
        return Err(bad("layerState.delete", "no such layer state"));
    }
    d.layer_states.retain(|st| st.name != name);
    ok()
}

fn run_state_rename(s: &mut Session, p: &Value) -> Result<Value> {
    let from = str_param(p, "from").ok_or_else(|| bad("layerState.rename", "`from` is required"))?;
    let to = str_param(p, "to").map(str::trim).ok_or_else(|| bad("layerState.rename", "`to` is required"))?.to_string();
    if !valid_name(&to) {
        return Err(bad("layerState.rename", "invalid name"));
    }
    let d = s.doc_mut()?;
    if d.layer_states.iter().any(|st| st.name == to) {
        return Err(bad("layerState.rename", format!("layer state `{to}` already exists")));
    }
    let st = d.layer_states.iter_mut().find(|st| st.name == from).ok_or_else(|| bad("layerState.rename", "no such layer state"))?;
    st.name = to.clone();
    d.rename_record_id("layerstate", from, &to);
    ok()
}

// LAYMRG and LAYDEL.
mod merge;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn layer_states_save_list_restore_delete() {
        let mut s = Session::new();
        s.execute("layer.add", &json!({ "name": "A", "color": {"index": 1} })).unwrap();
        s.execute("layerState.save", &json!({ "name": "base" })).unwrap();
        s.execute("layer.set", &json!({ "name": "A", "on": false, "color": {"index": 3} })).unwrap();
        let l = s.execute("layerState.list", &json!({})).unwrap();
        assert_eq!(l["states"][0]["name"], "base");
        s.execute("layerState.restore", &json!({ "name": "base" })).unwrap();
        let a = s.doc().unwrap().layer("A").unwrap().clone();
        assert!(a.on);
        assert_eq!(a.color, kition_cad_color::Color::Index(1));
        s.execute("layerState.rename", &json!({ "from": "base", "to": "start" })).unwrap();
        assert!(s.execute("layerState.delete", &json!({ "name": "base" })).is_err());
        s.execute("layerState.delete", &json!({ "name": "start" })).unwrap();
        assert!(s.execute("layerState.list", &json!({})).unwrap()["states"].as_array().unwrap().is_empty());
        // `used` flags in the layer list.
        s.execute("line.add", &json!({ "points": [[0, 0], [1, 1]] })).unwrap();
        let v = s.execute("layer.open", &json!({})).unwrap();
        let used: Vec<bool> = v["layers"].as_array().unwrap().iter().map(|l| l["used"].as_bool().unwrap()).collect();
        assert!(used.contains(&true) && used.contains(&false));
    }

    #[test]
    fn rejected_layer_set_changes_nothing() {
        let mut s = Session::new();
        // Layer 0 is current; freezing it is rejected and must not apply the colour either.
        let before = s.doc().unwrap().layer("0").unwrap().clone();
        let undo = s.state().unwrap().undo.len();
        assert!(s.execute("layer.set", &json!({ "name": "0", "frozen": true, "color": {"index": 3} })).is_err());
        assert_eq!(s.doc().unwrap().layer("0").unwrap(), &before);
        assert_eq!(s.state().unwrap().undo.len(), undo, "no undo step for a rejected call");
        // Same for a rejected rename.
        assert!(s.execute("layer.set", &json!({ "name": "0", "newName": "X", "color": {"index": 3} })).is_err());
        assert_eq!(s.doc().unwrap().layer("0").unwrap(), &before);
        assert_eq!(s.state().unwrap().undo.len(), undo, "no undo step for a rejected call");
        // A valid colour-only edit of the current layer still applies.
        s.execute("layer.set", &json!({ "name": "0", "color": {"index": 3} })).unwrap();
        assert_ne!(s.doc().unwrap().layer("0").unwrap(), &before);
    }

    #[test]
    fn delete_and_purge_keep_layers_used_by_block_definitions() {
        let mut s = Session::new();
        s.execute("layer.add", &json!({ "name": "A", "color": {"index": 1} })).unwrap();
        s.execute("layer.setCurrent", &json!({ "name": "A" })).unwrap();
        let l = s.execute("line.add", &json!({ "points": [[0, 0], [1, 1]] })).unwrap()["ids"][0].as_str().unwrap().to_string();
        s.execute("block.addDialog", &json!({ "name": "B", "base": [0, 0], "ids": [l], "keep": "delete" })).unwrap();
        s.execute("layer.setCurrent", &json!({ "name": "0" })).unwrap();
        s.execute("block.insert", &json!({ "name": "B", "at": [5, 5] })).unwrap();
        assert!(s.execute("layer.delete", &json!({ "name": "A" })).is_err());
        s.execute("file.purge", &json!({})).unwrap();
        assert!(s.doc().unwrap().layer("A").is_some());
    }

    #[test]
    fn rename_repoints_paper_space_and_block_entities() {
        let mut s = Session::new();
        s.execute("layer.add", &json!({ "name": "A", "color": {"index": 1}, "current": true })).unwrap();
        s.execute("line.add", &json!({ "points": [[0, 0], [1, 1]] })).unwrap();
        s.execute("edit.selectAll", &json!({})).unwrap();
        s.execute("block.addDialog", &json!({ "name": "Part", "base": [0, 0], "keep": "delete" })).unwrap();
        s.execute("layout.set", &json!({ "name": "Layout1" })).unwrap();
        s.execute("line.add", &json!({ "points": [[0, 0], [1, 1]] })).unwrap();
        s.execute("layer.set", &json!({ "name": "A", "newName": "B" })).unwrap();
        let d = s.doc().unwrap();
        let on_layer = |name: &str| {
            let paper = d.layouts.iter().flat_map(|l| l.entities.iter());
            let blocks = d.blocks.values().flat_map(|b| b.entities.iter());
            paper.chain(blocks).filter(|e| e.common.layer == name).count()
        };
        assert_eq!(on_layer("A"), 0);
        assert_eq!(on_layer("B"), 2);
    }
}
