//! The command bridge to each drawing's KDM state, the same design as Kition
//! Slide's, Film's and Photo's.
//!
//! A drawing's KDM state ([`kdm_model::CadSession`]) is its shared source of truth; [`DocState::doc`]
//! is the engine's own view of it. Commands and interactive commands run exactly as before on the
//! in-memory [`Drawing`]; at the end of every top-level call ([`Session::execute`],
//! [`Session::start`], [`Session::input`], [`Session::cmdline`], [`Session::script`],
//! [`Session::cancel`], [`Session::undo`], [`Session::redo`], and [`Session::sync_kdm`] for
//! hosts that change the drawing directly, such as a view inside a layout viewport) the bridge
//! writes what changed since the KDM state last saw it ([`Link::synced`]) as one transaction per
//! new history step, found by [`DocState::pushed`] (a counter, not the stack's length: at the
//! limit a push drops the oldest step). So nested commands, the post-command passes (groups
//! pruned, constraints re-solved, associative dimensions updated) and the panic guard's rollback
//! are all replicated, each in the transaction of the step they belong to. A running interactive
//! command is written when it ends, as the one step it is (an import in the middle of it writes
//! it so far first; the step then undoes every transaction it took). One that is refused, or
//! fails, ends: its own edits and those transactions go back, and what others changed while it ran
//! stays ([`Running::since`]). When another command of the same history changes the drawing
//! beside it, what it drew until then becomes a step of its own first ([`Session::part_running`]).
//!
//! Undo is per person: each history step remembers how many KDM state undo steps it took
//! ([`crate::Snapshot::steps`]); undo and redo step the KDM state that many times and take the
//! KDM state's result (with every collaborator's edit since) as the drawing, not the engine's own
//! snapshot. The selection, the previous selection, the space and MSPACE viewport, views and view
//! history, the cursor, tracking, the running command and the clipboard are this person's own:
//! never written; after an import the selection drops what vanished and the space follows a
//! renamed layout ([`DocState::follow_kdm`]).
//!
//! New entities take handles from this KDM state's own range ([`kdm_model::handle_range`]):
//! [`DocState::fit_handseed`] moves the drawing's next handle into it, so two people drawing at
//! once never mint the same handle.
//!
//! A step the KDM state does not hold ([`crate::Snapshot::dropped`]: it keeps fewer steps of a scope
//! than the history) is not offered: the engine's own snapshot from before it lacks whatever came
//! in since.
//!
//! A KDM state that refuses a write or an undo is left ([`Session::kdm_resets`]): the drawing keeps
//! working from its own history snapshots, as far back as nobody else changed it since
//! ([`crate::Snapshot::behind`]), and the next edit makes a fresh KDM state, which takes the comment
//! threads of the one that was left.

use std::sync::Arc;

use kdm_model::CadSession;
use kdm_model::kition_kit::kdm::comment::{self, CommentThread};
use kdm_model::kition_kit::kdm::{Origin, UndoScope, Version};
use kdm_model::kition_kit::session::Damage;
use kition_cad_doc::{Drawing, Space};

use crate::{DocState, EngineError, Result, Running, Session, View};

/// The origin of the local person's commands (used when nothing else was set with
/// [`Session::execute_as`]/[`Session::set_origin`]).
pub fn local_person() -> Origin {
    Origin::person("person:local")
}

fn kdm_error(error: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("drawing KDM state: {error}"))
}

fn no_kdm_state() -> EngineError {
    EngineError::Other("the drawing has no KDM state and none could be made".into())
}

/// The drawing a command runs in, before a call that may change it beside the command
/// ([`Session::beside_running`]).
pub(crate) struct Beside {
    uid: u64,
    doc: Arc<Drawing>,
    /// The running command's [`Running::since`].
    since: Arc<Drawing>,
    /// [`DocState::pushed`].
    pushed: u64,
    /// The call belongs to the running command's history.
    own: bool,
}

impl Beside {
    /// What changes the drawing is others' work, whoever takes it in.
    fn by_others(self) -> Self {
        Beside { own: false, ..self }
    }
}

/// One drawing's bridge state.
#[derive(Debug)]
pub struct Link {
    /// The KDM state, made lazily (the first edit or passthrough); `None` again after a reset.
    pub(crate) kdm: Option<CadSession>,
    /// The drawing as last written to (or read from) the KDM state.
    pub(crate) synced: Arc<Drawing>,
    pub(crate) resets: u64,
    /// [`DocState::pushed`] when the bridge last looked.
    pub(crate) mark: u64,
    /// KDM state steps written for a running command before it ended (an import in the middle of
    /// it): they belong to the step it pushes. They are the newest of their scope.
    pub(crate) pending: u32,
    /// The KDM state's version once the newest of `pending` was written: while it is this one, the
    /// command's next edits join that step.
    pub(crate) written: Option<Version>,
    /// KDM state steps of a running command written before another origin's command ran in the
    /// middle of it ([`Session::hold_running_edits`]): kept from that command's step, they go back
    /// to `pending` when it returns.
    pub(crate) held: u32,
    /// The scope `pending` and `held` are steps of.
    pub(crate) running: Option<UndoScope>,
    /// The drawing could not be held in a KDM state (it holds a number that is not finite, or a
    /// handle twice): edits do not try again until a host asks for the KDM state.
    pub(crate) refused: bool,
    /// The KDM state's internal document id before the drawing has a KDM state: the one given to
    /// an opened or new drawing ([`DocState::set_identity`]). Its first KDM state is made as that
    /// document; a file never carries it (document-data D17).
    pub(crate) identity: Option<String>,
    /// The KDM state that was left, until the next one has its comment threads.
    pub(crate) left: Option<CadSession>,
}

impl Link {
    pub(crate) fn new(doc: &Arc<Drawing>) -> Self {
        Self {
            kdm: None,
            synced: doc.clone(),
            resets: 0,
            mark: 0,
            pending: 0,
            written: None,
            held: 0,
            running: None,
            refused: false,
            identity: None,
            left: None,
        }
    }
}

