//! Multiple Run (batch execution) state controller (`Entity<BatchRunnerState>`).

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::{component::input::InputState, *};
use reflap::turing::{BatchEntry, run_batch};

use crate::state::document::{DocumentEvent, DocumentStore};

/// A single editable test case row in the Multiple Run table.
pub struct BatchRow {
    pub inputs: Vec<Entity<InputState>>,
    pub result: Option<BatchEntry>,
}

/// Reactive state for the Multiple Run dock.
pub struct BatchRunnerState {
    doc: Entity<DocumentStore>,
    pub rows: Vec<BatchRow>,
    pub is_running: bool,
    pub last_error: Option<String>,
    _run_task: Option<Task<()>>,
    _doc_sub: Subscription,
}

impl BatchRunnerState {
    pub fn new(doc: Entity<DocumentStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tape_count = doc.read(cx).model.machine.tape_count();
        let rows = vec![
            Self::make_row(tape_count, &[], window, cx),
            Self::make_row(tape_count, &[], window, cx),
            Self::make_row(tape_count, &[], window, cx),
        ];

        let _doc_sub = cx.subscribe_in(&doc, window, |this, _doc, event, window, cx| {
            match event {
                DocumentEvent::DocumentReplaced => {
                    let tapes = this.doc.read(cx).model.machine.tape_count();
                    this.rows = vec![
                        Self::make_row(tapes, &[], window, cx),
                        Self::make_row(tapes, &[], window, cx),
                        Self::make_row(tapes, &[], window, cx),
                    ];
                    this.is_running = false;
                    this.last_error = None;
                    cx.notify();
                }
                DocumentEvent::MachineChanged | DocumentEvent::ConfigChanged => {
                    this.clear_results(cx);
                }
            }
        });

        Self {
            doc,
            rows,
            is_running: false,
            last_error: None,
            _run_task: None,
            _doc_sub,
        }
    }

    fn make_row(
        tape_count: usize,
        values: &[String],
        window: &mut Window,
        cx: &mut App,
    ) -> BatchRow {
        let inputs = (0..tape_count)
            .map(|idx| {
                let initial = values.get(idx).cloned().unwrap_or_default();
                cx.new(|cx| {
                    let mut state = InputState::new(window, cx)
                        .placeholder(format!("Fita {}", idx + 1));
                    if !initial.is_empty() {
                        state = state.default_value(initial);
                    }
                    state
                })
            })
            .collect();
        BatchRow {
            inputs,
            result: None,
        }
    }

    pub fn add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tapes = self.doc.read(cx).model.machine.tape_count();
        self.rows.push(Self::make_row(tapes, &[], window, cx));
        cx.notify();
    }

    pub fn remove_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.rows.len() {
            self.rows.remove(index);
            cx.notify();
        }
    }

    pub fn clear_results(&mut self, cx: &mut Context<Self>) {
        for row in &mut self.rows {
            row.result = None;
        }
        self.last_error = None;
        cx.notify();
    }

    pub fn row_values(&self, index: usize, cx: &App) -> Vec<String> {
        self.rows
            .get(index)
            .map(|row| {
                row.inputs
                    .iter()
                    .map(|inp| inp.read(cx).value().to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Executes all rows on a background thread using `reflap::turing::run_batch`.
    pub fn run_all(&mut self, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let cases: Vec<Vec<String>> = (0..self.rows.len())
            .map(|i| self.row_values(i, cx))
            .collect();
        let (machine, config) = {
            let store = self.doc.read(cx);
            (
                Arc::new(store.model.machine.clone()),
                store.model.sim_config.clone(),
            )
        };

        self.is_running = true;
        self.last_error = None;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_spawn(async move { run_batch(&machine, &cases, &config) })
                .await;

            let _ = this.update(cx, |state, cx| {
                state.is_running = false;
                match outcome {
                    Ok(entries) => {
                        state.last_error = None;
                        for (row, entry) in state.rows.iter_mut().zip(entries) {
                            row.result = Some(entry);
                        }
                    }
                    Err(err) => {
                        state.last_error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        });
        self._run_task = Some(task);
    }

    /// Imports test cases from a plain text or TSV file (one case per line; `\t` separates tapes).
    pub fn import_file(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        let file = File::open(path)
            .map_err(|e| format!("Falha ao abrir '{}': {e}", path.display()))?;
        let reader = BufReader::new(file);
        let tape_count = self.doc.read(cx).model.machine.tape_count();

        let mut imported = Vec::new();
        for line in reader.lines() {
            let line = line.map_err(|e| format!("Erro de leitura: {e}"))?;
            let mut cols: Vec<String> = if tape_count == 1 {
                vec![line]
            } else {
                line.split('\t').map(ToString::to_string).collect()
            };
            cols.resize(tape_count, String::new());
            imported.push(Self::make_row(tape_count, &cols, window, cx));
        }
        let count = imported.len();
        if count > 0 {
            self.rows = imported;
            self.last_error = None;
            cx.notify();
        }
        Ok(count)
    }
}
