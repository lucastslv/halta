//! Document state management: TuringMachine ownership, Undo/Redo history with
//! drag coalescing, automatic static analysis & validation, and `.jff` persistence.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, EventEmitter};
use reflap::jff::{JffError, parse_file, write_file};
use reflap::turing::{
    AnalysisReport, SimulationConfig, TuringMachine, ValidationError, analyze_machine,
    validate_machine,
};

use crate::canvas::geometry::auto_layout_missing_positions;

const MAX_UNDO_HISTORY: usize = 100;

/// Events emitted by [`DocumentStore`] whenever the machine or configuration changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentEvent {
    /// Machine topology, metadata, or file changed.
    MachineChanged,
    /// Only simulation configuration changed (analysis/validation updated).
    ConfigChanged,
    /// A new machine was loaded or created (triggers viewport fit and simulator reset).
    DocumentReplaced,
}

/// Pure testable document model holding the machine, undo/redo stacks, and analysis state.
#[derive(Debug, Clone)]
pub struct DocumentModel {
    pub machine: TuringMachine,
    pub file_path: Option<PathBuf>,
    pub dirty: bool,
    pub sim_config: SimulationConfig,
    pub analysis: AnalysisReport,
    pub validation: Result<(), ValidationError>,
    pub version: u64,
    undo_stack: Vec<TuringMachine>,
    redo_stack: Vec<TuringMachine>,
    pending_drag_snapshot: Option<TuringMachine>,
}

impl DocumentModel {
    /// Creates a new empty machine with `tape_count` tapes and one initial state `q0`.
    pub fn new_empty(tape_count: usize) -> Self {
        let mut machine =
            TuringMachine::new(tape_count.max(1)).expect("tape_count clamped to >= 1");
        let q0 = machine.create_state_at(160.0, 200.0);
        let _ = machine.set_initial_state(q0);
        Self::from_machine(machine, None)
    }

    /// Creates a document model from an existing [`TuringMachine`], applying deterministic
    /// circular layout to any states missing coordinates.
    pub fn from_machine(mut machine: TuringMachine, file_path: Option<PathBuf>) -> Self {
        auto_layout_missing_positions(&mut machine);
        let sim_config = SimulationConfig::default();
        let analysis = analyze_machine(&machine, sim_config.negation_else_priority);
        let validation = validate_machine(&machine, &sim_config, None);
        Self {
            machine,
            file_path,
            dirty: false,
            sim_config,
            analysis,
            validation,
            version: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_drag_snapshot: None,
        }
    }

    /// Loads a `.jff` machine from disk.
    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, JffError> {
        let path = path.as_ref().to_path_buf();
        let machine = parse_file(&path)?;
        Ok(Self::from_machine(machine, Some(path)))
    }

    /// Saves the current machine to `path` and updates `file_path` and `dirty`.
    pub fn save_to_file(&mut self, path: impl AsRef<Path>) -> Result<(), JffError> {
        let path = path.as_ref().to_path_buf();
        write_file(&self.machine, &path)?;
        self.file_path = Some(path);
        self.dirty = false;
        Ok(())
    }

    /// Returns a user-friendly display name for the current document.
    pub fn display_name(&self) -> String {
        let base = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Sem título.jff");
        if self.dirty {
            format!("{base}*")
        } else {
            base.to_string()
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Applies an atomic mutation, recording the previous state on `undo_stack`.
    pub fn mutate<R>(&mut self, f: impl FnOnce(&mut TuringMachine) -> R) -> R {
        let snapshot = self.machine.clone();
        let result = f(&mut self.machine);
        if self.machine != snapshot {
            self.push_undo(snapshot);
            self.redo_stack.clear();
            self.dirty = true;
            self.version += 1;
            self.recompute_derived();
        }
        result
    }

    /// Begins a continuous drag gesture (e.g., dragging a state or control point)
    /// without pushing intermediate frames onto the undo stack.
    pub fn begin_drag_snapshot(&mut self) {
        if self.pending_drag_snapshot.is_none() {
            self.pending_drag_snapshot = Some(self.machine.clone());
        }
    }

    /// Mutates layout coordinates during a drag without touching the undo stack yet.
    pub fn mutate_during_drag(&mut self, f: impl FnOnce(&mut TuringMachine)) {
        f(&mut self.machine);
        self.dirty = true;
    }

    /// Finalizes a drag gesture, pushing a single undo entry if the machine changed.
    pub fn commit_drag_snapshot(&mut self) -> bool {
        if let Some(snapshot) = self.pending_drag_snapshot.take()
            && self.machine != snapshot {
                self.push_undo(snapshot);
                self.redo_stack.clear();
                self.dirty = true;
                self.version += 1;
                return true;
            }
        false
    }

    /// Undoes the last recorded machine mutation.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.machine, prev);
        self.redo_stack.push(current);
        self.dirty = true;
        self.version += 1;
        self.recompute_derived();
        true
    }

    /// Redoes the last undone machine mutation.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.machine, next);
        self.undo_stack.push(current);
        self.dirty = true;
        self.version += 1;
        self.recompute_derived();
        true
    }

