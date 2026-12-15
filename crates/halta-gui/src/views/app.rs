//! Main Halta shell (`HaltaState` + `view` + `poll` + `on_key`):
//! traditional desktop Menu/Title Bar, compact beveled icon toolbar, interactive
//! vector graph canvas inside a sunken frame, collapsible simulator & batch docks,
//! cross-platform Open/Save/Drop `.jff`, classic desktop modals, and recessed status bar.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use halta::project::{CanvasView, JffExportWarning, ProjectFormat, TestCase};
use halta::turing::{BatchEntry, run_batch};
use rune::{
    Anim, ChromeInsets, Cursor, Drag, El, FileDialogOptions, FileHandle, Key, KeyEvent,
    Phase, Shadow, SurfaceFit, Tx, WakeKey, Waker, col, el, icon, row, text,
};

use crate::canvas::view::{CanvasState, EditorTool, Selection, graph_canvas_view};
use crate::icons;
use crate::state::batch::BatchState;
use crate::state::document::DocumentModel;
use crate::state::preferences::{
    MAX_ZOOM_SENSITIVITY_PCT, MIN_ZOOM_SENSITIVITY_PCT, Preferences,
};
use crate::state::simulation::SimulationState;
use crate::theme;
use crate::views::batch_dock::batch_dock_view;
use crate::views::inspector::{InspectorState, InspectorTab, inspector_panel_view};
use crate::views::simulator_dock::simulator_dock_view;

pub const PLAY_WAKE_KEY: WakeKey = WakeKey::new(1);
pub const TITLEBAR_HEIGHT: f32 = 32.0;

const EXAMPLE_ANBN: &str = include_str!("../../../../tests/fixtures/tm_1tape_anbn.jff");
const EXAMPLE_2TAPE_COPY: &str = include_str!("../../../../tests/fixtures/tm_2tape_copy.jff");
const EXAMPLE_3TAPE_ADD: &str = include_str!("../../../../tests/fixtures/tm_3tape_add.jff");
const EXAMPLE_NDTM: &str = include_str!("../../../../tests/fixtures/tm_1tape_ndtm.jff");
const EXAMPLE_PATTERNS: &str = include_str!("../../../../tests/fixtures/tm_1tape_patterns.jff");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Editor,
    Simulator,
    MultipleRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuId {
    File,
    Edit,
    Simulate,
    View,
    Help,
}

impl MenuId {
    pub const ALL: [MenuId; 5] = [
        MenuId::File,
        MenuId::Edit,
        MenuId::Simulate,
        MenuId::View,
        MenuId::Help,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn key_suffix(self) -> &'static str {
        match self {
            MenuId::File => "file",
            MenuId::Edit => "edit",
            MenuId::Simulate => "sim",
            MenuId::View => "view",
            MenuId::Help => "help",
        }
    }
}

pub enum IoEvent {
    Loaded {
        name: String,
        disk_path: Option<PathBuf>,
        result: Result<String, String>,
    },
    Saved {
        name: String,
        disk_path: Option<PathBuf>,
        format: ProjectFormat,
        result: Result<(), String>,
    },
    Exported {
        name: String,
        warnings: Vec<JffExportWarning>,
        result: Result<(), String>,
    },
    BatchDone {
        generation: u64,
        outcome: Result<Vec<BatchEntry>, String>,
    },
    BatchImported {
        name: String,
        result: Result<String, String>,
    },
}

/// Complete single-owner application state for Halta on Rune.
pub struct HaltaState {
    pub doc: DocumentModel,
    pub saved_disk_path: Option<PathBuf>,
    pub sim: SimulationState,
    pub batch: BatchState,
    pub canvas: CanvasState,
    pub inspector: InspectorState,
    pub prefs: Preferences,
    pub mode: AppMode,
    pub show_inspector: bool,
    pub inspector_width: f32,
    pub dock_height: f32,
    pub show_analysis_overlays: bool,
    pub open_menu: Option<MenuId>,
    pub show_new_modal: bool,
    pub show_preferences_modal: bool,
    pub show_shortcuts_modal: bool,
    pub show_about_modal: bool,
    pub new_tape_count: usize,
    pub status_notice: Option<(String, bool)>,
    waker: Option<Waker>,
    io_tx: mpsc::Sender<IoEvent>,
    io_rx: mpsc::Receiver<IoEvent>,
}

impl HaltaState {
    pub fn from_document(doc: DocumentModel) -> Self {
        let tape_count = doc.machine.tape_count();
        let (io_tx, io_rx) = mpsc::channel();
        let prefs = Preferences::load_persisted();
        let mut canvas = CanvasState::default();
        canvas.hide_labels_at_low_zoom = prefs.hide_labels_at_low_zoom;
        canvas.canvas_size = crate::canvas::geometry::Vec2::new(960.0, 720.0);
        if prefs.auto_fit_on_open {
            canvas.fit_to_machine(&doc.machine);
            canvas.needs_initial_fit = true;
        } else {
            canvas.reset_zoom();
            canvas.needs_initial_fit = false;
        }
        let inspector = InspectorState::new(&doc);
        Self {
            doc,
            saved_disk_path: None,
            sim: SimulationState::new(tape_count),
            batch: BatchState::new(tape_count),
            canvas,
            inspector,
            prefs,
            mode: AppMode::Editor,
            show_inspector: true,
            inspector_width: 310.0,
            dock_height: 250.0,
            show_analysis_overlays: true,
            open_menu: None,
            show_new_modal: false,
            show_preferences_modal: false,
            show_shortcuts_modal: false,
            show_about_modal: false,
            new_tape_count: 1,
            status_notice: None,
            waker: None,
            io_tx,
            io_rx,
        }
    }

    /// Creates state from a document loaded from an actual file on disk,
    /// enabling direct `Ctrl+S` overwrites without re-opening the Save dialog.
    pub fn from_disk_document(doc: DocumentModel) -> Self {
        let disk_path = doc.file_path.clone();
        let mut state = Self::from_document(doc);
        state.saved_disk_path = disk_path;
        state
    }

    /// Creates state from a full project loaded from disk (`.halta` or `.jff`),
    /// restoring embedded test cases and saved canvas camera when present.
    pub fn from_loaded_project(
        doc: DocumentModel,
        tests: Vec<TestCase>,
        view: Option<CanvasView>,
    ) -> Self {
        let tape_count = doc.machine.tape_count();
        let mut state = Self::from_disk_document(doc);
        if !tests.is_empty() {
            state.batch.load_test_cases(tape_count, &tests);
        }
        if let Some(saved_view) = view {
            state.canvas.apply_saved_view(saved_view);
        }
        state
    }

