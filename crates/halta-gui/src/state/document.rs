//! Document state management: TuringMachine ownership, project metadata & format,
//! Undo/Redo history with drag coalescing, automatic static analysis & validation,
//! and `.halta` / `.jff` persistence.

use std::path::{Path, PathBuf};

use halta::jff::{JffError, parse_str, to_xml_string, write_file};
use halta::project::{
    CanvasView, HaltaProject, ProjectError, ProjectFormat, ProjectMeta, TestCase, load_file,
    load_str, save_file, to_string,
};
use halta::turing::{
    AnalysisReport, SimulationConfig, TuringMachine, ValidationError, analyze_machine,
    validate_machine,
};

use crate::canvas::geometry::auto_layout_missing_positions;

const MAX_UNDO_HISTORY: usize = 100;

/// Pure testable document model holding the machine, project metadata, undo/redo stacks, and analysis state.
#[derive(Debug, Clone)]
pub struct DocumentModel {
    pub machine: TuringMachine,
    pub format: ProjectFormat,
    pub meta: ProjectMeta,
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
    /// Creates a new empty machine with `tape_count` tapes and one initial state `q0`,
    /// defaulting to the native `.halta` project format.
    pub fn new_empty(tape_count: usize) -> Self {
        let mut machine =
            TuringMachine::new(tape_count.max(1)).expect("tape_count clamped to >= 1");
        let q0 = machine.create_state_at(160.0, 200.0);
        let _ = machine.set_initial_state(q0);
        Self::from_machine(machine, None)
    }

    /// Creates a document model from an existing [`TuringMachine`], applying deterministic
    /// circular layout to any states missing coordinates.
    pub fn from_machine(machine: TuringMachine, file_path: Option<PathBuf>) -> Self {
        let format = file_path
            .as_deref()
            .and_then(ProjectFormat::from_path)
            .unwrap_or(ProjectFormat::Halta);
        let (doc, _, _) = Self::from_project(HaltaProject::from_machine(machine), format, file_path);
        doc
    }

    /// Creates a document model from a loaded [`HaltaProject`], returning its embedded
    /// test cases and optional saved canvas view alongside the model.
    pub fn from_project(
        mut project: HaltaProject,
        format: ProjectFormat,
        file_path: Option<PathBuf>,
    ) -> (Self, Vec<TestCase>, Option<CanvasView>) {
        auto_layout_missing_positions(&mut project.machine);
        let analysis = analyze_machine(&project.machine, project.simulation.negation_else_priority);
        let validation = validate_machine(&project.machine, &project.simulation, None);
        let model = Self {
            machine: project.machine,
            format,
            meta: project.meta,
            file_path,
            dirty: false,
            sim_config: project.simulation,
            analysis,
            validation,
            version: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_drag_snapshot: None,
        };
        (model, project.tests, project.view)
    }

    /// Loads a `.halta` or `.jff` project from disk, auto-detecting its format.
    pub fn load_file_project(
        path: impl AsRef<Path>,
    ) -> Result<(Self, Vec<TestCase>, Option<CanvasView>), ProjectError> {
        let path = path.as_ref().to_path_buf();
        let (project, format) = load_file(&path)?;
        Ok(Self::from_project(project, format, Some(path)))
    }

    /// Loads a `.halta` or `.jff` machine from disk (discarding extra project sections).
    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let (doc, _, _) = Self::load_file_project(path)?;
        Ok(doc)
    }

    /// Loads a `.halta` or `.jff` project from an in-memory string, auto-detecting its format.
    pub fn from_content_str(
        content: &str,
        file_path: Option<PathBuf>,
    ) -> Result<(Self, Vec<TestCase>, Option<CanvasView>), ProjectError> {
        let (project, format) = load_str(content, file_path.as_deref())?;
        Ok(Self::from_project(project, format, file_path))
    }

    /// Loads a `.jff` machine from an in-memory XML string.
    pub fn from_xml_str(xml: &str, file_path: Option<PathBuf>) -> Result<Self, JffError> {
        let machine = parse_str(xml)?;
        let (doc, _, _) = Self::from_project(
            HaltaProject::from_machine(machine),
            ProjectFormat::Jff,
            file_path,
        );
        Ok(doc)
    }

    /// Builds a complete [`HaltaProject`] snapshot from this document, test suite, and canvas view.
    pub fn to_project(&self, tests: Vec<TestCase>, view: Option<CanvasView>) -> HaltaProject {
        HaltaProject {
            meta: self.meta.clone(),
            machine: self.machine.clone(),
            simulation: self.sim_config.clone(),
            tests,
            view,
        }
    }

    /// Serializes this document in `format` (`.halta` JSON or `.jff` XML).
    pub fn to_serialized_string(
        &self,
        format: ProjectFormat,
        tests: Vec<TestCase>,
        view: Option<CanvasView>,
    ) -> Result<String, ProjectError> {
        let project = self.to_project(tests, view);
        to_string(&project, format)
    }

    /// Serializes the current machine to `.jff` XML.
    pub fn to_xml_string(&self) -> Result<String, JffError> {
        to_xml_string(&self.machine)
    }

    /// Saves the current project to `path` in `format` and updates `file_path`, `format`, and `dirty`.
    pub fn save_project_to_file(
        &mut self,
        path: impl AsRef<Path>,
        format: ProjectFormat,
        tests: Vec<TestCase>,
        view: Option<CanvasView>,
    ) -> Result<(), ProjectError> {
        let path = path.as_ref().to_path_buf();
        let project = self.to_project(tests, view);
        save_file(&project, &path, format)?;
        self.file_path = Some(path);
        self.format = format;
        self.dirty = false;
        Ok(())
    }

    /// Saves the current machine to `path` as `.jff` XML and updates `file_path` and `dirty`.
    pub fn save_to_file(&mut self, path: impl AsRef<Path>) -> Result<(), JffError> {
        let path = path.as_ref().to_path_buf();
        write_file(&self.machine, &path)?;
        self.file_path = Some(path);
        self.format = ProjectFormat::Jff;
        self.dirty = false;
        Ok(())
    }

    /// Marks the document as saved (used after async `FileHandle::write`).
    pub fn mark_saved(&mut self, file_path: Option<PathBuf>) {
        if let Some(path) = file_path {
            self.file_path = Some(path);
        }
        self.dirty = false;
    }

    /// Marks the document as saved with an explicit format (used after Save As).
    pub fn mark_saved_as(&mut self, file_path: Option<PathBuf>, format: ProjectFormat) {
        if let Some(path) = file_path {
            self.file_path = Some(path);
        }
        self.format = format;
        self.dirty = false;
    }

    /// Returns a user-friendly display name for the current document.
    pub fn display_name(&self) -> String {
        let fallback = match self.format {
            ProjectFormat::Halta => "Sem título.halta",
            ProjectFormat::Jff => "Sem título.jff",
        };
        let base = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(fallback);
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
            && self.machine != snapshot
        {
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
        let prev = self.sim_config.clone();
        f(&mut self.sim_config);
        if self.sim_config != prev && self.format == ProjectFormat::Halta {
            self.dirty = true;
        }
        self.recompute_derived();
    }

    /// Updates project metadata (`title`, `description`, `author`).
    pub fn update_meta(&mut self, f: impl FnOnce(&mut ProjectMeta)) {
        let prev = self.meta.clone();
        f(&mut self.meta);
        if self.meta != prev {
            self.dirty = true;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_drag_coalescing_work_correctly() {
        let mut doc = DocumentModel::new_empty(1);
        assert_eq!(doc.format, ProjectFormat::Halta);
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