/// The KDM state's view as the drawing, with a next handle never below `floor` when `floor` is in
/// the KDM state's own range, and `current`'s current properties (the current layer, styles…:
/// each person's own, never replicated, [`kdm_model::CURRENT_VARS`]).
fn view_of(kdm: &CadSession, floor: u64, current: &Drawing) -> Arc<Drawing> {
    let mut d = kdm.drawing().clone();
    kdm_model::carry_current(current, &mut d);
    let (start, end) = kdm.handle_range();
    if (start..end).contains(&floor) {
        d.handseed = d.handseed.max(floor);
    }
    Arc::new(d)
}

impl DocState {
    /// The drawing's KDM state, if it has made one.
    pub fn kdm(&self) -> Option<&CadSession> {
        self.link.kdm.as_ref()
    }

    /// How many times the drawing left its KDM state (a write or undo the KDM state refused).
    pub fn kdm_resets(&self) -> u64 {
        self.link.resets
    }

    /// Sets the KDM state's internal document id before the drawing has a KDM state; ignored once
    /// it has one.
    pub fn set_identity(&mut self, doc_id: Option<String>) {
        if self.link.kdm.is_none() {
            self.link.identity = doc_id;
        }
    }

    /// Writes what the drawing changed since the KDM state last saw it: one transaction per
    /// history step pushed since the last look; a change that pushed none belongs to the top step,
    /// and is a `system` one (no undo step) when there is no step for it to belong to (a file's
    /// caches dropped as it opens) or right after an undo (so the redo steps survive). A running
    /// command (`live`) is left for its end unless `force` (an import must not lose it).
    pub(crate) fn sync_kdm(&mut self, origin: &Origin, force: bool, live: bool) {
        let pushed = self.pushed_since(self.link.mark);
        self.link.mark = self.pushed;
        if pushed.is_empty() && self.link.pending == 0 && Arc::ptr_eq(&self.link.synced, &self.doc) {
            return;
        }
        if pushed.is_empty() && UndoScope::of(origin.kind).is_none() {
            // Host edits have no undo scope. Keep them through both Undo and Redo, even
            // when they arrive between two steps of an interactive command.
            let after = self.doc.clone();
            let _ = self.record_kdm(origin, &after);
            self.others_came_in();
        } else if pushed.is_empty() {
            if live {
                if force {
                    let after = self.doc.clone();
                    self.record_running(origin, &after);
                }
                return;
            }
            let mut made = [(self.link.running, std::mem::take(&mut self.link.pending)), (UndoScope::of(origin.kind), 0)];
            if !Arc::ptr_eq(&self.link.synced, &self.doc) {
                // Nothing the history holds can take this back: the KDM state must not offer it as a
                // step of the person's either.
                let onto = self.redo.is_empty() && self.undo.last().is_some_and(|top| !top.dropped && Some(top.scope) == made[1].0);
                let origin = if onto { origin.clone() } else { Origin::system("view") };
                let after = self.doc.clone();
                made[1].1 = self.record_kdm(&origin, &after).unwrap_or(0);
            }
            // Each to the last step of the scope whose steps they are.
            for (scope, steps) in made {
                if let Some(last) = self.undo.iter_mut().rev().find(|e| Some(e.scope) == scope).filter(|e| !e.dropped) {
                    last.steps = last.steps.saturating_add(steps);
                }
            }
        } else {
            let last = pushed.end.saturating_sub(1);
            for i in pushed {
                let after = self.undo.get(i + 1).map(|e| e.doc.clone()).unwrap_or_else(|| self.doc.clone());
                let mut steps = if i == last { std::mem::take(&mut self.link.pending) } else { 0 };
                if !Arc::ptr_eq(&self.link.synced, &after) {
                    match self.record_kdm(origin, &after) {
                        Some(n) => steps = steps.saturating_add(n),
                        None => break,
                    }
                }
                if let Some(e) = self.undo.get_mut(i) {
                    // A command's first part has its own already ([`Session::part_running`]).
                    e.steps = e.steps.saturating_add(steps);
                }
            }
        }
        if self.link.refused {
            self.none_held();
        }
        self.fit_handseed();
        self.trim_kdm();
    }

    /// Writes `after` on top of the KDM state (made now, baselined on [`Link::synced`], if there is
    /// none) and answers the undo steps that took; `None` when the KDM state refused and was left.
    fn record_kdm(&mut self, origin: &Origin, after: &Arc<Drawing>) -> Option<u32> {
        if self.link.kdm.is_none() {
            if self.link.refused {
                self.link.synced = after.clone();
                return Some(0);
            }
            match CadSession::create_as(&self.link.synced, self.link.identity.as_deref()) {
                Ok(kdm) => self.attach_kdm(kdm),
                Err(error) => {
                    log::warn!("the drawing can't be held in a KDM state: {error}");
                    self.link.refused = true;
                    self.link.synced = after.clone();
                    return Some(0);
                }
            }
        }
        let kdm = self.link.kdm.as_mut()?;
        match kdm.record(origin, after) {
            Ok(steps) => {
                self.link.synced = after.clone();
                Some(steps)
            }
            Err(error) => {
                log::warn!("the drawing KDM state refused an edit: {error}");
                self.detach_kdm();
                None
            }
        }
    }

    /// Writes what a running command, `origin`'s, drew so far: the drawing `after`. All it writes
    /// until something else is written is one step of the KDM state, which keeps few of a scope.
    fn record_running(&mut self, origin: &Origin, after: &Arc<Drawing>) {
        if Arc::ptr_eq(&self.link.synced, after) {
            return;
        }
        let newest = self.link.kdm.as_ref().map(CadSession::version);
        if self.link.pending > 0
            && newest.is_some()
            && newest == self.link.written
            && let Some(kdm) = self.link.kdm.as_mut()
        {
            match kdm.record_onto(origin, after) {
                Ok(held) => {
                    self.link.synced = after.clone();
                    self.link.pending = self.link.pending.saturating_sub(u32::from(!held));
                }
                Err(error) => {
                    log::warn!("the drawing KDM state refused an edit: {error}");
                    self.detach_kdm();
                }
            }
        } else {
            let steps = self.record_kdm(origin, after).unwrap_or(0);
            self.link.pending = self.link.pending.saturating_add(steps);
        }
        self.link.running = UndoScope::of(origin.kind);
        self.link.written = self.link.kdm.as_ref().map(CadSession::version);
    }