    /// Default startup state: loads the classic `a^n b^n` fixture so the user
    /// immediately sees an editable, runnable Turing Machine.
    pub fn default_demo() -> Self {
        let doc = DocumentModel::from_xml_str(
            EXAMPLE_ANBN,
            Some(PathBuf::from("tm_1tape_anbn.jff")),
        )
        .unwrap_or_else(|_| DocumentModel::new_empty(1));
        let mut state = Self::from_document(doc);
        state.sim.set_inputs(&["aabb"]);
        state
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub fn set_notice(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_notice = Some((msg.into(), is_error));
    }

    pub fn close_overlays(&mut self) {
        self.open_menu = None;
        self.show_new_modal = false;
        self.show_preferences_modal = false;
        self.show_shortcuts_modal = false;
        self.show_about_modal = false;
        self.canvas.context_menu = None;
    }

    pub fn update_preferences(&mut self, f: impl FnOnce(&mut Preferences)) {
        f(&mut self.prefs);
        self.canvas.hide_labels_at_low_zoom = self.prefs.hide_labels_at_low_zoom;
        self.prefs.save_persisted();
    }

    pub fn replace_document(&mut self, next: DocumentModel) {
        self.replace_project_with_disk_path(next, Vec::new(), None, None);
    }

    pub fn replace_document_with_disk_path(
        &mut self,
        next: DocumentModel,
        disk_path: Option<PathBuf>,
    ) {
        self.replace_project_with_disk_path(next, Vec::new(), None, disk_path);
    }

    pub fn replace_project_with_disk_path(
        &mut self,
        next: DocumentModel,
        tests: Vec<TestCase>,
        view: Option<CanvasView>,
        disk_path: Option<PathBuf>,
    ) {
        let tapes = next.machine.tape_count();
        self.doc = next;
        self.saved_disk_path = disk_path;
        self.sim.on_document_replaced(tapes);
        self.batch.load_test_cases(tapes, &tests);
        self.canvas.on_document_replaced();
        if let Some(saved_view) = view {
            self.canvas.apply_saved_view(saved_view);
        } else if self.prefs.auto_fit_on_open {
            self.canvas.fit_to_machine(&self.doc.machine);
        } else {
            self.canvas.needs_initial_fit = false;
            self.canvas.reset_zoom();
        }
        self.inspector.sync_config_inputs(&self.doc);
        self.inspector
            .sync_for_selection(&self.doc, Selection::None, true);
    }

    pub fn on_machine_mutated(&mut self) {
        let tapes = self.doc.machine.tape_count();
        self.sim.on_machine_changed(tapes);
        self.batch.on_machine_changed(tapes);
        self.canvas.reconcile_selection(&self.doc.machine);
        self.canvas.invalidate_geometry_cache();
        self.inspector
            .sync_for_selection(&self.doc, self.canvas.selection, true);
    }

    /// Selects an entity on the canvas and synchronizes the Inspector fields.
    pub fn select_entity(&mut self, sel: Selection) {
        self.canvas.selection = sel;
        self.inspector.sync_for_selection(&self.doc, sel, true);
    }

    /// Selects a newly created entity (state, transition, or note), ensures the
    /// Inspector panel is visible on the `Inspetor` tab, and synchronizes its fields.
    pub fn select_new_entity(&mut self, sel: Selection) {
        self.canvas.selection = sel;
        self.show_inspector = true;
        self.inspector.tab = InspectorTab::Inspector;
        self.inspector.sync_for_selection(&self.doc, sel, true);
    }

    pub fn load_example(&mut self, filename: &str, xml: &str, sample_inputs: &[&str]) {
        self.open_menu = None;
        match DocumentModel::from_xml_str(xml, Some(PathBuf::from(filename))) {
            Ok(model) => {
                self.replace_document(model);
                self.sim.set_inputs(sample_inputs);
                self.set_notice(format!("Exemplo carregado: {filename}"), false);
            }
            Err(err) => {
                self.set_notice(format!("Erro ao carregar exemplo: {err}"), true);
            }
        }
    }

    pub fn create_new_machine(&mut self, tape_count: usize) {
        self.show_new_modal = false;
        self.open_menu = None;
        self.replace_document(DocumentModel::new_empty(tape_count));
        self.set_notice(
            format!("Nova Máquina de Turing ({tape_count} fita(s))"),
            false,
        );
    }

    pub fn delete_selected(&mut self) {
        match self.canvas.selection {
            Selection::State(id) => {
                self.doc.mutate(|m| {
                    let _ = m.remove_state(id);
                });
                self.on_machine_mutated();
                self.set_notice(format!("Estado q{id} removido"), false);
            }
            Selection::Transition(idx) => {
                self.doc.mutate(|m| {
                    let _ = m.remove_transition(idx);
                });
                self.on_machine_mutated();
                self.set_notice("Transição removida", false);
            }
            Selection::Note(idx) => {
                self.doc.mutate(|m| {
                    let _ = m.remove_note(idx);
                });
                self.on_machine_mutated();
                self.set_notice("Nota removida", false);
            }
            Selection::None => {}
        }
    }

    pub fn open_file_dialog(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        let opts = FileDialogOptions {
            title: "Abrir Máquina de Turing (.halta, .jff)".to_string(),
            filters: vec![
                (
                    "Halta / JFLAP (.halta, .jff)".to_string(),
                    vec!["halta".to_string(), "jff".to_string(), "xml".to_string()],
                ),
                ("Projeto Halta (.halta)".to_string(), vec!["halta".to_string()]),
                (
                    "JFLAP (.jff)".to_string(),
                    vec!["jff".to_string(), "xml".to_string()],
                ),
            ],
            ..FileDialogOptions::default()
        };
        tx.pick_file(opts, |s: &mut HaltaState, res, _| match res {
            Ok(Some(handle)) => s.spawn_read_document(handle),
            Ok(None) => {}
            Err(err) => s.set_notice(format!("Erro ao abrir diálogo: {err}"), true),
        });
    }

    /// Saves directly to the current on-disk path on desktop when known, preserving
    /// its format (`.halta` stays `.halta`; `.jff` stays `.jff`); otherwise opens Save As.
    pub fn save_document(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self.saved_disk_path.clone() {
            let format = self.doc.format;
            let tests = self.batch.to_test_cases();
            let view = Some(self.canvas.current_view());
            let content = match self.doc.to_serialized_string(format, tests.clone(), view) {
                Ok(content) => content,
                Err(err) => {
                    self.set_notice(
                        format!("Erro ao serializar .{}: {err}", format.extension()),
                        true,
                    );
                    return;
                }
            };
            if self.waker.is_some() {
                self.spawn_write_document(FileHandle::from_path(path), content, format);
            } else {
                match self.doc.save_project_to_file(&path, format, tests, view) {
                    Ok(()) => {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("maquina.halta");
                        self.set_notice(format!("Salvo: {name}"), false);
                    }
                    Err(err) => {
                        self.set_notice(format!("Erro ao salvar: {err}"), true);
                    }
                }
            }
            return;
        }
        self.save_as_file_dialog(tx);
    }

    pub fn save_as_file_dialog(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        let current_fmt = self.doc.format;
        let default_name = match current_fmt {
            ProjectFormat::Halta => "maquina.halta",
            ProjectFormat::Jff => "maquina.jff",
        };
        let suggested = self
            .doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(default_name)
            .to_string();
        let directory = self
            .saved_disk_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let filters = match current_fmt {
            ProjectFormat::Halta => vec![
                ("Projeto Halta (.halta)".to_string(), vec!["halta".to_string()]),
                ("JFLAP (.jff)".to_string(), vec!["jff".to_string()]),
            ],
            ProjectFormat::Jff => vec![
                ("JFLAP (.jff)".to_string(), vec!["jff".to_string()]),
                ("Projeto Halta (.halta)".to_string(), vec!["halta".to_string()]),
            ],
        };
        let opts = FileDialogOptions {
            title: "Salvar Como...".to_string(),
            directory,
            file_name: Some(suggested),
            filters,
            ..FileDialogOptions::default()
        };
        tx.pick_save_file(opts, move |s: &mut HaltaState, res, _| match res {
            Ok(Some(handle)) => {
                let target_fmt =
                    ProjectFormat::from_path(Path::new(handle.name())).unwrap_or(s.doc.format);
                let tests = s.batch.to_test_cases();
                let view = Some(s.canvas.current_view());
                match s.doc.to_serialized_string(target_fmt, tests, view) {
                    Ok(content) => s.spawn_write_document(handle, content, target_fmt),
                    Err(err) => s.set_notice(
                        format!("Erro ao serializar .{}: {err}", target_fmt.extension()),
                        true,
                    ),
                }
            }
            Ok(None) => {}
            Err(err) => s.set_notice(format!("Erro ao abrir diálogo de salvamento: {err}"), true),
        });
    }

    /// Exports the active machine to a `.jff` file without altering the open document's
    /// format, path, or dirty state, reporting any compatibility warnings.
    pub fn export_jff_file_dialog(&mut self, tx: &mut Tx) {
        self.open_menu = None;
        let suggested = self
            .doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|n| n.to_str())
            .map(|stem| format!("{stem}.jff"))
            .unwrap_or_else(|| "maquina.jff".to_string());
        let directory = self
            .saved_disk_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let opts = FileDialogOptions {
            title: "Exportar como JFLAP (.jff)".to_string(),
            directory,
            file_name: Some(suggested),
            filters: vec![("JFLAP (.jff)".to_string(), vec!["jff".to_string()])],
            ..FileDialogOptions::default()
        };
        tx.pick_save_file(opts, move |s: &mut HaltaState, res, _| match res {
            Ok(Some(handle)) => {
                let project = s
                    .doc
                    .to_project(s.batch.to_test_cases(), Some(s.canvas.current_view()));
                let warnings = project.jff_export_warnings();
                match s.doc.to_xml_string() {
                    Ok(xml) => s.spawn_export_jff(handle, xml, warnings),
                    Err(err) => s.set_notice(format!("Erro ao exportar .jff: {err}"), true),
                }
            }
            Ok(None) => {}
            Err(err) => s.set_notice(format!("Erro ao abrir diálogo de exportação: {err}"), true),
        });
    }

    /// Exports the active machine directly to a `.jff` path on disk without mutating
    /// document path/format/dirty state, returning any compatibility warnings.
    pub fn export_jff_to_path(&self, path: impl AsRef<Path>) -> Result<Vec<JffExportWarning>, String> {
        let project = self
            .doc
            .to_project(self.batch.to_test_cases(), Some(self.canvas.current_view()));
        let warnings = project.jff_export_warnings();
        halta::project::save_file(&project, path, ProjectFormat::Jff).map_err(|e| e.to_string())?;
        Ok(warnings)
    }

