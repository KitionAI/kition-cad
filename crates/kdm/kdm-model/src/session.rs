//! [`CadSession`]: one drawing's KDM state and its [`CadModel`] view, for the engine's command
//! bridge.
//!
//! It is `kition_kit::session::KitSession<CadModel>`'s flow (transactions, per-actor undo, the
//! change exchange, the post-merge repair through [`KitModel::validate`], the view patched
//! through [`KitModel::apply`]), with the undo steps the engine's history can still reach counted
//! here, as Kition Slide's `SlideSession` does. Edits are diff-bridged: the engine changes its
//! own [`Drawing`], and [`CadSession::record`] writes what changed as one transaction
//! ([`write_changes`]), then adopts it as the view. A drawing has no blobs (raster images are
//! referenced by path). Everything here is `Send`.

use std::collections::HashMap;

use kition_cad_doc::Drawing;
use kition_kit::kdm::comments_part::{CommentsRole, KitionComments};
use kition_kit::kdm::{ActorId, DocId, KdmState, ObjectId, Origin, OriginKind, Tx, UndoOutcome, UndoScope, Version};
use kition_kit::session::{Damage, KitModel, KitSession, MemoryBlobs};

use crate::{CadModel, Ids, Result, canonical, handle_range, identify_cells, kit_err, next_handle, read_document, write_changes, write_document};

/// Writes a drawing's changes in a transaction ([`CadSession::write`]).
type WriteChanges<'a> = Box<dyn FnOnce(&mut Tx<'_>) -> Result<()> + 'a>;

/// One open drawing as a KDM state and the engine's view of it. See the module docs.
pub struct CadSession {
    inner: KitSession<CadModel>,
    /// This KDM state's undo and redo steps the engine's history can still take
    /// ([`CadSession::retain_steps`]): the KDM state keeps more.
    undo_steps: usize,
    redo_steps: usize,
    /// DXF references from the part for anchors that have no live object to look up.
    /// Used only to list the anchor again, never as evidence that its object exists.
    missing_places: HashMap<String, String>,
}

impl std::fmt::Debug for CadSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CadSession")
            .field("doc", &self.inner.kdm_state().doc_id())
            .field("actor", &self.inner.kdm_state().actor())
            .finish_non_exhaustive()
    }
}

impl CadSession {
    /// A new KDM state holding `drawing`, written in its creating transaction (not an undo step).
    /// The view is `drawing` itself (its table cells given ids where they had none).
    pub fn create(drawing: &Drawing) -> Result<Self> {
        Self::create_as(drawing, None)
    }

    /// [`CadSession::create`] as the document `doc_id` (the KDM state's internal id the drawing
    /// was given, or the one its earlier KDM state had); a new document when `None` or not an id.
    pub fn create_as(drawing: &Drawing, doc_id: Option<&str>) -> Result<Self> {
        let doc_id = doc_id.and_then(|id| DocId::parse(id).ok()).unwrap_or_default();
        let mut drawing = drawing.clone();
        identify_cells(&mut drawing);
        let drawing = &drawing;
        let mut ids = Ids::default();
        let (kdm_state, ()) = KdmState::create_with(CadModel::schema(), doc_id, ActorId::random(), &Origin::system("create"), |tx| {
            write_document(tx, drawing, &mut ids).map(|_| ())
        })
        .map_err(kit_err)?;
        let mut inner: KitSession<CadModel> = KitSession::from_kdm_state(kdm_state, Box::new(MemoryBlobs::default()))?;
        // `from_kdm_state` read the view back; put back the exact drawing and the ids
        // `write_document` minted for it.
        inner.model_mut().adopt(drawing.clone(), ids);
        Ok(Self { inner, undo_steps: 0, redo_steps: 0, missing_places: HashMap::new() })
    }

    /// Opens a snapshot (or a full change export) of another KDM state as a new KDM state of a fresh
    /// actor. The view's current properties are the defaults: they are each person's own
    /// ([`crate::CURRENT_VARS`]).
    pub fn open_snapshot(bytes: &[u8]) -> Result<Self> {
        let inner = KitSession::open_snapshot(bytes, Box::new(MemoryBlobs::default()), ActorId::random())?;
        Ok(Self { inner, undo_steps: 0, redo_steps: 0, missing_places: HashMap::new() })
    }

    /// The view: the drawing as of the last record, undo, redo or import. Its next handle is this
    /// KDM state's own ([`handle_range`]).
    pub fn drawing(&self) -> &Drawing {
        &self.inner.model().drawing
    }

