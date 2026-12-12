//! Main Halta shell (`HaltaState` + `view` + `poll` + `on_key`):
//! academic light JFLAP toolbar, interactive vector graph canvas, collapsible
//! step-by-step simulator dock, cross-platform Open/Save/Drop `.jff`, built-in
//! examples menu, New Machine modal, and status bar.

use std::path::PathBuf;
use std::sync::mpsc;

use halta::turing::{BatchEntry, run_batch};
use rune::{
    Cursor, Drag, El, FileDialogOptions, FileHandle, Key, KeyEvent, Phase, Tx, WakeKey, Waker,
    col, el, row, text,
};

use crate::canvas::view::{CanvasState, EditorTool, Selection, graph_canvas_view};
use crate::state::batch::BatchState;
use crate::state::document::DocumentModel;
use crate::state::simulation::SimulationState;
use crate::theme;
use crate::views::batch_dock::batch_dock_view;
use crate::views::inspector::{InspectorState, InspectorTab, inspector_panel_view};
use crate::views::simulator_dock::simulator_dock_view;

pub const PLAY_WAKE_KEY: WakeKey = WakeKey::new(1);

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

pub enum IoEvent {
    Loaded {
        name: String,
        disk_path: Option<PathBuf>,
        result: Result<String, String>,
    },
    Saved {
        name: String,
        disk_path: Option<PathBuf>,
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
    pub mode: AppMode,
    pub show_inspector: bool,
    pub inspector_width: f32,
    pub dock_height: f32,
    pub show_analysis_overlays: bool,
    pub show_new_modal: bool,
    pub show_examples_menu: bool,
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
        let mut canvas = CanvasState::default();
        canvas.canvas_size = crate::canvas::geometry::Vec2::new(960.0, 740.0);
        canvas.fit_to_machine(&doc.machine);
        canvas.needs_initial_fit = true;
        let inspector = InspectorState::new(&doc);
        Self {
            doc,
            saved_disk_path: None,
            sim: SimulationState::new(tape_count),
            batch: BatchState::new(tape_count),
            canvas,
            inspector,
            mode: AppMode::Editor,
            show_inspector: true,
            inspector_width: 310.0,
            dock_height: 250.0,
            show_analysis_overlays: true,
            show_new_modal: false,
            show_examples_menu: false,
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

    pub fn replace_document(&mut self, next: DocumentModel) {
        self.replace_document_with_disk_path(next, None);
    }

    pub fn replace_document_with_disk_path(
        &mut self,
        next: DocumentModel,
        disk_path: Option<PathBuf>,
    ) {
        let tapes = next.machine.tape_count();
        self.doc = next;
        self.saved_disk_path = disk_path;
        self.sim.on_document_replaced(tapes);
        self.batch.on_document_replaced(tapes);
        self.canvas.on_document_replaced();
        self.canvas.fit_to_machine(&self.doc.machine);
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

    /// Selects a newly created transition and opens the Inspector tab for immediate editing.
    pub fn select_new_transition(&mut self, idx: usize) {
        self.canvas.selection = Selection::Transition(idx);
        self.show_inspector = true;
        self.inspector.tab = InspectorTab::Inspector;
        self.inspector
            .sync_for_selection(&self.doc, Selection::Transition(idx), true);
    }

    pub fn load_example(&mut self, filename: &str, xml: &str, sample_inputs: &[&str]) {
        self.show_examples_menu = false;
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
        let opts = FileDialogOptions {
            title: "Abrir Máquina de Turing (.jff)".to_string(),
            filters: vec![("JFLAP (.jff)".to_string(), vec!["jff".to_string(), "xml".to_string()])],
            ..FileDialogOptions::default()
        };
        tx.pick_file(opts, |s: &mut HaltaState, res, _| match res {
            Ok(Some(handle)) => s.spawn_read_jff(handle),
            Ok(None) => {}
            Err(err) => s.set_notice(format!("Erro ao abrir diálogo: {err}"), true),
        });
    }

    /// Saves directly to the current on-disk path on desktop when known;
    /// otherwise (new document, built-in example, or web) opens Save As.
    pub fn save_document(&mut self, tx: &mut Tx) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self.saved_disk_path.clone() {
            let xml = match self.doc.to_xml_string() {
                Ok(xml) => xml,
                Err(err) => {
                    self.set_notice(format!("Erro ao serializar .jff: {err}"), true);
                    return;
                }
            };
            if self.waker.is_some() {
                self.spawn_write_jff(FileHandle::from_path(path), xml);
            } else {
                match self.doc.save_to_file(&path) {
                    Ok(()) => {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("maquina.jff");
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
        let suggested = self
            .doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("maquina.jff")
            .to_string();
        let directory = self
            .saved_disk_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let xml = match self.doc.to_xml_string() {
            Ok(xml) => xml,
            Err(err) => {
                self.set_notice(format!("Erro ao serializar .jff: {err}"), true);
                return;
            }
        };
        let opts = FileDialogOptions {
            title: "Salvar Como (.jff)".to_string(),
            directory,
            file_name: Some(suggested),
            filters: vec![("JFLAP (.jff)".to_string(), vec!["jff".to_string()])],
            ..FileDialogOptions::default()
        };
        tx.pick_save_file(opts, move |s: &mut HaltaState, res, _| match res {
            Ok(Some(handle)) => s.spawn_write_jff(handle, xml),
            Ok(None) => {}
            Err(err) => s.set_notice(format!("Erro ao abrir diálogo de salvamento: {err}"), true),
        });
    }

    pub fn spawn_read_jff(&self, handle: FileHandle) {
        let name = handle.name().to_string();
        let disk_path = handle.path().map(|p| p.to_path_buf());
        let tx = self.io_tx.clone();
        let waker = self.waker.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = rune::task::spawn("halta-read-jff", move || {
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

    pub fn spawn_write_jff(&self, handle: FileHandle, xml: String) {
        let name = handle.name().to_string();
        let disk_path = handle.path().map(|p| p.to_path_buf());
        let tx = self.io_tx.clone();
        let waker = self.waker.clone();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = rune::task::spawn("halta-write-jff", move || {
                let result = handle.write_bytes(xml.as_bytes()).map_err(|e| e.to_string());
                let _ = tx.send(IoEvent::Saved {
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
                let result = handle.write(xml.as_bytes()).await.map_err(|e| e.to_string());
                let _ = tx.send(IoEvent::Saved {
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
            // Headless runtime without a live waker executes synchronously so tests observe
            // immediate results without spinning background threads.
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
                Ok(xml) => {
                    let display_path = disk_path.clone().or_else(|| Some(PathBuf::from(&name)));
                    match DocumentModel::from_xml_str(&xml, display_path) {
                        Ok(model) => {
                            s.replace_document_with_disk_path(model, disk_path);
                            s.set_notice(format!("Aberto: {name}"), false);
                        }
                        Err(err) => {
                            s.set_notice(format!("Erro ao abrir .jff: {err}"), true);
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
                result,
            } => match result {
                Ok(()) => {
                    let saved_path = disk_path.clone().or_else(|| Some(PathBuf::from(&name)));
                    if disk_path.is_some() {
                        s.saved_disk_path = disk_path;
                    }
                    s.doc.mark_saved(saved_path);
                    s.set_notice(format!("Salvo: {name}"), false);
                }
                Err(err) => {
                    s.set_notice(format!("Erro ao salvar '{name}': {err}"), true);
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

    changed
}

/// Global & canvas keyboard shortcut handler.
pub fn on_key(s: &mut HaltaState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Escape => {
            if s.show_new_modal || s.show_examples_menu || s.canvas.context_menu.is_some() {
                s.show_new_modal = false;
                s.show_examples_menu = false;
                s.canvas.context_menu = None;
                return true;
            }
            s.canvas.pending_transition_from = None;
            return false;
        }
        Key::Function(10) => {
            s.mode = AppMode::Simulator;
            s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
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
        Key::Command('s') => {
            s.save_document(tx);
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
pub fn view(state: &HaltaState, _cx: &mut rune::Cx<HaltaState>) -> El {
    let mut top_row = row()
        .key("halta-top-row")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            el().key("halta-canvas-slot")
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(graph_canvas_view(state)),
        );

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

    let mut root = col()
        .key("halta-root")
        .w_full()
        .h_full()
        .fill(theme::canvas_bg())
        .accepts_extensions(&["jff", "xml"])
        .on_drop_file_handles(|s: &mut HaltaState, handles, _| {
            if let Some(first) = handles.first() {
                s.spawn_read_jff(first.clone());
            }
        })
        .child(render_toolbar(state))
        .child(el().w_full().h(1.0).fill(theme::border_color()))
        .child(workspace)
        .child(el().w_full().h(1.0).fill(theme::border_color()))
        .child(render_status_bar(state));

    if state.show_examples_menu {
        root = root.child(render_examples_menu());
    }

    if state.show_new_modal {
        root = root.child(render_new_machine_modal(state));
    }

    root
}

fn render_toolbar(state: &HaltaState) -> El {
    let active_tool = state.canvas.tool;

    let file_group = row()
        .gap(4.0)
        .center_y()
        .child(tb_btn("tb-new", "Novo", false, |s: &mut HaltaState, _| {
            s.show_new_modal = true;
            s.show_examples_menu = false;
        }))
        .child(tb_btn("tb-open", "Abrir", false, |s: &mut HaltaState, tx| {
            s.show_examples_menu = false;
            s.open_file_dialog(tx);
        }))
        .child(tb_btn("tb-save", "Salvar", false, |s: &mut HaltaState, tx| {
            s.show_examples_menu = false;
            s.save_document(tx);
        }))
        .child(tb_btn("tb-save-as", "Salvar Como", false, |s: &mut HaltaState, tx| {
            s.show_examples_menu = false;
            s.save_as_file_dialog(tx);
        }))
        .child(tb_btn(
            "tb-examples",
            "Exemplos ▾",
            state.show_examples_menu,
            |s: &mut HaltaState, _| {
                s.show_examples_menu = !s.show_examples_menu;
            },
        ));

    let tools_group = row()
        .gap(4.0)
        .center_y()
        .child(tool_btn("tool-select", "Selecionar (V)", active_tool == EditorTool::Select, EditorTool::Select))
        .child(tool_btn("tool-state", "Estado (S)", active_tool == EditorTool::AddState, EditorTool::AddState))
        .child(tool_btn("tool-trans", "Transição (T)", active_tool == EditorTool::AddTransition, EditorTool::AddTransition))
        .child(tool_btn("tool-note", "Nota (N)", active_tool == EditorTool::AddNote, EditorTool::AddNote))
        .child(tool_btn("tool-del", "Apagar (D)", active_tool == EditorTool::Delete, EditorTool::Delete));

    let history_group = row()
        .gap(4.0)
        .center_y()
        .child(
            tb_btn("tb-undo", "Desfazer", false, |s: &mut HaltaState, _| {
                if s.doc.undo() {
                    s.on_machine_mutated();
                }
            })
            .disabled(!state.doc.can_undo()),
        )
        .child(
            tb_btn("tb-redo", "Refazer", false, |s: &mut HaltaState, _| {
                if s.doc.redo() {
                    s.on_machine_mutated();
                }
            })
            .disabled(!state.doc.can_redo()),
        );

    let view_group = row()
        .gap(4.0)
        .center_y()
        .child(tb_btn("tb-zout", "−", false, |s: &mut HaltaState, tx| {
            s.canvas.zoom_by(1.0 / 1.15);
            s.canvas.apply_camera_tx(tx);
        }))
        .child(
            el().key("tb-zpct")
                .role("button")
                .h(26.0)
                .w(46.0)
                .center()
                .radius(4.0)
                .fill(theme::panel_bg())
                .border(1.0, theme::border_color())
                .hover(theme::hover_bg())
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
        .child(tb_btn("tb-zin", "+", false, |s: &mut HaltaState, tx| {
            s.canvas.zoom_by(1.15);
            s.canvas.apply_camera_tx(tx);
        }))
        .child(tb_btn("tb-fit", "Enquadrar", false, |s: &mut HaltaState, tx| {
            s.canvas.fit_to_machine(&s.doc.machine);
            tx.instant();
        }))
        .child(tb_btn(
            "tb-analysis",
            "Análise",
            state.show_analysis_overlays,
            |s: &mut HaltaState, _| {
                s.show_analysis_overlays = !s.show_analysis_overlays;
            },
        ))
        .child(tb_btn(
            "tb-inspector",
            "Inspetor",
            state.show_inspector,
            |s: &mut HaltaState, _| {
                s.show_inspector = !s.show_inspector;
            },
        ));

    let mode_group = row()
        .gap(4.0)
        .center_y()
        .child(tb_btn(
            "mode-editor",
            "Editor",
            state.mode == AppMode::Editor,
            |s: &mut HaltaState, _| s.mode = AppMode::Editor,
        ))
        .child(tb_btn(
            "mode-sim",
            "Simulador",
            state.mode == AppMode::Simulator,
            |s: &mut HaltaState, _| s.mode = AppMode::Simulator,
        ))
        .child(tb_btn(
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
        .px(10.0)
        .py(6.0)
        .gap(8.0)
        .justify_between()
        .center_y()
        .flex_wrap()
        .fill(theme::chrome_bg())
        .child(
            row()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(file_group)
                .child(tb_divider())
                .child(tools_group)
                .child(tb_divider())
                .child(history_group),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(view_group)
                .child(tb_divider())
                .child(mode_group),
        )
}

fn render_status_bar(state: &HaltaState) -> El {
    let name = state.doc.display_name();
    let states = state.doc.machine.state_count();
    let transitions = state.doc.machine.transitions().len();
    let tapes = state.doc.machine.tape_count();

    let (val_text, val_bg, val_fg) = match &state.doc.validation {
        Ok(()) => ("Válida".to_string(), theme::success_bg(), theme::success_fg()),
        Err(err) => (format!("Inválida: {err}"), theme::danger_bg(), theme::danger_fg()),
    };

    let mut left = row()
        .key("status-left")
        .gap(10.0)
        .center_y()
        .child(
            text(name)
                .key("status-name")
                .font(theme::FONT_MONO_SMALL)
                .color(theme::text_primary()),
        )
        .child(
            text(format!(
                "{states} estado(s) · {transitions} transição(ões) · {tapes} fita(s)"
            ))
            .key("status-counts")
            .font(theme::FONT_SMALL)
            .color(theme::text_secondary()),
        )
        .child(
            el().key("status-valid")
                .role("button")
                .px(6.0)
                .py(2.0)
                .radius(4.0)
                .fill(val_bg)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut HaltaState| {
                    s.show_inspector = true;
                    s.inspector.tab = InspectorTab::Analysis;
                })
                .child(text(val_text).font(theme::FONT_BADGE).color(val_fg)),
        );

    if !state.canvas.show_detail_labels() {
        left = left.child(
            el().key("status-lod-pill")
                .px(6.0)
                .py(2.0)
                .radius(4.0)
                .fill(theme::subtle_bg())
                .border(1.0, theme::border_color())
                .child(
                    text("Labels ocultos (zoom < 48%)")
                        .font(theme::FONT_BADGE)
                        .color(theme::text_secondary()),
                ),
        );
    }

    if let Some((msg, is_err)) = &state.status_notice {
        left = left.child(
            text(msg.clone())
                .key("status-notice")
                .font(theme::FONT_SMALL)
                .color(if *is_err {
                    theme::danger_fg()
                } else {
                    theme::accent_blue()
                }),
        );
    }

    row()
        .key("halta-status-bar")
        .w_full()
        .px(12.0)
        .py(5.0)
        .justify_between()
        .center_y()
        .fill(theme::chrome_bg())
        .child(left)
        .child(
            text("Arraste .jff para abrir · Roda do mouse = zoom · Botão direito = menu")
                .font(theme::FONT_BADGE)
                .color(theme::text_muted()),
        )
}

fn render_examples_menu() -> El {
    col()
        .key("examples-menu")
        .role("menu")
        .absolute(172.0, 38.0)
        .w(230.0)
        .padding(4.0)
        .gap(2.0)
        .radius(6.0)
        .fill(theme::panel_bg())
        .border(1.0, theme::border_color())
        .modal(true, |s: &mut HaltaState| s.show_examples_menu = false)
        .child(example_item("ex-anbn", "aⁿbⁿ (1 fita)", "tm_1tape_anbn.jff", EXAMPLE_ANBN, &["aabb"]))
        .child(example_item("ex-2tape", "Cópia (2 fitas)", "tm_2tape_copy.jff", EXAMPLE_2TAPE_COPY, &["101", ""]))
        .child(example_item("ex-3tape", "Soma unária (3 fitas)", "tm_3tape_add.jff", EXAMPLE_3TAPE_ADD, &["11", "111", ""]))
        .child(example_item("ex-ndtm", "Não-determinística (NDTM)", "tm_1tape_ndtm.jff", EXAMPLE_NDTM, &["ab"]))
        .child(example_item("ex-pat", "Padrões e variáveis", "tm_1tape_patterns.jff", EXAMPLE_PATTERNS, &["ab"]))
}

fn example_item(
    key: &'static str,
    label: &'static str,
    filename: &'static str,
    xml: &'static str,
    sample_inputs: &'static [&'static str],
) -> El {
    el().key(key)
        .role("menuitem")
        .w_full()
        .h(28.0)
        .px(10.0)
        .center_y()
        .radius(4.0)
        .hover(theme::hover_bg())
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut HaltaState| s.load_example(filename, xml, sample_inputs))
        .child(text(label).font(theme::FONT_LABEL).color(theme::text_primary()))
}

fn render_new_machine_modal(state: &HaltaState) -> El {
    let mut tape_pills = row().gap(8.0).center_y();
    for count in 1..=4 {
        let active = state.new_tape_count == count;
        tape_pills = tape_pills.child(
            el().key(format!("new-tapes-{count}"))
                .role("button")
                .size(48.0, 32.0)
                .center()
                .radius(6.0)
                .fill(if active {
                    theme::accent_blue()
                } else {
                    theme::subtle_bg()
                })
                .border(
                    1.0,
                    if active {
                        theme::accent_blue()
                    } else {
                        theme::border_color()
                    },
                )
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut HaltaState| s.new_tape_count = count)
                .child(
                    text(format!("{count}"))
                        .font(theme::FONT_TITLE)
                        .color(if active {
                            theme::panel_bg()
                        } else {
                            theme::text_primary()
                        }),
                ),
        );
    }

    let card = col()
        .key("new-machine-dialog")
        .role("dialog")
        .w(320.0)
        .padding(18.0)
        .gap(14.0)
        .radius(8.0)
        .fill(theme::panel_bg())
        .border(1.0, theme::border_color())
        .modal(true, |s: &mut HaltaState| s.show_new_modal = false)
        .child(
            text("Nova Máquina de Turing")
                .font(theme::FONT_TITLE)
                .color(theme::text_primary()),
        )
        .child(
            text("Número de fitas:")
                .font(theme::FONT_LABEL)
                .color(theme::text_secondary()),
        )
        .child(tape_pills)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_between()
                .child(tb_btn("new-cancel", "Cancelar", false, |s: &mut HaltaState, _| {
                    s.show_new_modal = false;
                }))
                .child(tb_btn("new-confirm", "Criar Máquina", true, |s: &mut HaltaState, _| {
                    let count = s.new_tape_count;
                    s.create_new_machine(count);
                })),
        );

    el().key("new-machine-backdrop")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(rune::Color::srgba(0x0F172A55))
        .child(card)
}

fn tb_btn(
    key: &'static str,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .h(26.0)
        .px(8.0)
        .center()
        .radius(4.0)
        .fill(if active {
            theme::accent_blue()
        } else {
            theme::panel_bg()
        })
        .border(
            1.0,
            if active {
                theme::accent_blue()
            } else {
                theme::border_color()
            },
        )
        .hover(if active {
            theme::sim_active_stroke()
        } else {
            theme::hover_bg()
        })
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(
            text(label)
                .font(theme::FONT_LABEL)
                .color(if active {
                    theme::panel_bg()
                } else {
                    theme::text_primary()
                }),
        )
}

fn tool_btn(key: &'static str, label: &'static str, active: bool, tool: EditorTool) -> El {
    tb_btn(key, label, active, move |s: &mut HaltaState, _| {
        s.canvas.set_tool(tool);
    })
}

fn tb_divider() -> El {
    el().size(1.0, 18.0).fill(theme::border_color())
}

fn render_inspector_resizer() -> El {
    el().key("halta-insp-resizer")
        .w(5.0)
        .h_full()
        .center()
        .fill(theme::chrome_bg())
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
        .child(el().w(1.0).h_full().fill(theme::border_color()).inert())
}

fn render_dock_resizer() -> El {
    el().key("halta-dock-resizer")
        .w_full()
        .h(5.0)
        .center()
        .fill(theme::chrome_bg())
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
        .child(el().w_full().h(1.0).fill(theme::border_color()).inert())
}