    pub fn spawn_read_document(&self, handle: FileHandle) {
        let name = handle.name().to_string();
        let disk_path = handle.path().map(|p| p.to_path_buf());
        let tx = self.io_tx.clone();
        let waker = self.waker.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = rune::task::spawn("halta-read-doc", move || {
                let result = handle
                    .read_bytes()
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()));
                let _ = tx.send(IoEvent::Loaded {
                    name,
                    disk_path,
                    result,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        }

        #[cfg(target_arch = "wasm32")]
        {
            wasm_bindgen_futures::spawn_local(async move {
                let result = handle
                    .read()
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()));
                let _ = tx.send(IoEvent::Loaded {
                    name,
                    disk_path,
                    result,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        }
    }

    pub fn spawn_write_document(
        &self,
        handle: FileHandle,
        content: String,
        format: ProjectFormat,
    ) {
        let name = handle.name().to_string();
        let disk_path = handle.path().map(|p| p.to_path_buf());
        let tx = self.io_tx.clone();
        let waker = self.waker.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = rune::task::spawn("halta-write-doc", move || {
                let result = handle
                    .write_bytes(content.as_bytes())
                    .map_err(|e| e.to_string());
                let _ = tx.send(IoEvent::Saved {
                    name,
                    disk_path,
                    format,
                    result,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        }

        #[cfg(target_arch = "wasm32")]
        {
            wasm_bindgen_futures::spawn_local(async move {
                let result = handle
                    .write(content.as_bytes())
                    .await
                    .map_err(|e| e.to_string());
                let _ = tx.send(IoEvent::Saved {
                    name,
                    disk_path,
                    format,
                    result,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        }
    }

    pub fn spawn_export_jff(
        &self,
        handle: FileHandle,
        xml: String,
        warnings: Vec<JffExportWarning>,
    ) {
        let name = handle.name().to_string();
        let tx = self.io_tx.clone();
        let waker = self.waker.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = rune::task::spawn("halta-export-jff", move || {
                let result = handle.write_bytes(xml.as_bytes()).map_err(|e| e.to_string());
                let _ = tx.send(IoEvent::Exported {
                    name,
                    warnings,
                    result,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        }

        #[cfg(target_arch = "wasm32")]
        {
            wasm_bindgen_futures::spawn_local(async move {
                let result = handle.write(xml.as_bytes()).await.map_err(|e| e.to_string());
                let _ = tx.send(IoEvent::Exported {
                    name,
                    warnings,
                    result,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        }
    }

    /// Executes all Multiple Run cases (on a background thread on desktop, synchronously on wasm32).
    pub fn spawn_run_batch(&mut self) {
        if self.batch.rows.is_empty() {
            return;
        }
        let generation = self.batch.begin_run();
        let cases = self.batch.all_cases();
        let machine = self.doc.machine.clone();
        let config = self.doc.sim_config.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.waker.is_some() {
                let tx = self.io_tx.clone();
                let waker = self.waker.clone();
                let _ = rune::task::spawn("halta-run-batch", move || {
                    let outcome = run_batch(&machine, &cases, &config).map_err(|e| e.to_string());
                    let _ = tx.send(IoEvent::BatchDone {
                        generation,
                        outcome,
                    });
                    if let Some(w) = waker {
                        w();
                    }
                });
                return;
            }
            let outcome = run_batch(&machine, &cases, &config).map_err(|e| e.to_string());
            self.batch.finish_run(generation, outcome);
        }

        #[cfg(target_arch = "wasm32")]
        {
            let outcome = run_batch(&machine, &cases, &config).map_err(|e| e.to_string());
            self.batch.finish_run(generation, outcome);
        }
    }

    /// Opens a cross-platform file picker to import `.txt` / `.tsv` cases into Multiple Run.
    pub fn trigger_import_batch(&mut self, tx: &mut Tx) {
        let opts = FileDialogOptions {
            title: "Importar casos de teste (.txt / .tsv)".to_string(),
            filters: vec![(
                "Texto / TSV (.txt, .tsv)".to_string(),
                vec!["txt".to_string(), "tsv".to_string()],
            )],
            ..FileDialogOptions::default()
        };
        tx.pick_file(opts, |s: &mut HaltaState, res, _| match res {
            Ok(Some(handle)) => s.spawn_read_batch_file(handle),
            Ok(None) => {}
            Err(err) => {
                s.batch.last_error = Some(format!("Erro ao abrir diálogo: {err}"));
            }
        });
    }

    pub fn spawn_read_batch_file(&self, handle: FileHandle) {
        let name = handle.name().to_string();
        let tx = self.io_tx.clone();
        let waker = self.waker.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = rune::task::spawn("halta-read-batch", move || {
                let result = handle
                    .read_bytes()
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()));
                let _ = tx.send(IoEvent::BatchImported { name, result });
                if let Some(w) = waker {
                    w();
                }
            });
        }

        #[cfg(target_arch = "wasm32")]
        {
            wasm_bindgen_futures::spawn_local(async move {
                let result = handle
                    .read()
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()));
                let _ = tx.send(IoEvent::BatchImported { name, result });
                if let Some(w) = waker {
                    w();
                }
            });
        }
    }

    /// Loads a Multiple Run row into the interactive step Simulator and starts a fresh session.
    pub fn debug_batch_row(&mut self, idx: usize) {
        let vals = self.batch.row_values(idx);
        let refs: Vec<&str> = vals.iter().map(String::as_str).collect();
        self.sim.set_inputs(&refs);
        self.mode = AppMode::Simulator;
        self.sim
            .start_or_reset(&self.doc.machine, &self.doc.sim_config);
        self.set_notice(format!("Depurando caso #{}", idx + 1), false);
    }
}

#[cfg(target_arch = "wasm32")]
fn sync_browser_unload_guard(dirty: bool) {
    use std::cell::Cell;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = "
let haltaUnloadListener = null;

export function set_halta_dirty(isDirty) {
    if (typeof window === 'undefined') return;
    if (isDirty) {
        if (!haltaUnloadListener) {
            haltaUnloadListener = (event) => {
                event.preventDefault();
                event.returnValue = '';
            };
            window.addEventListener('beforeunload', haltaUnloadListener);
        }
    } else if (haltaUnloadListener) {
        window.removeEventListener('beforeunload', haltaUnloadListener);
        haltaUnloadListener = null;
    }
}
")]
    extern "C" {
        fn set_halta_dirty(is_dirty: bool);
    }

    thread_local! {
        static LAST_SYNCED: Cell<Option<bool>> = const { Cell::new(None) };
    }

    LAST_SYNCED.with(|cell| {
        if cell.get() != Some(dirty) {
            cell.set(Some(dirty));
            set_halta_dirty(dirty);
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
#[inline]
fn sync_browser_unload_guard(_dirty: bool) {}

/// Frame-start hook: drains async file I/O events and drives auto-play simulation steps.
pub fn poll(s: &mut HaltaState, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    while let Ok(ev) = s.io_rx.try_recv() {
        changed = true;
        match ev {
            IoEvent::Loaded {
                name,
                disk_path,
                result,
            } => match result {
                Ok(content) => {
                    let display_path = disk_path.clone().or_else(|| Some(PathBuf::from(&name)));
                    match DocumentModel::from_content_str(&content, display_path) {
                        Ok((model, tests, view)) => {
                            s.replace_project_with_disk_path(model, tests, view, disk_path);
                            s.set_notice(format!("Aberto: {name}"), false);
                        }
                        Err(err) => {
                            s.set_notice(format!("Erro ao abrir arquivo: {err}"), true);
                        }
                    }
                }
                Err(err) => {
                    s.set_notice(format!("Erro ao ler '{name}': {err}"), true);
                }
            },
            IoEvent::Saved {
                name,
                disk_path,
                format,
                result,
            } => match result {
                Ok(()) => {
                    let saved_path = disk_path.clone().or_else(|| Some(PathBuf::from(&name)));
                    if disk_path.is_some() {
                        s.saved_disk_path = disk_path;
                    }
                    s.doc.mark_saved_as(saved_path, format);
                    s.set_notice(format!("Salvo: {name}"), false);
                }
                Err(err) => {
                    s.set_notice(format!("Erro ao salvar '{name}': {err}"), true);
                }
            },
            IoEvent::Exported {
                name,
                warnings,
                result,
            } => match result {
                Ok(()) => {
                    if warnings.is_empty() {
                        s.set_notice(format!("Exportado para JFLAP: {name}"), false);
                    } else {
                        let summary = format_jff_export_warnings_pt_br(&warnings);
                        s.set_notice(
                            format!("Exportado {name} (omitido no .jff: {summary})"),
                            false,
                        );
                    }
                }
                Err(err) => {
                    s.set_notice(format!("Erro ao exportar '{name}': {err}"), true);
                }
            },
            IoEvent::BatchDone {
                generation,
                outcome,
            } => {
                s.batch.finish_run(generation, outcome);
            }
            IoEvent::BatchImported { name, result } => match result {
                Ok(content) => {
                    let tapes = s.doc.machine.tape_count();
                    let count = s.batch.import_str(tapes, &content);
                    s.set_notice(format!("Importados {count} caso(s) de {name}"), false);
                }
                Err(err) => {
                    s.batch.last_error = Some(format!("Erro ao importar '{name}': {err}"));
                }
            },
        }
    }

    if s.sim.is_playing {
        if clock >= s.sim.next_step_clock {
            let cont = s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
            changed = true;
            if cont {
                s.sim.next_step_clock = clock + (s.sim.step_delay_ms as f64 / 1000.0);
                tx.wake_at_key(PLAY_WAKE_KEY, s.sim.next_step_clock);
            } else {
                s.sim.is_playing = false;
                tx.cancel_wake(PLAY_WAKE_KEY);
            }
        } else {
            tx.wake_at_key(PLAY_WAKE_KEY, s.sim.next_step_clock);
        }
    }

    sync_browser_unload_guard(s.doc.dirty);
    changed
}

/// Global & canvas keyboard shortcut handler.
pub fn on_key(s: &mut HaltaState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Escape => {
            if s.show_new_modal
                || s.show_preferences_modal
                || s.show_shortcuts_modal
                || s.show_about_modal
                || s.open_menu.is_some()
                || s.canvas.context_menu.is_some()
            {
                s.close_overlays();
                tx.instant();
                return true;
            }
            s.canvas.pending_transition_from = None;
            return false;
        }
        Key::Right if s.open_menu.is_some() => {
            if let Some(m) = s.open_menu {
                s.open_menu = Some(m.next());
                tx.instant();
            }
            return true;
        }
        Key::Left if s.open_menu.is_some() => {
            if let Some(m) = s.open_menu {
                s.open_menu = Some(m.prev());
                tx.instant();
            }
            return true;
        }
        Key::Function(10) => {
            s.open_menu = None;
            s.mode = AppMode::Simulator;
            s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        Key::Command('q') => {
            tx.close_window();
            return true;
        }
        Key::Command('z') if ev.mods.shift => {
            if s.doc.redo() {
                s.on_machine_mutated();
            }
            return true;
        }
        Key::Command('z') => {
            if s.doc.undo() {
                s.on_machine_mutated();
            }
            return true;
        }
        Key::Command('y') => {
            if s.doc.redo() {
                s.on_machine_mutated();
            }
            return true;
        }
        Key::Command('n') => {
            s.close_overlays();
            s.show_new_modal = true;
            return true;
        }
        Key::Command('o') => {
            s.open_file_dialog(tx);
            return true;
        }
        Key::Command('s') if ev.mods.shift => {
            s.save_as_file_dialog(tx);
            return true;
        }
        Key::Command('e') if ev.mods.shift => {
            s.export_jff_file_dialog(tx);
            return true;
        }
        Key::Command('s') => {
            s.save_document(tx);
            return true;
        }
        Key::Command(',') => {
            s.close_overlays();
            s.show_preferences_modal = true;
            tx.instant();
            return true;
        }
        Key::Command('=') | Key::Command('+') => {
            s.canvas.zoom_by(1.15);
            s.canvas.apply_camera_tx(tx);
            return true;
        }
        Key::Command('-') => {
            s.canvas.zoom_by(1.0 / 1.15);
            s.canvas.apply_camera_tx(tx);
            return true;
        }
        Key::Command('0') => {
            s.canvas.reset_zoom();
            s.canvas.apply_camera_tx(tx);
            return true;
        }
        _ => {}
    }

    // Single-key tool shortcuts only apply when no text input is focused.
    if tx.focused().is_some() {
        return false;
    }

    match &ev.key {
        Key::Text(t) if t.eq_ignore_ascii_case("v") => {
            s.canvas.set_tool(EditorTool::Select);
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("s") => {
            s.canvas.set_tool(EditorTool::AddState);
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("t") => {
            s.canvas.set_tool(EditorTool::AddTransition);
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("n") => {
            s.canvas.set_tool(EditorTool::AddNote);
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("d") => {
            s.canvas.set_tool(EditorTool::Delete);
            true
        }
        Key::Delete | Key::Backspace => {
            s.delete_selected();
            true
        }
        _ => false,
    }
}

/// Root Rune view for Halta.
pub fn view(state: &HaltaState, cx: &mut rune::Cx<HaltaState>) -> El {
    sync_browser_unload_guard(state.doc.dirty);
    cx.caption_color(theme::titlebar_fg());
    let insets = cx.chrome_insets();

    // Sunken classic desktop viewport housing the vector graph canvas
    let canvas_frame = el()
        .key("halta-canvas-slot")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .padding(3.0)
        .fill(theme::chrome_bg())
        .child(
            el().key("halta-canvas-bevel")
                .w_full()
                .h_full()
                .fill(theme::canvas_bg())
                .border(1.0, theme::border_color())
                .box_shadow(Shadow {
                    x: 1.0,
                    y: 1.0,
                    blur: 0.0,
                    spread: 0.0,
                    color: rune::Color::srgba(0x00000018),
                    inset: true,
                })
                .child(graph_canvas_view(state)),
        );

    let mut top_row = row()
        .key("halta-top-row")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(canvas_frame);

    if state.show_inspector {
        top_row = top_row
            .child(render_inspector_resizer())
            .child(inspector_panel_view(state));
    }

    let mut workspace = col()
        .key("halta-workspace")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(top_row);

    match state.mode {
        AppMode::Editor => {}
        AppMode::Simulator => {
            workspace = workspace
                .child(render_dock_resizer())
                .child(simulator_dock_view(state));
        }
        AppMode::MultipleRun => {
            workspace = workspace
                .child(render_dock_resizer())
                .child(batch_dock_view(state));
        }
    }

    let body_area = col()
        .key("halta-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(render_toolbar(state))
        .child(theme::h_groove())
        .child(workspace)
        .child(theme::h_groove())
        .child(render_status_bar(state));

    let mut root = col()
        .key("halta-root")
        .w_full()
        .h_full()
        .fill(theme::chrome_bg())
        .accepts_extensions(&["halta", "jff", "xml"])
        .on_drop_file_handles(|s: &mut HaltaState, handles, _| {
            if let Some(first) = handles.first() {
                s.spawn_read_document(first.clone());
            }
        })
        .child(render_title_menu_bar(state, insets))
        .child(el().w_full().h(1.0).fill(theme::titlebar_border()))
        .child(body_area);

    if let Some(menu) = state.open_menu {
        root = root.child(render_menu_dropdown(state, menu, insets));
    }

    if state.show_new_modal {
        root = root.child(render_new_machine_modal(state));
    }

    if state.show_preferences_modal {
        root = root.child(render_preferences_modal(state));
    }

    if state.show_shortcuts_modal {
        root = root.child(render_shortcuts_modal());
    }

    if state.show_about_modal {
        root = root.child(render_about_modal());
    }

    root
}

// ---------------------------------------------------------------------------
// Top Classic Desktop Menu / Title Bar
// ---------------------------------------------------------------------------

fn render_title_menu_bar(state: &HaltaState, insets: ChromeInsets) -> El {
    let doc_name = state.doc.display_name();
    let tapes = state.doc.machine.tape_count();
    let tape_tag = if tapes == 1 {
        "[1 fita]".to_string()
    } else {
        format!("[{tapes} fitas]")
    };

    let mut emblem = el()
        .key("titlebar-logo")
        .size(23.0, 23.0)
        .padding(1.5)
        .center()
        .radius(2.0)
        .fill(rune::Color::srgb(0x4E6885))
        .gradient(rune::Color::srgb(0x3D5878), rune::Color::srgb(0x6E85A0))
        .border(1.0, rune::Color::srgb(0x7E99B8))
        .no_window_drag()
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut HaltaState, tx: &mut Tx| {
            s.close_overlays();
            s.show_about_modal = true;
            tx.instant();
        });
    if let Some(px) = icons::halta_logo_small() {
        emblem = emblem.child(el().w_full().h_full().pixels(px));
    }

    let menus = row()
        .key("halta-menubar")
        .role("menubar")
        .label("Barra de menus")
        .gap(2.0)
        .center_y()
        .no_window_drag()
        .child(menu_trigger("menu-file", "Arquivo", MenuId::File, state.open_menu))
        .child(menu_trigger("menu-edit", "Editar", MenuId::Edit, state.open_menu))
        .child(menu_trigger("menu-sim", "Simular", MenuId::Simulate, state.open_menu))
        .child(menu_trigger("menu-view", "Exibir", MenuId::View, state.open_menu))
        .child(menu_trigger("menu-help", "Ajuda", MenuId::Help, state.open_menu));

    let left_pad = if insets.leading > 0.0 {
        insets.leading + 6.0
    } else {
        8.0
    };
    let right_pad = if insets.trailing > 0.0 {
        insets.trailing + 8.0
    } else {
        10.0
    };

    let mut title_drag_area = row()
        .key("titlebar-drag-title")
        .grow(1.0)
        .h_full()
        .min_w(40.0)
        .px(12.0)
        .gap(6.0)
        .center()
        .child(
            text(format!("{doc_name} — Halta"))
                .key("titlebar-doc-title")
                .font(theme::FONT_TITLEBAR)
                .color(theme::titlebar_fg())
                .truncate(),
        )
        .child(
            text(tape_tag)
                .font(theme::FONT_MONO_SMALL)
                .color(theme::titlebar_muted()),
        );

    if state.open_menu.is_some() {
        title_drag_area = title_drag_area
            .press_on_down()
            .on_press(|s: &mut HaltaState, tx: &mut Tx| {
                s.open_menu = None;
                tx.instant();
            });
    }

    row()
        .key("halta-titlebar")
        .w_full()
        .h(TITLEBAR_HEIGHT)
        .pl(left_pad)
        .pr(right_pad)
        .gap(8.0)
        .center_y()
        .fill(theme::titlebar_bottom())
        .gradient(theme::titlebar_top(), theme::titlebar_bottom())
        .border_sides([1.0, 0.0, 0.0, 0.0], theme::titlebar_highlight())
        .window_drag()
        .child(emblem)
        .child(menus)
        .child(title_drag_area)
}

fn menu_trigger(
    key: &'static str,
    label: &'static str,
    id: MenuId,
    open: Option<MenuId>,
) -> El {
    let is_open = open == Some(id);
    let mut item = el()
        .key(key)
        .role("menuitem")
        .h(23.0)
        .px(8.0)
        .center()
        .radius(2.0)
        .no_window_drag()
        .press_on_down()
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut HaltaState, tx: &mut Tx| {
            s.canvas.context_menu = None;
            s.open_menu = if s.open_menu == Some(id) {
                None
            } else {
                Some(id)
            };
            tx.instant();
        })
        .on_hover_change(move |s: &mut HaltaState, hovered: bool, tx: &mut Tx| {
            if hovered && s.open_menu.is_some() && s.open_menu != Some(id) {
                s.open_menu = Some(id);
                tx.instant();
            }
        })
        .child(
            text(label)
                .font(theme::FONT_MENU)
                .color(theme::titlebar_fg()),
        );

    if is_open {
        item = item
            .fill(theme::titlebar_active_bg())
            .border(1.0, theme::titlebar_highlight())
            .box_shadow(Shadow {
                x: 1.0,
                y: 1.0,
                blur: 0.0,
                spread: 0.0,
                color: rune::Color::srgba(0x00000040),
                inset: true,
            });
    } else {
        item = item.hover(theme::titlebar_hover_bg());
    }
    item
}

fn render_menu_dropdown(state: &HaltaState, menu: MenuId, insets: ChromeInsets) -> El {
    let left_base = if insets.leading > 0.0 {
        insets.leading + 36.0
    } else {
        38.0
    };
    let x = match menu {
        MenuId::File => left_base,
        MenuId::Edit => left_base + 60.0,
        MenuId::Simulate => left_base + 112.0,
        MenuId::View => left_base + 172.0,
        MenuId::Help => left_base + 221.0,
    };

    let width = match menu {
        MenuId::File => 296.0,
        MenuId::Edit => 244.0,
        MenuId::Simulate => 248.0,
        MenuId::View => 238.0,
        MenuId::Help => 224.0,
    };

    let mut popup = theme::menu_popup(
        col()
            .key(format!("halta-menu-dropdown-{}", menu.key_suffix()))
            .role("menu")
            .absolute(x, TITLEBAR_HEIGHT)
            .w(width)
            .padding(3.0)
            .gap(1.0),
    )
    .modal_tx(true, |s: &mut HaltaState, tx: &mut Tx| {
        s.open_menu = None;
        tx.instant();
    })
    .modal_scope("halta-body");

    match menu {
        MenuId::File => {
            popup = popup
                .child(menu_action("mi-new", None, "Nova Máquina...", "Ctrl+N", true, |s, _| {
                    s.open_menu = None;
                    s.show_new_modal = true;
                }))
                .child(menu_action("mi-open", None, "Abrir...", "Ctrl+O", true, |s, tx| {
                    s.open_file_dialog(tx);
                }))
                .child(menu_sep())
                .child(menu_action("mi-save", None, "Salvar", "Ctrl+S", true, |s, tx| {
                    s.save_document(tx);
                }))
                .child(menu_action("mi-save-as", None, "Salvar Como...", "Ctrl+Shift+S", true, |s, tx| {
                    s.save_as_file_dialog(tx);
                }))
                .child(menu_action(
                    "mi-export-jff",
                    None,
                    "Exportar como JFLAP (.jff)...",
                    "Ctrl+Shift+E",
                    true,
                    |s, tx| {
                        s.export_jff_file_dialog(tx);
                    },
                ))
                .child(menu_sep())
                .child(menu_header("EXEMPLOS INTEGRADOS"))
                .child(menu_action("ex-anbn", None, "aⁿbⁿ (1 fita)", "", true, |s, _| {
                    s.load_example("tm_1tape_anbn.jff", EXAMPLE_ANBN, &["aabb"]);
                }))
                .child(menu_action("ex-2tape", None, "Cópia (2 fitas)", "", true, |s, _| {
                    s.load_example("tm_2tape_copy.jff", EXAMPLE_2TAPE_COPY, &["101", ""]);
                }))
                .child(menu_action("ex-3tape", None, "Soma unária (3 fitas)", "", true, |s, _| {
                    s.load_example("tm_3tape_add.jff", EXAMPLE_3TAPE_ADD, &["11", "111", ""]);
                }))
                .child(menu_action("ex-ndtm", None, "Não-determinística (NDTM)", "", true, |s, _| {
                    s.load_example("tm_1tape_ndtm.jff", EXAMPLE_NDTM, &["ab"]);
                }))
                .child(menu_action("ex-pat", None, "Padrões e variáveis", "", true, |s, _| {
                    s.load_example("tm_1tape_patterns.jff", EXAMPLE_PATTERNS, &["ab"]);
                }))
                .child(menu_sep())
                .child(menu_action("mi-prefs", None, "Preferências...", "Ctrl+,", true, |s, _| {
                    s.close_overlays();
                    s.show_preferences_modal = true;
                }));
            #[cfg(not(target_arch = "wasm32"))]
            {
                popup = popup
                    .child(menu_sep())
                    .child(menu_action("mi-quit", None, "Sair", "Ctrl+Q", true, |s, tx| {
                        s.open_menu = None;
                        tx.close_window();
                    }));
            }
        }
        MenuId::Edit => {
            let tool = state.canvas.tool;
            let has_sel = state.canvas.selection != Selection::None;
            popup = popup
                .child(menu_action(
                    "mi-undo",
                    None,
                    "Desfazer",
                    "Ctrl+Z",
                    state.doc.can_undo(),
                    |s, _| {
                        s.open_menu = None;
                        if s.doc.undo() {
                            s.on_machine_mutated();
                        }
                    },
                ))
                .child(menu_action(
                    "mi-redo",
                    None,
                    "Refazer",
                    "Ctrl+Y",
                    state.doc.can_redo(),
                    |s, _| {
                        s.open_menu = None;
                        if s.doc.redo() {
                            s.on_machine_mutated();
                        }
                    },
                ))
                .child(menu_sep())
                .child(menu_header("FERRAMENTAS"))
                .child(menu_action(
                    "mi-tool-select",
                    (tool == EditorTool::Select).then_some("●"),
                    "Selecionar / Mover",
                    "V",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.canvas.set_tool(EditorTool::Select);
                    },
                ))
                .child(menu_action(
                    "mi-tool-state",
                    (tool == EditorTool::AddState).then_some("●"),
                    "Adicionar Estado",
                    "S",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.canvas.set_tool(EditorTool::AddState);
                    },
                ))
                .child(menu_action(
                    "mi-tool-trans",
                    (tool == EditorTool::AddTransition).then_some("●"),
                    "Adicionar Transição",
                    "T",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.canvas.set_tool(EditorTool::AddTransition);
                    },
                ))
                .child(menu_action(
                    "mi-tool-note",
                    (tool == EditorTool::AddNote).then_some("●"),
                    "Adicionar Nota",
                    "N",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.canvas.set_tool(EditorTool::AddNote);
                    },
                ))
                .child(menu_action(
                    "mi-tool-del",
                    (tool == EditorTool::Delete).then_some("●"),
                    "Ferramenta Apagar",
                    "D",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.canvas.set_tool(EditorTool::Delete);
                    },
                ))
                .child(menu_sep())
                .child(menu_action(
                    "mi-del-sel",
                    None,
                    "Apagar Seleção",
                    "Del",
                    has_sel,
                    |s, _| {
                        s.open_menu = None;
                        s.delete_selected();
                    },
                ));
        }
        MenuId::Simulate => {
            popup = popup
                .child(menu_header("MODO DE TRABALHO"))
                .child(menu_action(
                    "mi-mode-editor",
                    (state.mode == AppMode::Editor).then_some("●"),
                    "Editor de Grafo",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.mode = AppMode::Editor;
                    },
                ))
                .child(menu_action(
                    "mi-mode-sim",
                    (state.mode == AppMode::Simulator).then_some("●"),
                    "Simulador Passo a Passo",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.mode = AppMode::Simulator;
                    },
                ))
                .child(menu_action(
                    "mi-mode-batch",
                    (state.mode == AppMode::MultipleRun).then_some("●"),
                    "Multiple Run (Lote)",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.mode = AppMode::MultipleRun;
                    },
                ))
                .child(menu_sep())
                .child(menu_action("mi-sim-reset", None, "Iniciar / Resetar", "", true, |s, _| {
                    s.open_menu = None;
                    s.mode = AppMode::Simulator;
                    s.sim.start_or_reset(&s.doc.machine, &s.doc.sim_config);
                }))
                .child(menu_action("mi-sim-step", None, "Avançar Passo", "F10", true, |s, _| {
                    s.open_menu = None;
                    s.mode = AppMode::Simulator;
                    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
                }))
                .child(menu_action(
                    "mi-sim-play",
                    None,
                    if state.sim.is_playing { "Pausar Execução" } else { "Executar (Play)" },
                    "",
                    true,
                    |s, tx| {
                        s.open_menu = None;
                        s.mode = AppMode::Simulator;
                        s.sim
                            .toggle_play(&s.doc.machine, &s.doc.sim_config, tx.clock());
                        if s.sim.is_playing {
                            tx.wake_at_key(PLAY_WAKE_KEY, s.sim.next_step_clock);
                        } else {
                            tx.cancel_wake(PLAY_WAKE_KEY);
                        }
                    },
                ))
                .child(menu_action("mi-sim-fast", None, "Fast Run", "", true, |s, _| {
                    s.open_menu = None;
                    s.mode = AppMode::Simulator;
                    s.sim.run_fast_now(&s.doc.machine, &s.doc.sim_config);
                }))
                .child(menu_sep())
                .child(menu_action("mi-sim-cfg", None, "Configurações de Simulação...", "", true, |s, _| {
                    s.open_menu = None;
                    s.show_inspector = true;
                    s.inspector.tab = InspectorTab::Config;
                    s.inspector.sync_config_inputs(&s.doc);
                }));
        }
        MenuId::View => {
            let tab = state.inspector.tab;
            popup = popup
                .child(menu_action("mi-zin", None, "Aumentar Zoom", "Ctrl++", true, |s, tx| {
                    s.open_menu = None;
                    s.canvas.zoom_by(1.15);
                    s.canvas.apply_camera_tx(tx);
                }))
                .child(menu_action("mi-zout", None, "Diminuir Zoom", "Ctrl+-", true, |s, tx| {
                    s.open_menu = None;
                    s.canvas.zoom_by(1.0 / 1.15);
                    s.canvas.apply_camera_tx(tx);
                }))
                .child(menu_action("mi-zreset", None, "Zoom 100%", "Ctrl+0", true, |s, tx| {
                    s.open_menu = None;
                    s.canvas.reset_zoom();
                    s.canvas.apply_camera_tx(tx);
                }))
                .child(menu_action("mi-fit", None, "Enquadrar Grafo", "", true, |s, tx| {
                    s.open_menu = None;
                    s.canvas.fit_to_machine(&s.doc.machine);
                    tx.instant();
                }))
                .child(menu_sep())
                .child(menu_action(
                    "mi-tog-insp",
                    state.show_inspector.then_some("✓"),
                    "Painel Inspetor",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.show_inspector = !s.show_inspector;
                    },
                ))
                .child(menu_action(
                    "mi-tog-ana",
                    state.show_analysis_overlays.then_some("✓"),
                    "Overlays de Análise",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.show_analysis_overlays = !s.show_analysis_overlays;
                    },
                ))
                .child(menu_sep())
                .child(menu_header("ABAS DO PAINEL"))
                .child(menu_action(
                    "mi-tab-insp",
                    (state.show_inspector && tab == InspectorTab::Inspector).then_some("●"),
                    "Inspetor",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.show_inspector = true;
                        s.inspector.tab = InspectorTab::Inspector;
                    },
                ))
                .child(menu_action(
                    "mi-tab-ana",
                    (state.show_inspector && tab == InspectorTab::Analysis).then_some("●"),
                    "Análise Estática",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.show_inspector = true;
                        s.inspector.tab = InspectorTab::Analysis;
                    },
                ))
                .child(menu_action(
                    "mi-tab-cfg",
                    (state.show_inspector && tab == InspectorTab::Config).then_some("●"),
                    "Configuração",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.show_inspector = true;
                        s.inspector.tab = InspectorTab::Config;
                        s.inspector.sync_config_inputs(&s.doc);
                    },
                ))
                .child(menu_action(
                    "mi-tab-trace",
                    (state.show_inspector && tab == InspectorTab::Trace).then_some("●"),
                    "Histórico (Trace)",
                    "",
                    true,
                    |s, _| {
                        s.open_menu = None;
                        s.show_inspector = true;
                        s.inspector.tab = InspectorTab::Trace;
                    },
                ));
        }
        MenuId::Help => {
            popup = popup
                .child(menu_action("mi-shortcuts", None, "Atalhos de Teclado...", "", true, |s, _| {
                    s.open_menu = None;
                    s.show_shortcuts_modal = true;
                }))
                .child(menu_sep())
                .child(menu_action("mi-about", None, "Sobre o Halta...", "", true, |s, _| {
                    s.open_menu = None;
                    s.show_about_modal = true;
                }));
        }
    }

    popup
}

fn menu_header(label: &'static str) -> El {
    el().w_full()
        .px(8.0)
        .py(3.0)
        .child(
            text(label)
                .font(theme::FONT_BADGE)
                .color(theme::text_muted()),
        )
}

fn menu_sep() -> El {
    el().w_full()
        .py(3.0)
        .px(4.0)
        .child(theme::h_groove())
}

fn menu_action(
    key: &'static str,
    mark: Option<&'static str>,
    label: &'static str,
    shortcut: &'static str,
    enabled: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let fg = if enabled {
        theme::text_primary()
    } else {
        theme::text_muted()
    };

    let mut item = row()
        .key(key)
        .role("menuitem")
        .w_full()
        .h(24.0)
        .px(6.0)
        .gap(6.0)
        .justify_between()
        .center_y()
        .radius(2.0)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    el().w(14.0).center().child(
                        text(mark.unwrap_or(""))
                            .font(theme::FONT_SMALL)
                            .color(theme::accent_blue()),
                    ),
                )
                .child(text(label).font(theme::FONT_LABEL).color(fg)),
        );

    if !shortcut.is_empty() {
        item = item.child(
            text(shortcut)
                .font(theme::FONT_MONO_SMALL)
                .color(theme::text_muted()),
        );
    }

    if enabled {
        item = item
            .hover(theme::accent_blue_soft())
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut HaltaState, tx: &mut Tx| {
                action(s, tx);
                tx.instant();
            });
    } else {
        item = item.disabled(true);
    }

    item
}

// ---------------------------------------------------------------------------
// Single-Row Compact Traditional Desktop Toolbar
// ---------------------------------------------------------------------------

fn render_toolbar(state: &HaltaState) -> El {
    let active_tool = state.canvas.tool;

    let history_group = row()
        .gap(3.0)
        .center_y()
        .child(
            tb_icon_btn("tb-undo", &icons::COLOR_UNDO, None, false, state.doc.can_undo(), |s, _| {
                if s.doc.undo() {
                    s.on_machine_mutated();
                }
            })
            .label("Desfazer"),
        )
        .child(
            tb_icon_btn("tb-redo", &icons::COLOR_REDO, None, false, state.doc.can_redo(), |s, _| {
                if s.doc.redo() {
                    s.on_machine_mutated();
                }
            })
            .label("Refazer"),
        );

    let tools_group = row()
        .gap(3.0)
        .center_y()
        .child(tool_btn("tool-select", &icons::COLOR_TOOL_SELECT, "Selecionar", active_tool == EditorTool::Select, EditorTool::Select))
        .child(tool_btn("tool-state", &icons::COLOR_TOOL_STATE, "Estado", active_tool == EditorTool::AddState, EditorTool::AddState))
        .child(tool_btn("tool-trans", &icons::COLOR_TOOL_TRANSITION, "Transição", active_tool == EditorTool::AddTransition, EditorTool::AddTransition))
        .child(tool_btn("tool-note", &icons::COLOR_TOOL_NOTE, "Nota", active_tool == EditorTool::AddNote, EditorTool::AddNote))
        .child(tool_btn("tool-del", &icons::COLOR_TOOL_DELETE, "Apagar", active_tool == EditorTool::Delete, EditorTool::Delete));

    let view_group = row()
        .gap(3.0)
        .center_y()
        .child(tb_text_btn("tb-zout", "−", false, |s, tx| {
            s.canvas.zoom_by(1.0 / 1.15);
            s.canvas.apply_camera_tx(tx);
        }))
        .child(
            theme::sunken_input(
                el().key("tb-zpct")
                    .role("button")
                    .label("Redefinir zoom para 100%")
                    .h(25.0)
                    .w(44.0)
                    .center(),
            )
            .hover(theme::chrome_light())
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut HaltaState, tx: &mut Tx| {
                s.canvas.reset_zoom();
                s.canvas.apply_camera_tx(tx);
            })
            .child(
                text("100%")
                    .key("tb-zpct-txt")
                    .live_text(&state.canvas.live_zoom_label)
                    .font(theme::FONT_MONO_SMALL)
                    .color(theme::text_primary()),
            ),
        )
        .child(tb_text_btn("tb-zin", "+", false, |s, tx| {
            s.canvas.zoom_by(1.15);
            s.canvas.apply_camera_tx(tx);
        }))
        .child(tb_icon_btn("tb-fit", &icons::COLOR_ZOOM_FIT, Some("Enquadrar"), false, true, |s, tx| {
            s.canvas.fit_to_machine(&s.doc.machine);
            tx.instant();
        }))
        .child(
            tb_icon_btn(
                "tb-analysis",
                &icons::COLOR_ANALYSIS,
                None,
                state.show_analysis_overlays,
                true,
                |s, _| {
                    s.show_analysis_overlays = !s.show_analysis_overlays;
                },
            )
            .label("Alternar overlays de análise"),
        )
        .child(tb_icon_btn(
            "tb-inspector",
            &icons::COLOR_INSPECTOR,
            Some("Inspetor"),
            state.show_inspector,
            true,
            |s, _| {
                s.show_inspector = !s.show_inspector;
            },
        ));

    // Classic recessed mode switcher well
    let mode_group = theme::sunken_well(
        row()
            .key("halta-mode-switcher")
            .padding(2.0)
            .gap(2.0)
            .center_y(),
    )
    .child(mode_btn(
        "mode-editor",
        "Editor",
        state.mode == AppMode::Editor,
        |s: &mut HaltaState, _| s.mode = AppMode::Editor,
    ))
    .child(mode_btn(
        "mode-sim",
        "Simulador",
        state.mode == AppMode::Simulator,
        |s: &mut HaltaState, _| s.mode = AppMode::Simulator,
    ))
    .child(mode_btn(
        "mode-batch",
        "Multiple Run",
        state.mode == AppMode::MultipleRun,
        |s: &mut HaltaState, _| s.mode = AppMode::MultipleRun,
    ));

    row()
        .key("halta-toolbar")
        .role("toolbar")
        .label("Barra de ferramentas")
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .justify_between()
        .center_y()
        .flex_wrap()
        .fill(theme::toolbar_bottom())
        .gradient(theme::toolbar_top(), theme::toolbar_bottom())
        .border_sides([1.0, 0.0, 0.0, 0.0], theme::bevel_light())
        .child(
            row()
                .gap(6.0)
                .center_y()
                .flex_wrap()
                .child(tools_group)
                .child(theme::v_groove(20.0))
                .child(history_group)
                .child(theme::v_groove(20.0))
                .child(view_group),
        )
        .child(mode_group)
}

// ---------------------------------------------------------------------------
// Classic Recessed Desktop Status Bar
// ---------------------------------------------------------------------------

fn render_status_bar(state: &HaltaState) -> El {
    let name = state.doc.display_name();
    let states = state.doc.machine.state_count();
    let transitions = state.doc.machine.transitions().len();
    let tapes = state.doc.machine.tape_count();

    let (val_text, val_dot, val_fg) = match &state.doc.validation {
        Ok(()) => ("Válida".to_string(), theme::sim_accepted_stroke(), theme::success_fg()),
        Err(err) => (format!("Inválida: {err}"), theme::danger_fg(), theme::danger_fg()),
    };

    let mut left = row()
        .key("status-left")
        .gap(4.0)
        .center_y()
        .child(
            status_pane("status-name-pane")
                .child(
                    text(name)
                        .key("status-name")
                        .font(theme::FONT_MONO_SMALL)
                        .color(theme::text_primary()),
                ),
        )
        .child(
            status_pane("status-counts-pane")
                .child(
                    text(format!(
                        "{states} estado(s) · {transitions} transição(ões) · {tapes} fita(s)"
                    ))
                    .key("status-counts")
                    .font(theme::FONT_SMALL)
                    .color(theme::text_secondary()),
                ),
        )
        .child(
            status_pane("status-valid")
                .role("button")
                .cursor(Cursor::Pointer)
                .hover(theme::hover_bg())
                .on_press(|s: &mut HaltaState| {
                    s.show_inspector = true;
                    s.inspector.tab = InspectorTab::Analysis;
                })
                .child(
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(el().size(7.0, 7.0).radius(4.0).fill(val_dot))
                        .child(text(val_text).font(theme::FONT_SMALL).color(val_fg)),
                ),
        );

    if !state.canvas.show_detail_labels() {
        left = left.child(
            status_pane("status-lod-pill").child(
                text("Labels ocultos (zoom < 48%)")
                    .font(theme::FONT_BADGE)
                    .color(theme::text_secondary()),
            ),
        );
    }

    if let Some((msg, is_err)) = &state.status_notice {
        left = left.child(
            status_pane("status-notice-pane").child(
                text(msg.clone())
                    .key("status-notice")
                    .font(theme::FONT_SMALL)
                    .color(if *is_err {
                        theme::danger_fg()
                    } else {
                        theme::accent_blue()
                    }),
            ),
        );
    }

    row()
        .key("halta-status-bar")
        .w_full()
        .px(6.0)
        .py(3.0)
        .gap(6.0)
        .center_y()
        .fill(theme::chrome_bg())
        .child(left)
}

fn status_pane(key: &'static str) -> El {
    theme::sunken_well(
        el().key(key)
            .h(20.0)
            .px(7.0)
            .center_y(),
    )
}

// ---------------------------------------------------------------------------
// Classic Desktop Dialogs (New Machine / Shortcuts / About)
// ---------------------------------------------------------------------------

fn desktop_dialog_shell(
    backdrop_key: &'static str,
    dialog_key: &'static str,
    title: &'static str,
    width: f32,
    on_close: impl Fn(&mut HaltaState) + Copy + 'static,
    body: El,
) -> El {
    let close_btn = theme::xp_close_surface(
        el().key(format!("{dialog_key}-close"))
            .role("button")
            .label("Fechar diálogo")
            .size(20.0, 20.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(on_close)
            .child(icon(&icons::WINDOW_CLOSE, 11.5).color(rune::Color::srgb(0xFFFFFF))),
    );

    let header = row()
        .w_full()
        .h(28.0)
        .pl(10.0)
        .pr(4.0)
        .justify_between()
        .center_y()
        .fill(theme::titlebar_bottom())
        .gradient(theme::titlebar_top(), theme::titlebar_bottom())
        .border_sides([1.0, 0.0, 0.0, 0.0], theme::titlebar_highlight())
        .child(
            text(title)
                .font(theme::FONT_TITLEBAR)
                .color(theme::titlebar_fg()),
        )
        .child(close_btn);

    let card = col()
        .key(dialog_key)
        .role("dialog")
        .w(width)
        .radius(2.0)
        .fill(theme::chrome_bg())
        .border(1.0, theme::border_strong())
        .box_shadow(Shadow {
            x: 3.0,
            y: 4.0,
            blur: 10.0,
            spread: 0.0,
            color: rune::Color::srgba(0x00000048),
            inset: false,
        })
        .modal(true, on_close)
        .child(header)
        .child(el().w_full().h(1.0).fill(theme::titlebar_border()))
        .child(col().w_full().padding(14.0).gap(12.0).child(body));

    el().key(backdrop_key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(rune::Color::srgba(0x161D2655))
        .child(card)
}

fn render_new_machine_modal(state: &HaltaState) -> El {
    let mut tape_pills = row().gap(6.0).center_y();
    for count in 1..=4 {
        let active = state.new_tape_count == count;
        let base = el()
            .key(format!("new-tapes-{count}"))
            .role("button")
            .size(56.0, 30.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut HaltaState| s.new_tape_count = count)
            .child(
                text(if count == 1 {
                    "1 fita".to_string()
                } else {
                    format!("{count} fitas")
                })
                .font(theme::FONT_LABEL)
                .color(if active {
                    theme::accent_blue()
                } else {
                    theme::text_primary()
                }),
            );
        tape_pills = tape_pills.child(if active {
            theme::pressed_surface(base)
        } else {
            theme::raised_surface(base).hover(theme::chrome_light())
        });
    }

    let body = col()
        .w_full()
        .gap(12.0)
        .child(
            text("Escolha o número de fitas da nova Máquina de Turing:")
                .font(theme::FONT_BODY)
                .color(theme::text_primary()),
        )
        .child(tape_pills)
        .child(theme::h_groove())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(dialog_btn("new-cancel", "Cancelar", false, |s, _| {
                    s.show_new_modal = false;
                }))
                .child(dialog_btn("new-confirm", "Criar Máquina", true, |s, _| {
                    let count = s.new_tape_count;
                    s.create_new_machine(count);
                })),
        );

    desktop_dialog_shell(
        "new-machine-backdrop",
        "new-machine-dialog",
        "Nova Máquina de Turing",
        336.0,
        |s: &mut HaltaState| s.show_new_modal = false,
        body,
    )
}

fn render_preferences_modal(state: &HaltaState) -> El {
    let prefs = state.prefs;
    let pct = prefs
        .zoom_sensitivity_pct
        .clamp(MIN_ZOOM_SENSITIVITY_PCT, MAX_ZOOM_SENSITIVITY_PCT);
    let span = (MAX_ZOOM_SENSITIVITY_PCT - MIN_ZOOM_SENSITIVITY_PCT) as f32;
    let frac = (pct - MIN_ZOOM_SENSITIVITY_PCT) as f32 / span;

    const TRACK_W: f32 = 374.0;
    const THUMB_W: f32 = 14.0;
    let thumb_x = frac * (TRACK_W - THUMB_W);
    let fill_w = (thumb_x + THUMB_W * 0.5).clamp(2.0, TRACK_W - 2.0);

    let slider_track = el()
        .key("prefs-zoom-slider")
        .role("slider")
        .label("Sensibilidade do zoom no scroll")
        .w(TRACK_W)
        .h(22.0)
        .cursor(Cursor::Pointer)
        .on_drag(|s: &mut HaltaState, d: &mut Drag, tx: &mut Tx| {
            let usable = (d.w - THUMB_W).max(1.0);
            let f = ((d.x - THUMB_W * 0.5) / usable).clamp(0.0, 1.0);
            let next = MIN_ZOOM_SENSITIVITY_PCT
                + (f * (MAX_ZOOM_SENSITIVITY_PCT - MIN_ZOOM_SENSITIVITY_PCT) as f32).round() as u8;
            match d.phase {
                Phase::Down | Phase::Move => {
                    if s.prefs.zoom_sensitivity_pct != next {
                        s.prefs.set_zoom_sensitivity_pct(next);
                        tx.instant();
                    }
                }
                Phase::Up => {
                    s.prefs.set_zoom_sensitivity_pct(next);
                    s.prefs.save_persisted();
                    tx.instant();
                }
            }
        })
        .child(
            theme::sunken_input(
                el().absolute(0.0, 8.0)
                    .size(TRACK_W, 6.0)
                    .radius(2.0)
                    .inert(),
            )
            .child(
                el().absolute(1.0, 1.0)
                    .size((fill_w - 1.0).max(0.0), 4.0)
                    .radius(1.0)
                    .fill(theme::accent_blue())
                    .inert(),
            ),
        )
        .child(
            theme::raised_surface(
                el().key("prefs-zoom-thumb")
                    .absolute(thumb_x, 2.0)
                    .size(THUMB_W, 18.0)
                    .center()
                    .inert(),
            )
            .child(
                el().size(2.0, 8.0)
                    .fill(theme::border_strong())
                    .inert(),
            ),
        );

    let sensitivity_card = col()
        .w_full()
        .px(8.0)
        .py(7.0)
        .gap(5.0)
        .radius(2.0)
        .fill(theme::chrome_light())
        .border(1.0, theme::border_light())
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Sensibilidade do zoom no scroll")
                        .font(theme::FONT_SMALL)
                        .color(theme::text_primary()),
                )
                .child(
                    theme::sunken_input(el().h(18.0).px(6.0).center()).child(
                        text(format!("{pct}%"))
                            .key("prefs-zoom-readout")
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::accent_blue()),
                    ),
                ),
        )
        .child(slider_track)
        .child(
            row()
                .w_full()
                .justify_between()
                .child(
                    text("Suave")
                        .font(theme::FONT_BADGE)
                        .color(theme::text_muted()),
                )
                .child(
                    text("Rápido")
                        .font(theme::FONT_BADGE)
                        .color(theme::text_muted()),
                ),
        );

    let zoom_section = col()
        .w_full()
        .gap(6.0)
        .child(prefs_section_label("ZOOM E NAVEGAÇÃO"))
        .child(prefs_toggle_row(
            "prefs-invert-zoom",
            "Inverter direção do zoom no scroll",
            None,
            prefs.invert_zoom_scroll,
            |s: &mut HaltaState| {
                s.update_preferences(|p| p.invert_zoom_scroll = !p.invert_zoom_scroll);
            },
        ))
        .child(sensitivity_card);

    let canvas_section = col()
        .w_full()
        .gap(6.0)
        .child(prefs_section_label("CANVAS"))
        .child(prefs_toggle_row(
            "prefs-lod",
            "Ocultar rótulos em zoom baixo (< 48%)",
            Some("Melhora o desempenho visual em máquinas grandes"),
            prefs.hide_labels_at_low_zoom,
            |s: &mut HaltaState| {
                s.update_preferences(|p| p.hide_labels_at_low_zoom = !p.hide_labels_at_low_zoom);
            },
        ))
        .child(prefs_toggle_row(
            "prefs-autofit",
            "Enquadrar grafo automaticamente ao abrir",
            Some("Ajusta o zoom para exibir toda a máquina ao carregar"),
            prefs.auto_fit_on_open,
            |s: &mut HaltaState| {
                s.update_preferences(|p| p.auto_fit_on_open = !p.auto_fit_on_open);
            },
        ));

    let body = col()
        .w_full()
        .gap(12.0)
        .child(zoom_section)
        .child(theme::h_groove())
        .child(canvas_section)
        .child(theme::h_groove())
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(dialog_btn(
                    "prefs-reset",
                    "Restaurar Padrões",
                    false,
                    |s, _| {
                        s.update_preferences(|p| *p = Preferences::default());
                    },
                ))
                .child(dialog_btn("prefs-close", "Fechar", true, |s, _| {
                    s.show_preferences_modal = false;
                })),
        );

    desktop_dialog_shell(
        "prefs-backdrop",
        "prefs-dialog",
        "Preferências",
        420.0,
        |s: &mut HaltaState| s.show_preferences_modal = false,
        body,
    )
}