    pub fn model(&self) -> &CadModel {
        self.inner.model()
    }

    /// The handles this KDM state mints new entities from.
    pub fn handle_range(&self) -> (u64, u64) {
        handle_range(self.inner.kdm_state().actor())
    }

    /// The next handle this KDM state mints in `d`.
    pub fn next_handle(&self, d: &Drawing) -> u64 {
        next_handle(self.inner.kdm_state().actor(), d)
    }

    /// Writes what differs between the view and `after` as one transaction of `origin`, then
    /// makes `after` the view. Answers how many undo steps that made: 1, or 0 when nothing
    /// replicated changed or `origin` is a `system`/`import` one (never an undo step). On failure
    /// nothing is written and the view is the KDM state's.
    pub fn record(&mut self, origin: &Origin, after: &Drawing) -> Result<u32> {
        let version = self.inner.version();
        self.write(after, |inner, write| inner.record(origin, write))?;
        let wrote = self.inner.version() != version;
        let undoable = wrote && !matches!(origin.kind, OriginKind::System | OriginKind::Import);
        if undoable {
            self.count_step();
        }
        Ok(u32::from(undoable))
    }

    /// [`CadSession::record`] into the top undo step of `origin`'s scope, which holds the KDM
    /// state's newest change (`KdmState::transact_in_step` refuses any other): for a command that is
    /// written as it goes. Answers whether the step is still one: `false` when, with this, it
    /// changes nothing.
    pub fn record_onto(&mut self, origin: &Origin, after: &Drawing) -> Result<bool> {
        let scope = UndoScope::of(origin.kind).unwrap_or(UndoScope::Person);
        let held = self.write(after, |inner, write| inner.record_in_step(scope, origin, write))?.1.is_some();
        if !held {
            self.undo_steps = self.undo_steps.saturating_sub(1);
        }
        Ok(held)
    }