    /// Updates simulation configuration and recomputes static analysis & validation.
    pub fn update_sim_config(&mut self, f: impl FnOnce(&mut SimulationConfig)) {
        f(&mut self.sim_config);
        self.recompute_derived();
    }

    fn push_undo(&mut self, snapshot: TuringMachine) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
    }

    fn recompute_derived(&mut self) {
        self.analysis = analyze_machine(&self.machine, self.sim_config.negation_else_priority);
        self.validation = validate_machine(&self.machine, &self.sim_config, None);
    }
}

/// GPUI reactive entity wrapping [`DocumentModel`].
pub struct DocumentStore {
    pub model: DocumentModel,
    pub show_analysis_overlays: bool,
}

impl EventEmitter<DocumentEvent> for DocumentStore {}

impl DocumentStore {
    pub fn new(initial: DocumentModel) -> Self {
        Self {
            model: initial,
            show_analysis_overlays: true,
        }
    }

    pub fn replace_document(&mut self, next: DocumentModel, cx: &mut Context<Self>) {
        self.model = next;
        cx.emit(DocumentEvent::DocumentReplaced);
        cx.notify();
    }

    pub fn mutate<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut TuringMachine) -> R,
    ) -> R {
        let before_version = self.model.version;
        let out = self.model.mutate(f);
        if self.model.version != before_version {
            cx.emit(DocumentEvent::MachineChanged);
            cx.notify();
        }
        out
    }

    pub fn begin_drag(&mut self) {
        self.model.begin_drag_snapshot();
    }

    pub fn drag_mutate(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TuringMachine)) {
        self.model.mutate_during_drag(f);
        cx.notify();
    }

    pub fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.model.commit_drag_snapshot() {
            cx.emit(DocumentEvent::MachineChanged);
            cx.notify();
        }
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.model.undo() {
            cx.emit(DocumentEvent::MachineChanged);
            cx.notify();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.model.redo() {
            cx.emit(DocumentEvent::MachineChanged);
            cx.notify();
            true
        } else {
            false
        }
    }

    pub fn update_sim_config(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut SimulationConfig),
    ) {
        self.model.update_sim_config(f);
        cx.emit(DocumentEvent::ConfigChanged);
        cx.notify();
    }

    pub fn toggle_analysis_overlays(&mut self, cx: &mut Context<Self>) {
        self.show_analysis_overlays = !self.show_analysis_overlays;
        cx.notify();
    }

    pub fn save_to_file(
        &mut self,
        path: impl AsRef<Path>,
        cx: &mut Context<Self>,
    ) -> Result<(), JffError> {
        self.model.save_to_file(path)?;
        cx.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_drag_coalescing_work_correctly() {
        let mut doc = DocumentModel::new_empty(1);
        assert_eq!(doc.machine.state_count(), 1);
        assert!(!doc.can_undo());
        assert!(!doc.dirty);

        // Atomic mutation creates one undo entry.
        let q1 = doc.mutate(|m| m.create_state_at(300.0, 200.0));
        assert_eq!(doc.machine.state_count(), 2);
        assert!(doc.can_undo());
        assert!(doc.dirty);
        assert_eq!(doc.analysis.unreachable_states, vec![q1]);

        // Continuous drag coalesces into a single undo entry.
        doc.begin_drag_snapshot();
        doc.mutate_during_drag(|m| {
            m.state_mut(q1).unwrap().position = Some((310.0, 205.0));
        });
        doc.mutate_during_drag(|m| {
            m.state_mut(q1).unwrap().position = Some((350.0, 220.0));
        });
        assert!(doc.commit_drag_snapshot());
        assert_eq!(doc.machine.state(q1).unwrap().position, Some((350.0, 220.0)));

        // First undo reverts the entire drag back to (300, 200).
        assert!(doc.undo());
        assert_eq!(doc.machine.state(q1).unwrap().position, Some((300.0, 200.0)));
        assert!(doc.can_redo());

        // Second undo removes q1.
        assert!(doc.undo());
        assert_eq!(doc.machine.state_count(), 1);
        assert!(!doc.can_undo());

        // Redo restores q1 and then the dragged position.
        assert!(doc.redo());
        assert_eq!(doc.machine.state_count(), 2);
        assert!(doc.redo());
        assert_eq!(doc.machine.state(q1).unwrap().position, Some((350.0, 220.0)));
    }
}