fn prefs_section_label(label: &'static str) -> El {
    text(label)
        .font(theme::FONT_BADGE)
        .color(theme::text_muted())
}

fn prefs_toggle_row(
    key: &'static str,
    title: &'static str,
    subtitle: Option<&'static str>,
    checked: bool,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    let checkbox = theme::sunken_input(el().size(14.0, 14.0).center()).child(
        text(if checked { "✓" } else { "" })
            .font(theme::FONT_BADGE)
            .color(theme::accent_blue()),
    );

    let mut label_col = col().grow(1.0).gap(1.0).child(
        text(title)
            .font(theme::FONT_SMALL)
            .color(theme::text_primary()),
    );
    if let Some(sub) = subtitle {
        label_col = label_col.child(
            text(sub)
                .font(theme::FONT_BADGE)
                .color(theme::text_muted()),
        );
    }

    row()
        .key(key)
        .role("switch")
        .checked(checked)
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(9.0)
        .center_y()
        .radius(2.0)
        .fill(theme::chrome_light())
        .border(1.0, theme::border_light())
        .hover(theme::hover_bg())
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(checkbox)
        .child(label_col)
}

fn render_shortcuts_modal() -> El {
    let rows_data = [
        ("Ctrl+N", "Nova Máquina de Turing"),
        ("Ctrl+O", "Abrir arquivo (.halta ou .jff)"),
        ("Ctrl+S / Ctrl+Shift+S", "Salvar / Salvar Como"),
        ("Ctrl+Shift+E", "Exportar como JFLAP (.jff)"),
        ("Ctrl+,", "Abrir Preferências"),
        ("Ctrl+Z / Ctrl+Y", "Desfazer / Refazer"),
        ("V / S / T / N / D", "Selecionar / Estado / Transição / Nota / Apagar"),
        ("Del / Backspace", "Remover elemento selecionado"),
        ("F10", "Avançar um passo na simulação"),
        ("Ctrl++ / Ctrl+- / Ctrl+0", "Zoom + / Zoom − / Redefinir 100%"),
        ("Esc", "Fechar menus ou cancelar transição"),
    ];

    let mut table = col().w_full().gap(4.0);
    for (keys, desc) in rows_data {
        table = table.child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .py(2.0)
                .child(
                    text(keys)
                        .font(theme::FONT_MONO_SMALL)
                        .color(theme::accent_blue()),
                )
                .child(
                    text(desc)
                        .font(theme::FONT_SMALL)
                        .color(theme::text_primary()),
                ),
        );
    }

    let body = col()
        .w_full()
        .gap(12.0)
        .child(theme::sunken_input(col().w_full().padding(10.0).child(table)))
        .child(
            row()
                .w_full()
                .justify_end()
                .child(dialog_btn("shortcuts-ok", "Fechar", true, |s, _| {
                    s.show_shortcuts_modal = false;
                })),
        );

    desktop_dialog_shell(
        "shortcuts-backdrop",
        "shortcuts-dialog",
        "Atalhos de Teclado",
        430.0,
        |s: &mut HaltaState| s.show_shortcuts_modal = false,
        body,
    )
}

