//! Pure-Rust Multiple Run (batch execution) state for the Rune GUI.

use halta::turing::{BatchEntry, RunOutcome, SimulationConfig, TuringMachine, run_batch};
use rune::TextEdit;

/// A single editable test case row in the Multiple Run table.
pub struct BatchRow {
    pub id: u64,
    pub inputs: Vec<TextEdit>,
    pub result: Option<BatchEntry>,
}

/// Pure state container for the Multiple Run dock.
pub struct BatchState {
    pub rows: Vec<BatchRow>,
    pub is_running: bool,
    pub last_error: Option<String>,
    next_row_id: u64,
    run_generation: u64,
}

impl BatchState {
    pub fn new(tape_count: usize) -> Self {
        let mut state = Self {
            rows: Vec::new(),
            is_running: false,
            last_error: None,
            next_row_id: 1,
            run_generation: 0,
        };
        for _ in 0..3 {
            state.add_row(tape_count);
        }
        state
    }

    pub fn make_row(&mut self, tape_count: usize, values: &[String]) -> BatchRow {
        let id = self.next_row_id;
        self.next_row_id += 1;
        let count = tape_count.max(1);
        let inputs = (0..count)
            .map(|idx| {
                let initial = values.get(idx).cloned().unwrap_or_default();
                TextEdit::new(initial)
            })
            .collect();
        BatchRow {
            id,
            inputs,
            result: None,
        }
    }

    pub fn set_cases(&mut self, tape_count: usize, cases: &[&[&str]]) {
        self.run_generation += 1;
        self.is_running = false;
        self.last_error = None;
        self.rows.clear();
        for case in cases {
            let vals: Vec<String> = case.iter().map(|s| (*s).to_string()).collect();
            let row = self.make_row(tape_count, &vals);
            self.rows.push(row);
        }
    }

    pub fn on_document_replaced(&mut self, tape_count: usize) {
        self.run_generation += 1;
        self.is_running = false;
        self.last_error = None;
        self.rows.clear();
        for _ in 0..3 {
            self.add_row(tape_count);
        }
    }

    pub fn on_machine_changed(&mut self, tape_count: usize) {
        self.run_generation += 1;
        self.is_running = false;
        let count = tape_count.max(1);
        for row in &mut self.rows {
            row.result = None;
            row.inputs.resize_with(count, || TextEdit::new(""));
        }
        self.last_error = None;
    }

    pub fn add_row(&mut self, tape_count: usize) {
        let row = self.make_row(tape_count, &[]);
        self.rows.push(row);
    }

    pub fn remove_row(&mut self, index: usize) {
        if index < self.rows.len() {
            self.rows.remove(index);
        }
    }

    pub fn clear_results(&mut self) {
        self.run_generation += 1;
        self.is_running = false;
        for row in &mut self.rows {
            row.result = None;
        }
        self.last_error = None;
    }

    pub fn row_values(&self, index: usize) -> Vec<String> {
        self.rows
            .get(index)
            .map(|row| row.inputs.iter().map(|e| e.text.clone()).collect())
            .unwrap_or_default()
    }

    pub fn all_cases(&self) -> Vec<Vec<String>> {
        (0..self.rows.len()).map(|i| self.row_values(i)).collect()
    }

    /// Marks a batch run as started and returns its generation token.
    pub fn begin_run(&mut self) -> u64 {
        self.run_generation += 1;
        self.is_running = true;
        self.last_error = None;
        self.run_generation
    }

    /// Applies the outcome of a batch run if its generation is still current.
    pub fn finish_run(&mut self, generation: u64, outcome: Result<Vec<BatchEntry>, String>) {
        if generation != self.run_generation {
            return;
        }
        self.is_running = false;
        match outcome {
            Ok(entries) => {
                self.last_error = None;
                for (row, entry) in self.rows.iter_mut().zip(entries) {
                    row.result = Some(entry);
                }
            }
            Err(err) => {
                self.last_error = Some(err);
            }
        }
    }

    /// Runs all cases synchronously (used on `wasm32` and in deterministic tests/scenes).
    pub fn run_all_sync(&mut self, machine: &TuringMachine, config: &SimulationConfig) {
        if self.rows.is_empty() {
            return;
        }
        let generation = self.begin_run();
        let cases = self.all_cases();
        let outcome = run_batch(machine, &cases, config).map_err(|e| e.to_string());
        self.finish_run(generation, outcome);
    }

    /// Imports test cases from a plain text / TSV string (one case per line; `\t` separates tapes).
    pub fn import_str(&mut self, tape_count: usize, content: &str) -> usize {
        let count = tape_count.max(1);
        let mut imported = Vec::new();
        for raw_line in content.lines() {
            let line = raw_line.trim_end_matches('\r');
            let mut cols: Vec<String> = if count == 1 {
                vec![line.to_string()]
            } else {
                line.split('\t').map(ToString::to_string).collect()
            };
            cols.resize(count, String::new());
            imported.push(self.make_row(count, &cols));
        }
        let n = imported.len();
        if n > 0 {
            self.run_generation += 1;
            self.is_running = false;
            self.rows = imported;
            self.last_error = None;
        }
        n
    }

    /// Returns `(accepted, rejected, limit_exceeded)` counts across rows that have results.
    pub fn summary_counts(&self) -> (usize, usize, usize) {
        let mut acc = 0;
        let mut rej = 0;
        let mut lim = 0;
        for row in &self.rows {
            if let Some(entry) = &row.result {
                match entry.result.outcome {
                    RunOutcome::Accepted => acc += 1,
                    RunOutcome::Rejected => rej += 1,
                    RunOutcome::LimitExceeded => lim += 1,
                }
            }
        }
        (acc, rej, lim)
    }
}