    /// The KDM state, made now from the current drawing if there is none yet (anything not written
    /// yet is written first; a running command stays for its end unless `force`).
    pub(crate) fn ensure_kdm(&mut self, origin: &Origin, force: bool, live: bool) -> Option<&mut CadSession> {
        self.sync_kdm(origin, force, live);
        if self.link.kdm.is_none() {
            match CadSession::create_as(&self.doc, self.link.identity.as_deref()) {
                Ok(kdm) => {
                    self.attach_kdm(kdm);
                    self.link.synced = self.doc.clone();
                    self.link.refused = false;
                    self.none_held();
                    self.fit_handseed();
                }
                Err(error) => {
                    log::warn!("the drawing can't be held in a KDM state: {error}");
                    self.link.refused = true;
                    return None;
                }
            }
        }
        self.link.kdm.as_mut()
    }

    /// Moves the drawing's next handle into this KDM state's own range (when it is not there yet:
    /// a drawing just opened, or one an AUDIT moved past every handle in use). A drawing that
    /// was clean stays clean: the next handle is not part of its content.
    pub(crate) fn fit_handseed(&mut self) {
        let Some(kdm) = self.link.kdm.as_ref() else { return };
        let (start, end) = kdm.handle_range();
        if (start..end).contains(&self.doc.handseed) {
            return;
        }
        let next = kdm.next_handle(&self.doc);
        let clean = Arc::ptr_eq(&self.doc, &self.saved);
        let synced = Arc::ptr_eq(&self.doc, &self.link.synced);
        Arc::make_mut(&mut self.doc).handseed = next;
        if clean {
            self.saved = self.doc.clone();
        }
        if synced {
            self.link.synced = self.doc.clone();
        }
    }

    /// Leaves the KDM state: every step's KDM state steps were the dropped KDM state's, and a fresh one
    /// never holds them.
    pub(crate) fn detach_kdm(&mut self) {
        // The drawing stays the same Kition document: the next KDM state is made under its id, so
        // the file it saves to keeps naming it.
        if let Some(kdm) = self.link.kdm.take() {
            self.link.identity = Some(kdm.doc_id().to_string());
            self.link.left = Some(kdm);
        }
        self.link.resets = self.link.resets.saturating_add(1);
        self.link.synced = self.doc.clone();
        self.link.pending = 0;
        self.link.held = 0;
        self.none_held();
    }

    /// Makes `kdm` the drawing's KDM state, with the comment threads of the one it left.
    fn attach_kdm(&mut self, mut kdm: CadSession) {
        if let Some(left) = self.link.left.take()
            && let Err(error) = kdm.take_threads(&left)
        {
            log::warn!("the comment threads of the drawing's earlier KDM state could not be taken over: {error}");
            self.link.left = Some(left);
        }
        self.link.kdm = Some(kdm);
    }