fn render_about_modal() -> El {
    let mut header = col().w_full().center().gap(6.0).py(4.0);

    if let Some(px) = icons::halta_wordmark() {
        header = header.child(
            el().key("about-wordmark")
                .size(166.0, 56.0)
                .pixels_fit(px, SurfaceFit::Fit),
        );
    }

    header = header
        .child(
            text("Simulador de Máquinas de Turing")
                .font(theme::FONT_TITLE)
                .color(theme::text_primary()),
        )
        .child(
            text(concat!("Versão ", env!("CARGO_PKG_VERSION")))
                .font(theme::FONT_SMALL)
                .color(theme::text_secondary()),
        );

    let body = col()
        .w_full()
        .gap(12.0)
        .child(header)
        .child(
            theme::sunken_input(
                col().w_full().px(14.0).py(12.0).gap(10.0)
                    .child(
                        text("Simulador e editor interativo de Máquinas de Turing determinísticas, não determinísticas e multi-fita, escrito em Rust com o framework Rune. Oferece depuração passo a passo, análise estática, testes em lote e compatibilidade com arquivos do JFLAP.")
                            .font(theme::FONT_BODY)
                            .color(theme::text_primary())
                            .wrap(),
                    )
                    .child(
                        text("Não decide o problema da parada, mas mostra cada transição, fronteira e fita até você descobrir o motivo.")
                            .font(theme::FONT_BODY)
                            .color(theme::text_secondary())
                            .wrap(),
                    ),
            ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    row()
                        .gap(7.0)
                        .center_y()
                        .child(
                            el().key("about-github-link")
                                .role("link")
                                .label("Abrir repositório do Halta no GitHub")
                                .size(24.0, 24.0)
                                .center()
                                .radius(3.0)
                                .hover(theme::hover_bg())
                                .cursor(Cursor::Pointer)
                                .on_press(|_: &mut HaltaState, tx: &mut Tx| {
                                    let _ = tx.open_url("https://github.com/lucastslv/halta");
                                })
                                .child(icon(&icons::GITHUB, 20.0).color(theme::text_secondary())),
                        )
                        .child(
                            text("Apache-2.0 · © 2026 Lucas Telles da Silva")
                                .font(theme::FONT_SMALL)
                                .color(theme::text_muted()),
                        ),
                )
                .child(dialog_btn("about-ok", "OK", true, |s, _| {
                    s.show_about_modal = false;
                })),
        );

    desktop_dialog_shell(
        "about-backdrop",
        "about-dialog",
        "Sobre o Halta",
        510.0,
        |s: &mut HaltaState| s.show_about_modal = false,
        body,
    )
}