    /// Hands what differs between the view and `after` to `transact`, which writes it, then makes
    /// `after` the view. On failure the view is the KDM state's.
    fn write<R>(&mut self, after: &Drawing, transact: impl FnOnce(&mut KitSession<CadModel>, WriteChanges<'_>) -> Result<R>) -> Result<R> {
        let mut after = after.clone();
        identify_cells(&mut after);
        let before = self.inner.model().drawing.clone();
        let mut ids = self.inner.model_mut().take_ids();
        let write = |tx: &mut Tx<'_>| write_changes(tx, &before, &after, &mut ids).map(|_| ()).map_err(Into::into);
        match transact(&mut self.inner, Box::new(write)) {
            Ok(value) => {
                self.inner.model_mut().adopt(after, ids);
                Ok(value)
            }
            Err(error) => {
                // The id maps may name objects the failed transaction never made: read them again.
                let model = CadModel::load(self.inner.kdm_state(), &MemoryBlobs::default())?;
                *self.inner.model_mut() = model;
                Err(error)
            }
        }
    }

    /// Counts a new undo step. It took the redo steps of its own scope, and no other's.
    fn count_step(&mut self) {
        self.undo_steps = self.undo_steps.saturating_add(1);
        let kdm = self.inner.kdm_state();
        self.redo_steps = self.redo_steps.min(kdm.redo_depth(UndoScope::Person).saturating_add(kdm.redo_depth(UndoScope::Agent)));
    }

    /// Writes comment threads (`crate::comments`) as one transaction of `principal` that is no
    /// undo step of anyone's: comments are not part of undo, so the person's and the agent's Undo
    /// take back drawing changes only. The drawing (the view) is unchanged.
    pub fn write_comments<R>(
        &mut self,
        principal: &str,
        f: impl FnOnce(&CadModel, &mut Tx<'_>) -> std::result::Result<R, String>,
    ) -> std::result::Result<R, String> {
        let origin = Origin::new(OriginKind::System, principal).with_label("comment");
        let mut failed = None;
        let result = self.inner.execute(&origin, |model, tx| {
            f(model, tx).map_err(|error| {
                failed = Some(error.clone());
                kition_kit::session::KitError::new(error)
            })
        });
        result.map(|(value, _)| value).map_err(|error| failed.unwrap_or_else(|| error.to_string()))
    }

    /// Brings the comment threads in line with the comments part the host stored
    /// ([`KitSession::reconcile_comments`]: the part wins for `home`, a DXF's; it only gives back
    /// user ids for `mirror`, a `.kcad`'s), as one `system` change that is no undo step.
    pub fn reconcile_comments(&mut self, part: &KitionComments) -> Result<Damage> {
        if part.role == CommentsRole::Mirror {
            return self.inner.reconcile_comments(part);
        }
        // The SDK copies home anchors verbatim. Translate them before it compares the
        // part with the state so a second open of the same drawing changes nothing.
        let mut local = part.clone();
        let mut missing = HashMap::new();
        for thread in &mut local.threads {
            crate::comments::local_anchor(self.model(), &mut thread.anchor, &mut missing);
        }
        let damage = self.inner.reconcile_comments(&local)?;
        self.missing_places = missing;
        Ok(damage)
    }

    /// What a missing object in a comment anchor was called in the DXF.
    pub fn missing_comment_tool_id(&self, object: &str) -> Option<&str> {
        self.missing_places.get(object).map(String::as_str)
    }

    /// Takes the comment threads of `earlier`, the KDM state this drawing left, each on what it
    /// was on: this KDM state gave the entities and layouts new objects, found here by handle and
    /// by name. Answers whether there were any.
    pub fn take_threads(&mut self, earlier: &CadSession) -> Result<bool> {
        let (was, now) = (&earlier.model().ids, &self.model().ids);
        let entity = |id: &str| was.entities.local(&ObjectId::from_string(id)).and_then(|h| now.entity(h));
        let layout = |id: &str| {
            let name = was.layouts.iter().find(|(_, slot)| slot.object.as_str() == id).map(|(name, _)| name)?;
            now.layouts.get(name).map(|slot| &slot.object)
        };
        let mut threads = kition_kit::session::state(earlier.kdm_state())?;
        for anchor in threads.values_mut().filter_map(|object| object.get_mut("anchor")) {
            for id in anchor.get_mut("ids").and_then(serde_json::Value::as_array_mut).into_iter().flatten() {
                if let Some(object) = id.as_str().and_then(entity) {
                    *id = object.as_str().into();
                }
            }
            if let Some(object) = anchor.get("page").and_then(serde_json::Value::as_str).and_then(layout) {
                anchor["page"] = object.as_str().into();
            }
        }
        self.put_comments(threads)
    }

    /// Makes the comment threads and comments of `theirs`, the objects of a state of this document,
    /// this KDM state's.
    fn put_comments(&mut self, theirs: kition_kit::session::State) -> Result<bool> {
        use kition_kit::session::{state, write_state};
        let is_comment = |object: &serde_json::Value| {
            kition_kit::kdm::comment::is_comment_type(object.get("$type").and_then(serde_json::Value::as_str).unwrap_or_default())
        };
        let before = state(self.inner.kdm_state())?;
        let mut after = before.clone();
        after.retain(|_, object| !is_comment(object));
        after.extend(theirs.into_iter().filter(|(_, object)| is_comment(object)));
        if before == after {
            return Ok(false);
        }
        let schema = CadModel::schema();
        self.inner.execute(&Origin::system("import"), |_, tx| write_state(tx, &schema, &before, &after))?;
        Ok(true)
    }

    /// Import only the file difference, without adding or replacing either undo history.
    /// `before` is the saved-file form, so regenerated DXF caches do not become outside edits.
    /// The file's entities pair with the KDM state's by handle (the ids map), never by object id.
    pub fn reread(&mut self, before: &Drawing, after: &Drawing) -> Result<Damage> {
        let mut ids = self.inner.model().ids.clone();
        self.inner.reread(|_, tx| write_changes(tx, before, after, &mut ids).map(|_| ()).map_err(Into::into))
    }

    /// Whether the KDM state holds `drawing`'s content, compared id-blind ([`canonical`]) as
    /// [`read_document`] reads both back. Errs if `drawing` cannot be written to a KDM state.
    pub fn holds(&self, drawing: &Drawing) -> Result<bool> {
        let mut ids = Ids::default();
        let (scratch, ()) = KdmState::create_with(CadModel::schema(), DocId::new(), ActorId::random(), &Origin::system("create"), |tx| {
            write_document(tx, drawing, &mut ids).map(|_| ())
        })
        .map_err(kit_err)?;
        let (theirs, _) = read_document(&scratch).map_err(kit_err)?;
        let (mine, _) = read_document(self.inner.kdm_state()).map_err(kit_err)?;
        Ok(canonical(&theirs) == canonical(&mine))
    }

    /// Whether the KDM state holds what a file saved from it holds: `file` (a drawing read from
    /// DXF) against this KDM state's view saved as DXF and read back the same way, so what DXF does
    /// not keep (or writes from the next handle, `$HANDSEED`) does not count, nor do the current
    /// properties, which are each person's own. A host reopening a
    /// file with the KDM state it stored beside it asks this before recording the file on top.
    pub fn holds_file(&self, file: &Drawing) -> Result<bool> {
        let bytes = kition_cad_io::write(self.drawing(), "drawing.dxf").map_err(kit_err)?;
        let mine = crate::decode("drawing.dxf", &bytes)?;
        Ok(file_form(&mine) == file_form(file))
    }

    /// Undoes this KDM state's last step of the person (never an import or a repair), repairs the
    /// result and patches the view. Answers whether there was one, and the damage.
    pub fn undo(&mut self) -> Result<(bool, Damage)> {
        self.undo_in(UndoScope::Person).map(|(outcome, damage)| (outcome.is_done(), damage))
    }

    pub fn redo(&mut self) -> Result<(bool, Damage)> {
        self.redo_in(UndoScope::Person).map(|(outcome, damage)| (outcome.is_done(), damage))
    }

    /// [`CadSession::undo`] in `scope` (KitModel M12a): the person's and the agents' steps on this
    /// KDM state are separate histories. Answers which steps the KDM state took off its stack
    /// ([`UndoOutcome`]: those it passed over, with nothing left to change, and the one it took
    /// back; together they become one redo step) and the damage. The steps counted here
    /// ([`CadSession::steps`]) follow: every step taken off leaves, one comes onto the other stack.
    pub fn undo_in(&mut self, scope: UndoScope) -> Result<(UndoOutcome, Damage)> {
        self.step_in(scope, true)
    }

    /// Redoes the last undone step of `scope`, answering like [`CadSession::undo_in`].
    pub fn redo_in(&mut self, scope: UndoScope) -> Result<(UndoOutcome, Damage)> {
        self.step_in(scope, false)
    }

    fn step_in(&mut self, scope: UndoScope, undo: bool) -> Result<(UndoOutcome, Damage)> {
        let can = if undo { self.can_undo_in(scope) } else { self.can_redo_in(scope) };
        if !can {
            return Ok((UndoOutcome::default(), Damage::None));
        }
        let (outcome, damage) = if undo { self.inner.undo_in_outcome(scope)? } else { self.inner.redo_in_outcome(scope)? };
        let (from, to) = if undo { (&mut self.undo_steps, &mut self.redo_steps) } else { (&mut self.redo_steps, &mut self.undo_steps) };
        *from = from.saturating_sub(outcome.steps());
        if outcome.is_done() {
            *to = to.saturating_add(1);
        }
        Ok((outcome, damage))
    }

    /// Whether the person has an undo step to take: one of this KDM state's, not trimmed by
    /// [`CadSession::retain_steps`].
    pub fn can_undo(&self) -> bool {
        self.can_undo_in(UndoScope::Person)
    }

    pub fn can_redo(&self) -> bool {
        self.can_redo_in(UndoScope::Person)
    }

    pub fn can_undo_in(&self, scope: UndoScope) -> bool {
        self.inner.can_undo_in(scope) && self.undo_steps > 0
    }

    pub fn can_redo_in(&self, scope: UndoScope) -> bool {
        self.inner.can_redo_in(scope) && self.redo_steps > 0
    }

    /// Keeps only the newest `undo` undo steps and the next `redo` redo steps reachable (the
    /// engine history's own).
    pub fn retain_steps(&mut self, undo: usize, redo: usize) {
        self.undo_steps = self.undo_steps.min(undo);
        self.redo_steps = self.redo_steps.min(redo);
    }

    /// Undo and redo steps reachable, as [`CadSession::retain_steps`] left them.
    pub fn steps(&self) -> (usize, usize) {
        (self.undo_steps, self.redo_steps)
    }

    /// Takes a draft's changes (made on a KDM state forked from this one) in as one transaction of
    /// `origin` (`KitSession::merge_changes`), repaired inside it (one undo step), with the edits
    /// made here since the fork kept and the view patched as an import does. Answers the undo
    /// steps it made (1, or 0 when nothing changed or `origin` is a `system`/`import` one) and the
    /// scope the KDM state put the step in (the person's who accepts it, whoever made the draft:
    /// data model D9) with the damage. A refused merge (a collision, or a repair that fails)
    /// changes nothing, and so does a merge the repair takes back entirely (the draft's only
    /// change an entity put on a layer deleted here meanwhile, which the repair moves back to
    /// `0`): the KDM state records no step and answers no scope and `Damage::None`.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> (u32, Result<(Option<UndoScope>, Damage)>) {
        let before = self.inner.version();
        let result = self.inner.merge_changes(bytes, origin);
        let scope = result.as_ref().ok().and_then(|(scope, _)| *scope);
        (self.took_in(&before, scope), result)
    }

    /// What merging a draft's changes would change in the KDM state now, the drawing's repair
    /// included as [`CadSession::merge_changes`] runs it (`KitSession::compare_changes`), so a
    /// draft's preview is what accepting it gives; nothing changes.
    pub fn compare_changes(&self, bytes: &[u8]) -> Result<kition_kit::kdm::diff::StateDiff> {
        self.inner.compare_changes(bytes)
    }

    /// The replicated state merging a draft's changes would give, the drawing's repair included
    /// (`KitSession::merged_state`); nothing changes.
    pub fn merged_state(&self, bytes: &[u8]) -> Result<serde_json::Value> {
        self.inner.merged_state(bytes)
    }

    /// Writes the state `snapshot` holds (a checkpoint's snapshot of this document) over the
    /// KDM state by object id as one transaction of `origin` (`KitSession::restore_state`), so every
    /// object the two share keeps its id; answers as [`CadSession::merge_changes`] does, the step
    /// in `origin`'s scope. Nothing changes when the states are equal, nor when the drawing's
    /// repair takes back all the restore wrote (`KitSession::restore_state` writes through
    /// `KdmState::transact_unless_unchanged`): the version stays, no step is recorded, and the
    /// answer names no scope. Another document's snapshot is refused.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> (u32, Result<(Option<UndoScope>, Damage)>) {
        let before = self.inner.version();
        let result = self.inner.restore_state(snapshot, origin);
        // `KitSession::restore_state` answers only its damage: the restore recorded a step of
        // `origin`'s scope (none for a `system` or `import` origin) only when it changed the KDM state.
        let scope = if self.inner.version() == before { None } else { UndoScope::of(origin.kind) };
        let result = result.map(|damage| (scope, damage));
        (self.took_in(&before, scope), result)
    }