    /// No step of the history is one the KDM state holds.
    fn none_held(&mut self) {
        for e in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            (e.steps, e.dropped) = (0, true);
        }
    }

    /// The drawing took in changes no step of its history made: no snapshot has them.
    fn others_came_in(&mut self) {
        self.others = self.others.saturating_add(1);
        crate::behind(&mut self.undo);
        crate::behind(&mut self.redo);
    }

    /// Marks the steps the KDM state holds no more: it keeps fewer steps of a scope than the
    /// history, and the oldest go. Above them are those of a running command no history step has yet.
    fn drop_unheld(&mut self) {
        let running = self.link.pending.saturating_add(self.link.held) as usize;
        let Some(kdm) = self.link.kdm.as_ref().map(CadSession::kdm_state) else { return };
        for scope in [UndoScope::Person, UndoScope::Agent] {
            let above = if self.link.running == Some(scope) { running } else { 0 };
            for (stack, depth) in [(&mut self.undo, kdm.undo_depth(scope).checked_sub(above)), (&mut self.redo, Some(kdm.redo_depth(scope)))] {
                let mut left = depth;
                for e in stack.iter_mut().rev().filter(|e| e.scope == scope) {
                    left = left.and_then(|left| left.checked_sub(e.steps as usize));
                    if left.is_none() {
                        (e.steps, e.dropped) = (0, true);
                    }
                }
            }
        }
    }

    /// Lets the KDM state forget the steps the history can no longer take, and the history count
    /// none it holds no more.
    pub(crate) fn trim_kdm(&mut self) {
        self.drop_unheld();
        let sum = |v: &[crate::Snapshot]| v.iter().map(|e| e.steps as usize).sum::<usize>();
        let undo = sum(&self.undo).saturating_add(self.link.pending as usize).saturating_add(self.link.held as usize);
        let redo = sum(&self.redo);
        if let Some(kdm) = self.link.kdm.as_mut() {
            kdm.retain_steps(undo, redo);
        }
    }

    /// After undo or redo set the drawing to the step's own snapshot: steps the KDM state too and
    /// takes its view (with every collaborator's edit since) instead. `floor` is the drawing's
    /// next handle before, which the view never lowers. The step, already on the other stack,
    /// counts the KDM state steps the calls left there, and the steps below it whose KDM state steps
    /// went with it leave their stack ([`DocState::take_kdm_steps`]). `false` when the KDM state
    /// refused and was left: the drawing is the step's own snapshot then.
    pub(crate) fn step_kdm(&mut self, steps: u32, undo: bool, scope: UndoScope, floor: u64) -> bool {
        if steps > 0 && self.link.kdm.is_some() {
            let Some((made, beyond)) = self.take_kdm_steps(steps, undo, scope) else {
                self.detach_kdm();
                self.link.mark = self.pushed;
                return false;
            };
            let to = if undo { &mut self.redo } else { &mut self.undo };
            if let Some(e) = to.iter_mut().rev().find(|e| e.scope == scope) {
                e.steps = made;
            }
            self.take_below(undo, scope, beyond);
        }
        if let Some(kdm) = self.link.kdm.as_ref() {
            // The step's own snapshot (the caller set it) holds the current properties it had.
            self.doc = view_of(kdm, floor, &self.doc);
        }
        self.link.synced = self.doc.clone();
        self.link.mark = self.pushed;
        self.trim_kdm();
        true
    }

    /// Puts `from`'s current properties (the current layer, styles…: each person's own, never
    /// replicated, [`kdm_model::CURRENT_VARS`]) into the drawing, as part of its view: not an edit,
    /// so a clean drawing stays clean and nothing is written to the KDM state.
    pub(crate) fn take_current(&mut self, from: &Drawing) {
        let clean = Arc::ptr_eq(&self.doc, &self.saved);
        let synced = Arc::ptr_eq(&self.doc, &self.link.synced);
        kdm_model::carry_current(from, Arc::make_mut(&mut self.doc));
        if clean {
            self.saved = self.doc.clone();
        }
        if synced {
            self.link.synced = self.doc.clone();
        }
    }

    /// A step under the other scope's later ones: the KDM state undoes (or redoes) the step's
    /// `steps` transactions of `scope` and the drawing becomes its view, with the other scope's
    /// later edits and every collaborator's. `None`, changing nothing, when the KDM state does not
    /// hold them. Answers what [`DocState::take_kdm_steps`] does: the caller moves the step to the
    /// other stack counting the KDM state steps made there, takes the steps below that went with it
    /// ([`DocState::take_below`]), then trims ([`DocState::trim_kdm`]).
    pub(crate) fn replay_kdm(&mut self, steps: u32, undo: bool, scope: UndoScope) -> Option<(u32, usize)> {
        let floor = self.doc.handseed;
        let kdm = self.link.kdm.as_ref()?;
        let (available, can) = if undo { (kdm.steps().0, kdm.can_undo_in(scope)) } else { (kdm.steps().1, kdm.can_redo_in(scope)) };
        if steps == 0 || !can || usize::try_from(steps).unwrap_or(usize::MAX) > available {
            return None;
        }
        let Some(taken) = self.take_kdm_steps(steps, undo, scope) else {
            self.detach_kdm();
            self.link.mark = self.pushed;
            return None;
        };
        if let Some(kdm) = self.link.kdm.as_ref() {
            self.doc = view_of(kdm, floor, &self.doc);
        }
        self.link.synced = self.doc.clone();
        self.link.mark = self.pushed;
        Some(taken)
    }

    /// Undoes (or redoes) a history step's `steps` KDM state steps of `scope`. The KDM state passes
    /// over a step with nothing left to change (say a collaborator erased the entity it moved)
    /// and goes on to the one below in the same call (`UndoOutcome`): so the calls may take fewer
    /// of this step's KDM state steps back than they take off the stack, or reach below it into the
    /// scope's next history step. Answers the KDM state steps the calls made on the other stack and
    /// how many they took off beyond the step's own; `None` when the KDM state refused (the caller
    /// leaves it). A KDM state with nothing left to take stops the calls.
    fn take_kdm_steps(&mut self, steps: u32, undo: bool, scope: UndoScope) -> Option<(u32, usize)> {
        let kdm = self.link.kdm.as_mut()?;
        let want = steps as usize;
        let (mut consumed, mut made) = (0usize, 0u32);
        while consumed < want {
            match if undo { kdm.undo_in(scope) } else { kdm.redo_in(scope) } {
                Ok((outcome, _)) if outcome.steps() == 0 => break,
                Ok((outcome, _)) => {
                    consumed = consumed.saturating_add(outcome.steps());
                    made = made.saturating_add(u32::from(outcome.is_done()));
                }
                Err(_) => return None,
            }
        }
        Some((made, consumed.saturating_sub(want)))
    }

    /// Takes back in the KDM state what it was given of a running command ([`Link::pending`]), for a
    /// command that is refused: the drawing (now as others last left it) becomes its view, with all
    /// that others did. `floor` is the drawing's next handle before, which the view never lowers.
    /// Answers whether that was all of it: the KDM state keeps few steps of a scope, and of a
    /// command others worked beside more often than that the first are gone. `None` when there was
    /// nothing to take back, or the KDM state refused and was left.
    fn unwrite_running(&mut self, floor: u64) -> Option<bool> {
        if self.link.pending == 0 || self.link.kdm.is_none() {
            return None;
        }
        // Writing the command took the redo steps of its scope: the history is told before the
        // command's own come onto that stack.
        self.drop_unheld();
        let steps = std::mem::take(&mut self.link.pending);
        let scope = self.link.running.unwrap_or(UndoScope::Person);
        let Some((all, beyond)) = self.take_running_steps(steps, scope) else {
            self.detach_kdm();
            self.link.mark = self.pushed;
            return None;
        };
        self.take_below(true, scope, beyond);
        if let Some(kdm) = self.link.kdm.as_ref() {
            self.doc = view_of(kdm, floor, &self.doc);
        }
        self.link.synced = self.doc.clone();
        self.link.mark = self.pushed;
        self.trim_kdm();
        Some(all)
    }

    /// Undoes the newest `steps` KDM state steps of `scope`, a running command's. A call that finds
    /// nothing left to change in them (others erased what they drew) goes on to the history's step
    /// below ([`DocState::take_kdm_steps`]): that one is made again at once. Answers whether the KDM
    /// state had them all, and how many steps of the history's it dropped on the way, all with
    /// nothing left to change; `None` when it refused (the caller leaves it).
    fn take_running_steps(&mut self, steps: u32, scope: UndoScope) -> Option<(bool, usize)> {
        let kdm = self.link.kdm.as_mut()?;
        let want = steps as usize;
        let mut taken = 0usize;
        while taken < want {
            let (outcome, _) = kdm.undo_in(scope).ok()?;
            if outcome.steps() == 0 {
                break;
            }
            taken = taken.saturating_add(outcome.steps());
            if taken > want && outcome.is_done() {
                kdm.redo_in(scope).ok()?;
                taken -= 1;
            }
        }
        Some((taken >= want, taken.saturating_sub(want)))
    }

    /// The history steps of `scope` below an undone (or redone) one whose `beyond` KDM state steps
    /// its calls took with it: they leave their stack (a step keeps the KDM state steps left of it).
    pub(crate) fn take_below(&mut self, undo: bool, scope: UndoScope, mut beyond: usize) {
        let from = if undo { &mut self.undo } else { &mut self.redo };
        while beyond > 0 {
            let Some(i) = from.iter().rposition(|e| e.scope == scope && e.steps > 0) else { break };
            let below = from[i].steps as usize;
            if below <= beyond {
                from.remove(i);
                beyond -= below;
            } else {
                from[i].steps -= u32::try_from(beyond).unwrap_or(u32::MAX);
                beyond = 0;
            }
        }
    }

    /// After an import: the drawing follows the KDM state, the selections drop what vanished, the
    /// space follows a renamed layout (or goes back to Model), and an MSPACE viewport that is gone
    /// is left.
    pub(crate) fn follow_kdm(&mut self) {
        let Some(kdm) = self.link.kdm.as_ref() else { return };
        let before = self.doc.clone();
        self.doc = view_of(kdm, before.handseed, &before);
        self.link.synced = self.doc.clone();
        let doc = self.doc.clone();
        self.selection.retain(|h| doc.entity(*h).is_some());
        self.previous_selection.retain(|h| doc.entity(*h).is_some());
        self.follow_layout(&before);
        if let Some(h) = self.mspace
            && self.doc.space(&self.space).and_then(|s| s.get(h)).is_none()
        {
            self.mspace = None;
        }
        self.revision += 1;
    }
}