// ---------------------------------------------------------------------------
// Classic Tactile Toolbar & Dialog Controls
// ---------------------------------------------------------------------------

fn tb_icon_btn(
    key: &'static str,
    svg: &'static icons::ColorIcon,
    label: Option<&'static str>,
    active: bool,
    enabled: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let fg = if !enabled {
        theme::text_muted()
    } else if active {
        theme::accent_blue()
    } else {
        theme::text_primary()
    };

    let mut content = row()
        .gap(5.0)
        .center()
        .child(icons::render_color_icon(svg, 16.0, false, enabled));

    if let Some(lbl) = label {
        content = content.child(text(lbl).font(theme::FONT_LABEL).color(fg));
    }

    let mut base = el()
        .key(key)
        .role("button")
        .h(25.0)
        .px(if label.is_some() { 7.0 } else { 5.0 })
        .center()
        .child(content);

    if enabled {
        base = base.cursor(Cursor::Pointer).on_press(action);
    } else {
        base = base.disabled(true);
    }

    if active {
        theme::pressed_surface(base)
    } else if enabled {
        theme::raised_surface(base).hover(theme::chrome_light())
    } else {
        theme::raised_surface(base)
    }
}

fn tb_text_btn(
    key: &'static str,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let fg = if active {
        theme::accent_blue()
    } else {
        theme::text_primary()
    };

    let base = el()
        .key(key)
        .role("button")
        .h(25.0)
        .px(7.0)
        .center()
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(text(label).font(theme::FONT_LABEL).color(fg));

    if active {
        theme::pressed_surface(base)
    } else {
        theme::raised_surface(base).hover(theme::chrome_light())
    }
}