    /// After a merge or a restore since `before`: counts what it wrote as one undo step when it
    /// went to an undo scope, as [`CadSession::record`] does.
    fn took_in(&mut self, before: &Version, scope: Option<UndoScope>) -> u32 {
        let undoable = self.inner.version() != *before && scope.is_some();
        if undoable {
            self.count_step();
        }
        u32::from(undoable)
    }

    /// Imports remote or stored changes, repairs the merged state and patches the view. An
    /// import whose repair or view load fails has still imported its changes:
    /// [`CadSession::view_loaded`] tells whether the view followed.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        use kition_kit::kdm::live_port::LiveRequest;
        // A CAD command batch uses the drawing model's validation. The object API's
        // read-only handle check applies only to external object-model operations.
        match LiveRequest::from_import(bytes) {
            Some(LiveRequest::Start(seq)) => self.inner.start_live(seq).map(|()| Damage::None),
            Some(LiveRequest::Accept(seq, changes)) => self.inner.accept_live(seq, &changes).map(|()| Damage::None),
            Some(LiveRequest::Receive(seq, changes, _)) => self.inner.receive_live(seq, &changes),
            _ => self.inner.import_changes(bytes),
        }
    }

    /// Whether the KDM state as it is now reads into a view.
    pub fn view_loaded(&self) -> bool {
        read_document(self.inner.kdm_state()).is_ok()
    }

    pub fn export_changes(&self, since: &Version) -> Result<Vec<u8>> {
        self.inner.export_changes(since)
    }

    pub fn version(&self) -> Version {
        self.inner.version()
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.inner.snapshot()
    }

    pub fn state_hash(&self) -> Result<String> {
        self.inner.state_hash()
    }

    pub fn doc_id(&self) -> DocId {
        self.inner.kdm_state().doc_id()
    }

    pub fn actor(&self) -> ActorId {
        self.inner.kdm_state().actor()
    }

    pub fn kdm_state(&self) -> &KdmState {
        self.inner.kdm_state()
    }

    /// The object of the entity with handle `h` in the view, for tests and tools.
    pub fn entity_object(&self, h: kition_cad_doc::Handle) -> Option<ObjectId> {
        self.inner.model().ids().entities.object(h).cloned()
    }
}

/// A drawing read from DXF, compared id-blind and without `$HANDSEED` (the writer numbers its
/// structural handles from the drawing's next handle, which is each KDM state's own).
fn file_form(d: &Drawing) -> serde_json::Value {
    let mut d = d.clone();
    d.header.vars.remove("HANDSEED");
    canonical(&d)
}