impl Session {
    /// [`DocState::take_current`] of the active drawing.
    pub fn carry_current(&mut self, from: &Drawing) -> Result<()> {
        self.state_mut()?.take_current(from);
        Ok(())
    }

    /// Reconcile an outside save onto a clean drawing while keeping both scoped histories.
    /// `threads` is the KDM state of a file that holds its comments (a `.kcad`): its threads are the
    /// file's as its drawing is, so they replace this drawing's, each on the entity or layout it is on.
    pub fn reconcile_reread(&mut self, baseline: &Drawing, fresh: &Drawing, threads: Option<&CadSession>) -> Result<()> {
        self.active_kdm(false)?;
        let beside = self.beside_running();
        let kdm = self.active_kdm(false)?;
        kdm.reread(baseline, fresh).map_err(kdm_error)?;
        if let Some(theirs) = threads {
            kdm.take_threads(theirs).map_err(kdm_error)?;
        }
        let state = self.state_mut()?;
        state.follow_kdm();
        state.others_came_in();
        state.saved = state.doc.clone();
        self.came_beside(beside.map(Beside::by_others));
        Ok(())
    }

    /// A top-level call: what it changed is written to the KDM states when it returns (nested
    /// calls, such as a command another command runs, are written with it).
    pub(crate) fn top<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.depth = self.depth.saturating_add(1);
        let r = f(self);
        self.depth = self.depth.saturating_sub(1);
        self.sync_kdm();
        r
    }

    /// Writes every drawing's changes to its KDM state (a running command's when it ends). The
    /// session's own calls do this when they return; a host that changes a drawing directly (a
    /// view, [`DocState::set_view`], inside a layout viewport) calls it after.
    pub fn sync_kdm(&mut self) {
        if self.depth != 0 {
            return;
        }
        let origin = self.origin();
        let (live, active) = (self.running.is_some(), self.active);
        for (i, st) in self.docs.iter_mut().enumerate() {
            let run = self.running.as_mut().filter(|_| live && i == active);
            let was = run.is_some().then(|| st.doc.clone());
            st.sync_kdm(&origin, false, run.is_some());
            // The first write of a drawing moves its next handle ([`DocState::fit_handseed`]): no edit of
            // the command that began meanwhile.
            if let (Some(run), Some(was)) = (run, was) {
                for seen in [&mut run.since, &mut run.before] {
                    if Arc::ptr_eq(seen, &was) {
                        *seen = st.doc.clone();
                    }
                }
            }
        }
    }

    /// Who the running (or next) command acts for: the origin of [`Session::execute_as`], or the
    /// local person.
    pub fn origin(&self) -> Origin {
        self.origin.clone().unwrap_or_else(local_person)
    }

    /// Sets who the following commands act for (`None`: the local person); answers the previous
    /// setting, to put back.
    pub fn set_origin(&mut self, origin: Option<Origin>) -> Option<Origin> {
        std::mem::replace(&mut self.origin, origin)
    }

    /// Before a command of the other history than the running interactive command's (an agent's
    /// command while the person is in the middle of LINE): writes the running command's edits so far
    /// to the KDM state as its origin's, and holds those KDM state steps away from the other
    /// command's step. Without this, the segments the person had drawn were written with the
    /// agent's command, as the agent's step: the person's Undo of the LINE left them, the agent's
    /// took them. Answers the drawing whose steps are held and where its history is, for
    /// [`Session::give_back_running_edits`].
    pub(crate) fn hold_running_edits(&mut self) -> Option<(u64, u64)> {
        let scope = UndoScope::of(self.origin().kind);
        let running = self.running.as_ref().filter(|run| UndoScope::of(run.origin.kind) != scope)?.origin.clone();
        let st = self.state_mut().ok()?;
        st.sync_kdm(&running, true, true);
        let pending = std::mem::take(&mut st.link.pending);
        st.link.held = st.link.held.saturating_add(pending);
        Some((st.uid, st.pushed))
    }

    /// After the command [`Session::hold_running_edits`] ran before: the held KDM state steps are
    /// the running command's again, for the step it pushes when it ends. The other command's own
    /// step has a snapshot with the running command's edits so far.
    pub(crate) fn give_back_running_edits(&mut self, held: Option<(u64, u64)>) {
        let Some((uid, pushed)) = held else { return };
        if let Some(st) = self.docs.iter_mut().find(|d| d.uid == uid) {
            let made = st.pushed_since(pushed);
            crate::behind(st.undo.get_mut(made).unwrap_or_default());
            let held = std::mem::take(&mut st.link.held);
            st.link.pending = st.link.pending.saturating_add(held);
        }
    }

    /// The drawing of the running command, before a call that may change it beside that command: for
    /// [`Session::part_running`] and [`Session::came_beside`]. `None` when no command is running (one
    /// that runs another itself is not, while it does).
    pub(crate) fn beside_running(&self) -> Option<Beside> {
        let run = self.running.as_ref()?;
        let st = self.state().ok()?;
        let own = UndoScope::of(run.origin.kind) == UndoScope::of(self.origin().kind);
        Some(Beside { uid: st.uid, doc: st.doc.clone(), since: run.since.clone(), pushed: st.pushed, own })
    }

    /// After a command of the running one's own history made its step beside it: what the running
    /// command drew until then becomes a step of its own, below that one. So each step takes back
    /// what it names, the KDM state's steps of the running command stay the newest of their scope,
    /// and a refusal takes back only what the command draws from here on.
    pub(crate) fn part_running(&mut self, beside: Option<&Beside>) {
        let Some(beside) = beside.filter(|beside| beside.own) else { return };
        let Some(run) = self.running.as_mut().filter(|run| Arc::ptr_eq(&run.since, &beside.since)) else { return };
        let Some(scope) = UndoScope::of(run.origin.kind) else { return };
        let Some(st) = self.docs.iter_mut().find(|d| d.uid == beside.uid && d.pushed != beside.pushed) else { return };
        if !run.edited && Arc::ptr_eq(&beside.since, &beside.doc) {
            return;
        }
        let resets = st.link.resets;
        st.record_running(&run.origin, &beside.doc);
        let steps = std::mem::take(&mut st.link.pending);
        let (behind, dropped) = (st.others != run.others, st.link.resets != resets);
        let label = crate::label_of(&run.id).to_owned();
        let part = crate::Snapshot::new(label, run.before.clone(), run.selection_before.clone(), steps, scope);
        st.insert_undo(beside.pushed, crate::Snapshot { behind, dropped, ..part });
        if dropped {
            // The KDM state refused and was left with both steps: the next one starts from the
            // drawing now.
            st.link.mark = st.pushed;
        }
        run.parted = true;
    }

    /// After the call [`Session::beside_running`] was asked before: what it changed is not the
    /// running command's, which tells its own edits from here on ([`Running::since`]).
    ///
    /// A command of the same history left the running one's edits so far in a step of their own
    /// ([`Session::part_running`]); one that makes no step (a view inside a layout viewport) is part
    /// of the running command.
    pub(crate) fn came_beside(&mut self, beside: Option<Beside>) {
        let Some(beside) = beside else { return };
        // Not a command started since.
        let Some(run) = self.running.as_mut().filter(|run| Arc::ptr_eq(&run.since, &beside.since)) else { return };
        let Some(st) = self.docs.iter_mut().find(|d| d.uid == beside.uid) else { return };
        if Arc::ptr_eq(&beside.doc, &st.doc) || (beside.own && beside.pushed == st.pushed) {
            return;
        }
        st.others = st.others.saturating_add(1);
        if beside.own {
            (run.before, run.selection_before, run.others) = (st.doc.clone(), st.selection.clone(), st.others);
        }
        run.edited = !beside.own && (run.edited || !Arc::ptr_eq(&beside.since, &beside.doc));
        run.since = st.doc.clone();
    }

    /// Takes back what the running command `run` changed, and nothing else: the drawing is as it was
    /// before the command (or before its last part, [`Session::part_running`]), with what others did
    /// to it since. Its edits before theirs are in the KDM state, which undoes them. A drawing
    /// without one (it holds a number or a handle twice that no KDM state takes) keeps those, and
    /// one whose KDM state has not all of them any more keeps the first: `run.edited` says so, and
    /// the command has a step for them.
    pub(crate) fn take_back(&mut self, run: &mut Running) {
        let Ok(st) = self.state_mut() else { return };
        let floor = st.doc.handseed;
        let clean = Arc::ptr_eq(&run.since, &st.saved) && !run.edited;
        st.doc = run.since.clone();
        let all = st.unwrite_running(floor);
        run.lost = all == Some(false);
        run.edited = run.lost || (run.edited && all.is_none());
        if clean && all == Some(true) {
            st.saved = st.doc.clone();
        }
        run.since = st.doc.clone();
        st.selection = run.selection_before.iter().copied().filter(|h| st.doc.entity(*h).is_some()).collect();
        st.revision += 1;
    }

    /// Refuses what the running command `run` changed since others last changed the drawing, when
    /// `check` finds a reason: its edits are taken back ([`Session::take_back`]). The answer says
    /// what of them stays.
    pub(crate) fn refuse_running(&mut self, run: &mut Running, check: fn(&Arc<Drawing>, &Arc<Drawing>) -> Option<String>) -> Result<()> {
        let Ok(st) = self.state() else { return Ok(()) };
        let Some(why) = check(&run.since, &st.doc) else { return Ok(()) };
        self.take_back(run);
        let left = match (run.edited, run.parted) {
            (true, _) => "What it drew first could not be taken back and stays",
            (false, true) => "What it drew before the change made beside it stays, as a step of its own that Undo takes back",
            (false, false) => "Nothing was changed",
        };
        Err(EngineError::BadParams { cmd: run.id.clone(), msg: format!("{why}. {left}") })
    }

    /// [`Session::execute`] as `origin`. A person or agent gets their own undo step.
    /// System and import edits stay in the drawing through Undo and Redo.
    pub fn execute_as(&mut self, id: &str, params: &serde_json::Value, origin: &Origin) -> Result<serde_json::Value> {
        let previous = self.set_origin(Some(origin.clone()));
        let r = self.execute(id, params);
        self.set_origin(previous);
        r
    }

    /// The active drawing's KDM state, if it has made one (never makes one).
    pub fn kdm(&self) -> Option<&CadSession> {
        self.state().ok()?.kdm()
    }

    /// The KDM state that has the active drawing's comment threads: its own, or the one it left
    /// until it has made the next.
    pub fn threads_kdm(&self) -> Option<&CadSession> {
        let link = &self.state().ok()?.link;
        link.kdm.as_ref().or(link.left.as_ref())
    }

    /// How many times the active drawing left its KDM state. Hosts watch this: the next edit's
    /// fresh KDM state is a new KDM document collaborators must join from its snapshot.
    pub fn kdm_resets(&self) -> u64 {
        self.state().map_or(0, DocState::kdm_resets)
    }

    /// The active drawing's KDM identity, `None` before it has made a KDM state.
    pub fn doc_id(&self) -> Option<String> {
        Some(self.kdm()?.doc_id().to_string())
    }

    fn active_kdm(&mut self, force: bool) -> Result<&mut CadSession> {
        let origin = self.origin();
        let live = self.running.is_some();
        let unchanged = self.running.as_ref().zip(self.state().ok()).is_some_and(|(run, st)| Arc::ptr_eq(&run.since, &st.doc));
        self.state_mut()?.ensure_kdm(&origin, force, live);
        // Making the KDM state may move the drawing's next handle into its range
        // ([`DocState::fit_handseed`]): no edit of the running command's.
        if unchanged && let (Some(run), Some(st)) = (self.running.as_mut(), self.docs.get(self.active)) {
            run.since = st.doc.clone();
        }
        self.state_mut()?.link.kdm.as_mut().ok_or_else(no_kdm_state)
    }

    /// Writes the active drawing's comment threads (`kdm_model::comments`) as one transaction of
    /// `principal` that is no undo step: comments are not part of undo, so Undo and Redo, the
    /// engine's history and the KDM state's, take back drawing changes only. The drawing is
    /// unchanged; its KDM state is made first when it has none.
    pub fn write_comments<R>(
        &mut self,
        principal: &str,
        f: impl FnOnce(&kdm_model::CadModel, &mut kdm_model::kition_kit::kdm::Tx<'_>) -> std::result::Result<R, String>,
    ) -> std::result::Result<R, String> {
        let kdm = self.active_kdm(false).map_err(|error| error.to_string())?;
        let written = kdm.write_comments(principal, f)?;
        // A host that took the bytes of the drawing before this write sees that they are not all of
        // it any more (`mark_saved` counts for the revision it saved).
        if let Ok(st) = self.state_mut() {
            st.revision += 1;
        }
        Ok(written)
    }

    /// The active drawing's comment threads as they are now, to tell whether another's changes
    /// touched them: comments are beside the drawing, so [`DocState::is_dirty`] says nothing of them.
    pub fn threads(&self) -> Vec<CommentThread> {
        self.threads_kdm().and_then(|kdm| comment::threads(kdm.kdm_state()).ok()).unwrap_or_default()
    }

    /// Brings the active drawing's comment threads in line with the comments part the host stored
    /// (`reconcileComments`, [`CadSession::reconcile_comments`]). A drawing without a KDM state
    /// has no threads, so a part without threads changes nothing and makes none.
    pub fn reconcile_comments(&mut self, part: &kdm_model::kition_kit::kdm::comments_part::KitionComments) -> std::result::Result<Damage, String> {
        if part.threads.is_empty() && self.kdm().is_none() {
            return Ok(Damage::None);
        }
        let kdm = self.active_kdm(false).map_err(|error| error.to_string())?;
        kdm.reconcile_comments(part).map_err(|error| error.to_string())
    }

    /// The active drawing's KDM state version.
    pub fn version(&mut self) -> Result<Version> {
        Ok(self.active_kdm(false)?.version())
    }

    /// The active drawing's KDM state as a snapshot, for a peer ([`Session::open_snapshot`]).
    pub fn snapshot(&mut self) -> Result<Vec<u8>> {
        self.active_kdm(false)?.snapshot().map_err(kdm_error)
    }

    /// SHA-256 of the active drawing's replicated state: equal on KDM states that converged.
    pub fn state_hash(&mut self) -> Result<String> {
        self.active_kdm(false)?.state_hash().map_err(kdm_error)
    }

    /// Include the edits already made at the current prompt in an isolated command preview.
    pub fn preview_state(&mut self) -> Result<serde_json::Value> {
        self.active_kdm(true)?.kdm_state().state_json().map_err(kdm_error)
    }

    /// The active drawing's changes since `since` (`Version::empty()` for all of them).
    pub fn export_changes(&mut self, since: &Version) -> Result<Vec<u8>> {
        self.active_kdm(false)?.export_changes(since).map_err(kdm_error)
    }

    /// Imports a collaborator's (or stored) changes into the active drawing's KDM state. Local
    /// edits not written yet, a running command's so far included, are written first. The drawing
    /// and its selection follow the KDM state; one whose view could not be read from it leaves it
    /// (a reset) rather than diff against it later.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        self.active_kdm(true)?;
        let beside = self.beside_running();
        let kdm = self.active_kdm(true)?;
        let before = kdm.version();
        let result = kdm.import_changes(bytes);
        let changed = kdm.version() != before;
        let follow = !matches!(&result, Ok(Damage::None)) && (result.is_ok() || (changed && kdm.view_loaded()));
        let st = self.state_mut()?;
        if follow {
            st.follow_kdm();
            st.others_came_in();
        } else if changed && result.is_err() {
            st.detach_kdm();
        }
        st.trim_kdm();
        self.came_beside(beside.map(Beside::by_others));
        result.map_err(kdm_error)
    }

    /// Takes a draft's changes (made on a KDM state forked from this one, `mergeChanges`) into the
    /// active drawing as one undo step of the scope the KDM state put it in: the person's who
    /// accepts it, whoever made the draft (KitModel M12a, data model D9), so the person's Undo
    /// takes the whole draft back while an agent's does not. Local edits not written yet are
    /// written first, and the drawing and its selection follow the KDM state. Answers that scope
    /// and the damage. A refused merge changes nothing, and so does a merge the drawing's repair
    /// takes back entirely: the KDM state records no step and answers no scope, and the history
    /// gets no entry, so the person's next Undo is their own last step.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.take_in("Merge Draft", |kdm| kdm.merge_changes(bytes, origin))
    }

    /// Writes the state a snapshot holds (a checkpoint of this drawing, `kdm_state/restore`) over the
    /// active drawing by object id, as one undo step of `origin`'s scope (the KDM state writes it as
    /// a transaction of `origin`), taken in as a merged draft is ([`Session::merge_changes`]).
    /// Nothing changes when the states are equal, nor when the repair takes back all the restore
    /// wrote: no step, no history entry.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage> {
        self.take_in("Restore Version", |kdm| kdm.restore_state(snapshot, origin)).map(|(_, damage)| damage)
    }

    /// One transaction `write` makes on the active drawing's KDM state, taken into the drawing as a
    /// command's step of the scope the KDM state put it in: the drawing follows the KDM state (as
    /// after an import), and the history gets the step, its KDM state undo steps the transaction's,
    /// when it is one.
    ///
    /// A running command ends first, as starting another command ends it (what it drew stays, as
    /// its own step): the KDM state's history would otherwise hold the command's steps on both sides
    /// of this one, and the command's Undo would take this one back with it.
    fn take_in(
        &mut self,
        label: &str,
        write: impl FnOnce(&mut CadSession) -> (u32, kdm_model::kition_kit::session::Result<(Option<UndoScope>, Damage)>),
    ) -> Result<(Option<UndoScope>, Damage)> {
        self.end_command();
        let kdm = self.active_kdm(true)?;
        let before_version = kdm.version();
        let (steps, result) = write(kdm);
        let changed = kdm.version() != before_version;
        let follow = changed && (result.is_ok() || kdm.view_loaded());
        let st = self.state_mut()?;
        let (before, selection) = (st.doc.clone(), st.selection.clone());
        if follow {
            st.follow_kdm();
        } else if changed {
            st.detach_kdm();
        }
        if follow
            && steps > 0
            && let Some(scope) = result.as_ref().ok().and_then(|(scope, _)| *scope)
        {
            st.push_undo(crate::Snapshot::new(label.to_owned(), before, selection, steps, scope));
            // The step is written already: the bridge has nothing of it left to record.
            st.link.mark = st.pushed;
        } else if follow {
            st.others_came_in();
        }
        st.trim_kdm();
        result.map_err(kdm_error)
    }

    /// Opens another KDM state's snapshot as a new drawing, a KDM state of the same KDM document
    /// under a fresh actor, and makes it active: clean, with an empty history.
    pub fn open_snapshot(&mut self, bytes: &[u8]) -> Result<usize> {
        let kdm = CadSession::open_snapshot(bytes).map_err(kdm_error)?;
        self.untitled_counter += 1;
        let title = format!("Drawing{}", self.untitled_counter);
        let index = self.open_drawing(kdm.drawing().clone(), &title, None);
        let st = self.state_mut()?;
        st.link.kdm = Some(kdm);
        st.link.synced = st.doc.clone();
        st.fit_handseed();
        Ok(index)
    }

    /// [`Session::open_snapshot`] for a host that keeps a drawing's KDM state beside its saved file.
    /// The file is what the person saved: when `file` is not empty and the KDM state does not hold
    /// its content (id-blind, as DXF keeps it: [`CadSession::holds_file`]), the file wins, recorded onto the KDM state as one `import`
    /// transaction (not an undo step) under the KDM state's own identity, so collaborators get it as
    /// ordinary changes. The drawing opens clean either way.
    ///
    /// A `.kcad` file holds its comments, and the file wins: its comment threads replace the
    /// KDM state's ([`Session::open_with_kdm_state_keeping`] with `file_unchanged` false).
    pub fn open_with_kdm_state(&mut self, file: &[u8], snapshot: &[u8]) -> Result<usize> {
        self.open_with_kdm_state_keeping(file, snapshot, false)
    }

    /// [`Session::open_with_kdm_state`] told whether the file is unchanged since the KDM state was
    /// stored (the frame's `fileUnchanged`: the file's stamp is the stored KDM state's). When it is,
    /// the KDM state's comments stay, a commenter's among them (they live in the KDM state alone: a
    /// read-only document's file is never written). When it is not, a `.kcad` file's comment
    /// threads replace the KDM state's (the file, changed elsewhere, wins). A DXF has no place for
    /// comments: the KDM state's always stay.
    pub fn open_with_kdm_state_keeping(&mut self, file: &[u8], snapshot: &[u8], file_unchanged: bool) -> Result<usize> {
        // A `.kcad` file is a KDM state's content: opened once, for its drawing and its comments.
        let native = if kdm_model::file::is_file(file) {
            let opened = kdm_model::file::open_file(file).map_err(kdm_error)?;
            Some(CadSession::open_snapshot(&opened.content).map_err(kdm_error)?)
        } else {
            None
        };
        let (mut unread, mut not_kept) = (Vec::new(), Vec::new());
        let loaded = match &native {
            Some(theirs) => Some(theirs.drawing().clone()),
            None if file.is_empty() => None,
            None => {
                let read = kdm_model::decode_foreign("", file).map_err(kdm_error)?;
                (unread, not_kept) = (read.unread, read.not_kept);
                Some(read.drawing)
            }
        };
        let index = self.open_snapshot(snapshot)?;
        let st = self.state_mut()?;
        (st.unread, st.not_kept) = (unread, not_kept);
        if let Some(mut drawing) = loaded {
            let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
            if kdm.holds_file(&drawing).map_err(kdm_error)? {
                // The KDM state holds the file's content; the current properties are the file's.
                let mut view = (*st.doc).clone();
                kdm_model::carry_current(&drawing, &mut view);
                st.doc = Arc::new(view);
                st.saved = st.doc.clone();
                st.link.synced = st.doc.clone();
            } else {
                drawing.handseed = kdm.next_handle(&drawing).max(st.doc.handseed);
                kdm.record(&Origin::system("import"), &drawing).map_err(kdm_error)?;
                st.doc = Arc::new(drawing);
                st.saved = st.doc.clone();
                st.link.synced = st.doc.clone();
                st.selection = Vec::new();
                let ext = st.doc.extents(&Space::Model);
                if !ext.is_empty() {
                    st.set_view_quiet(View { center: ext.center(), height: (ext.height().max(ext.width()) * 1.1).max(1e-6) });
                }
            }
        }
        // After the drawing: a thread is on an entity the file brings.
        if let Some(theirs) = native.as_ref().filter(|_| !file_unchanged) {
            let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
            if kdm.doc_id() == theirs.doc_id() {
                kdm.take_threads(theirs).map_err(kdm_error)?;
            }
        }
        Ok(index)
    }
}