fn mode_btn(
    key: &'static str,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let base = el()
        .key(key)
        .role("button")
        .h(20.0)
        .px(8.0)
        .center()
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(
            text(label)
                .font(theme::FONT_SMALL)
                .color(if active {
                    theme::titlebar_fg()
                } else {
                    theme::text_primary()
                }),
        );

    if active {
        theme::primary_surface(base)
    } else {
        base.radius(2.0).hover(theme::hover_bg())
    }
}

fn dialog_btn(
    key: &'static str,
    label: &'static str,
    primary: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let base = el()
        .key(key)
        .role("button")
        .h(26.0)
        .px(12.0)
        .center()
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(
            text(label)
                .font(theme::FONT_LABEL)
                .color(if primary {
                    theme::titlebar_fg()
                } else {
                    theme::text_primary()
                }),
        );

    if primary {
        theme::primary_surface(base).hover(theme::sim_active_stroke())
    } else {
        theme::raised_surface(base).hover(theme::chrome_light())
    }
}

fn tool_btn(
    key: &'static str,
    svg: &'static icons::ColorIcon,
    label: &'static str,
    active: bool,
    tool: EditorTool,
) -> El {
    tb_icon_btn(key, svg, Some(label), active, true, move |s: &mut HaltaState, _| {
        s.canvas.set_tool(tool);
    })
}

