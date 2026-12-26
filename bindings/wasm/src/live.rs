//! Durable lease subjects, command footprints and geometry for the SDK collaboration overlay.
use kdm_model::Table;
use kition_cad_doc::{EntityStore, Space};
use kition_kit::{
    KitDocument,
    kdm::{ObjectId, diff::diff_states},
};
use serde_json::{Value, json};

use crate::{CadDocument, KitTools, engine_error, in_place};

impl CadDocument {
    pub fn collaboration_scene(&mut self) -> Result<Value, String> {
        self.version()?;
        let state = self.session.state().map_err(engine_error)?;
        let kdm = state.kdm().ok_or("drawing has no KDM state")?;
        let ids = kdm.model().ids();
        let doc = &state.doc;
        let place = self.placement();
        let active = state.edit_space();
        let mut objects = Vec::new();
        let mut store = |entities: &EntityStore, parent: &str, visible: bool| {
            for e in entities.iter() {
                let Some(id) = ids.entity(e.handle) else { continue };
                let extents = if visible && doc.is_visible(e) {
                    let b = kition_cad_doc::entity_bounds(doc, e, 0);
                    (!b.is_empty()).then(|| {
                        let (left, bottom) = place.to_doc(b.min);
                        let (right, top) = place.to_doc(b.max);
                        json!({"x": left, "y": top, "width": right - left, "height": bottom - top})
                    })
                } else {
                    None
                };
                let edit = match e.kind {
                    kition_cad_doc::EntityKind::Text(_)
                    | kition_cad_doc::EntityKind::MText(_)
                    | kition_cad_doc::EntityKind::Dimension(_)
                    | kition_cad_doc::EntityKind::AttDef(_) => in_place::request(doc, e),
                    _ => None,
                };
                objects.push(json!({"id":id.as_str(),"handle":e.handle.hex(),"parent":parent,"extents":extents,"edit":edit}));
            }
        };
        store(&doc.model, "model", active == Space::Model);
        for layout in &doc.layouts {
            if let Some(id) = ids.layout(&layout.name) {
                store(&layout.entities, id.as_str(), active == Space::Paper(layout.name.clone()));
            }
        }
        for block in doc.blocks.values() {
            if let Some(id) = ids.block(&block.name) {
                store(&block.entities, id.as_str(), false);
            }
        }
        for (ty, parent) in Table::ALL.iter().map(|t| (t.ty(), t.field())).chain([("Block", "blocks"), ("Layout", "layouts")]) {
            for id in kdm.kdm_state().objects_of_type(ty) {
                let name = kdm.kdm_state().get(&id, "name").map_err(engine_error)?;
                let children: Vec<_> = if ty == "Group" {
                    doc.groups
                        .iter()
                        .find(|g| Some(g.name.as_str()) == name.as_str())
                        .into_iter()
                        .flat_map(|g| &g.members)
                        .filter_map(|h| ids.entity(*h).map(ObjectId::as_str))
                        .collect()
                } else {
                    Vec::new()
                };
                objects.push(
                    json!({"id":id.as_str(),"name":name,"parent":parent,"container":matches!(ty,"Layout"|"Block"|"Group"),"members":children,"kind":ty}),
                );
            }
        }
        let selection: Vec<_> = state.selection.iter().filter_map(|h| ids.entity(*h).map(ObjectId::as_str)).collect();
        Ok(json!({"objects":objects,"selection":selection,"running":self.session.running.as_ref().map(|r|&r.id),"grip":self.hot_grip.is_some()}))
    }

    /// Run the parameterized command on an isolated KDM state with the caller's space, selection
    /// and clipboard. This includes implicit victims, e.g. a fence trim or a layer merge.
    pub fn collaboration_plan(&mut self, command: &str, params: Value, agent: &Value) -> Result<Value, String> {
        self.version()?;
        let mut preview = self.fork_for_premises()?;
        // Use the live view, including the uncommitted steps of a running command,
        // and the same handle seed. Only the speculative KDM state receives these writes.
        let state = self.session.state().map_err(engine_error)?;
        let shown = preview.session.state_mut().map_err(engine_error)?;
        (shown.doc, shown.others) = (state.doc.clone(), state.others);
        preview.session.viewport_px = self.session.viewport_px;
        preview.session.cursor = self.session.cursor;
        preview.session.cursor_deferred = self.session.cursor_deferred;
        preview.session.tracking = self.session.tracking.clone();
        preview.session.point_mods.clone_from(&self.session.point_mods);
        preview.session.pending_window = self.session.pending_window;
        preview.press = self.press;
        preview.press_hit = self.press_hit;
        preview.press_grip = self.press_grip;
        preview.dragging = self.dragging;
        preview.cursor = self.cursor;
        preview.hit = self.hit;
        preview.aim = self.aim;
        preview.shift = self.shift;
        preview.hot_grip.clone_from(&self.hot_grip);
        preview.marked.clone_from(&self.marked);
        preview.dynamic_entry.clone_from(&self.dynamic_entry);
        preview.viewport_synced = self.viewport_synced;
        if let Some(running) = &self.session.running {
            let mut plan = self.plan_running.take().filter(|r| r.id == running.id).ok_or("drawing command preview lost its prompt")?;
            plan.before = running.before.clone();
            plan.selection_before.clone_from(&running.selection_before);
            plan.others = running.others;
            plan.since = running.since.clone();
            plan.edited = running.edited;
            plan.parted = running.parted;
            preview.session.running = Some(plan);
        }
        if let Some(saved) = agent["state"].as_str() {
            preview.restore_editor_state(&serde_json::from_str(saved).map_err(engine_error)?)?;
        }
        if !agent["set"].is_null() {
            preview.set_context(&serde_json::from_value(agent["set"].clone()).map_err(engine_error)?)?;
        }
        let before = preview.session.preview_state().map_err(engine_error)?;
        if let Some(method) = agent["tool"].as_str() {
            let string = |i: usize| params[i].as_str().unwrap_or_default();
            let zoom = |i: usize| params[i].as_f64().unwrap_or(1.0);
            match method {
                "selectTool" => preview.select_tool(string(0), zoom(1))?,
                "pointer" => preview.pointer(&serde_json::from_str(string(0)).map_err(engine_error)?)?,
                "toolKey" => preview.key(string(0), serde_json::from_str(string(1)).map_err(engine_error)?, zoom(2))?,
                "toolText" => KitTools::text(&mut preview, string(0), zoom(1))?,
                _ => return Err(format!("unknown drawing input {method}")),
            };
        } else if let Some(origin) = agent.get("origin") {
            preview.execute_as(command, params, &kition_cad_engine::Origin::decode(&origin.to_string()).ok_or("invalid command origin")?)?;
        } else {
            preview.execute(command, params)?;
        }
        let after = preview.session.preview_state().map_err(engine_error)?;
        self.plan_running = preview.session.running;
        Ok(diff_states(&before, &after).to_json())
    }

    pub fn collaboration_pick(&self, x: f64, y: f64, zoom: f64) -> Value {
        let at = self.placement().to_world(x, y);
        let grip = self.pick_grip(at, zoom);
        let hit = grip.as_ref().map(|g| g.handle).or_else(|| self.session.hover(at, self.session.pick_aperture()));
        json!({"id":hit.and_then(|h|self.session.kdm()?.model().ids().entity(h)).map(ObjectId::as_str),"grip":grip.is_some()})
    }
}