fn render_inspector_resizer() -> El {
    let grip = col()
        .gap(3.0)
        .center()
        .inert()
        .child(el().size(2.0, 2.0).fill(theme::border_strong()))
        .child(el().size(2.0, 2.0).fill(theme::border_strong()))
        .child(el().size(2.0, 2.0).fill(theme::border_strong()))
        .child(el().size(2.0, 2.0).fill(theme::border_strong()));

    el().key("halta-insp-resizer")
        .w(6.0)
        .h_full()
        .center()
        .fill(theme::chrome_bg())
        .border_sides([0.0, 1.0, 0.0, 1.0], theme::border_color())
        .hover(theme::accent_blue_soft())
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut HaltaState, d: &mut Drag, tx: &mut Tx| match d.phase {
            Phase::Down => d.data = s.inspector_width,
            Phase::Move => {
                s.inspector_width = (d.data - d.dx).clamp(240.0, 520.0);
                tx.instant();
            }
            Phase::Up => {}
        })
        .child(grip)
}

fn render_dock_resizer() -> El {
    let grip = row()
        .gap(3.0)
        .center()
        .inert()
        .child(el().size(2.0, 2.0).fill(theme::border_strong()))
        .child(el().size(2.0, 2.0).fill(theme::border_strong()))
        .child(el().size(2.0, 2.0).fill(theme::border_strong()))
        .child(el().size(2.0, 2.0).fill(theme::border_strong()));

    el().key("halta-dock-resizer")
        .w_full()
        .h(6.0)
        .center()
        .fill(theme::chrome_bg())
        .border_sides([1.0, 0.0, 1.0, 0.0], theme::border_color())
        .hover(theme::accent_blue_soft())
        .cursor(Cursor::ResizeRow)
        .on_drag(|s: &mut HaltaState, d: &mut Drag, tx: &mut Tx| match d.phase {
            Phase::Down => d.data = s.dock_height,
            Phase::Move => {
                s.dock_height = (d.data - d.dy).clamp(160.0, 480.0);
                tx.instant();
            }
            Phase::Up => {}
        })
        .child(grip)
}

fn format_jff_export_warnings_pt_br(warnings: &[JffExportWarning]) -> String {
    warnings
        .iter()
        .map(|w| match w {
            JffExportWarning::TooManyTapesForJflap { tape_count } => {
                format!("{tape_count} fitas (JFLAP aceita até 5)")
            }
            JffExportWarning::MultiTapeBuildingBlocks { .. } => {
                "building blocks multi-fita".to_string()
            }
            JffExportWarning::CustomSimulationConfigOmitted => "config. de simulação".to_string(),
            JffExportWarning::TestsOmitted { count } => format!("{count} teste(s)"),
            JffExportWarning::MetadataOmitted => "metadados".to_string(),
            JffExportWarning::ViewOmitted => "câmera".to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}
