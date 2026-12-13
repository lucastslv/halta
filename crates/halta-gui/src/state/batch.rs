//! Pure-Rust Multiple Run (batch execution) state for the Rune GUI,
//! including optional expected outcomes/outputs persisted in `.halta` projects.

use halta::project::{ExpectedOutcome, TestCase};
use halta::turing::{BatchEntry, RunOutcome, SimulationConfig, TuringMachine, run_batch};
use rune::TextEdit;

/// A single editable test case row in the Multiple Run table.
pub struct BatchRow {
    pub id: u64,
    pub name: Option<String>,
    pub comment: Option<String>,
    pub inputs: Vec<TextEdit>,
    pub expected: Option<ExpectedOutcome>,
    pub expected_outputs: Option<Vec<String>>,
    pub result: Option<BatchEntry>,
}

impl BatchRow {
    /// Evaluates whether the row's latest run result matches its expected outcome/outputs.
    /// Returns `None` if no expectation is configured or if the row has not been run yet.
    pub fn assertion_result(&self) -> Option<bool> {
        let entry = self.result.as_ref()?;
        let tc = TestCase {
            name: self.name.clone(),
            comment: self.comment.clone(),
            inputs: self.inputs.iter().map(|e| e.text.clone()).collect(),
            expected: self.expected,
            expected_outputs: self.expected_outputs.clone(),
        };
        tc.check(entry.result.outcome, entry.result.outputs.as_deref())
    }

    /// Returns `true` if this row carries any user data worth saving in a `.halta` project.
    pub fn has_persisted_data(&self) -> bool {
        self.inputs.iter().any(|e| !e.text.is_empty())
            || self.expected.is_some()
            || self.expected_outputs.is_some()
            || self.name.as_deref().is_some_and(|s| !s.trim().is_empty())
            || self
                .comment
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }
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
            name: None,
            comment: None,
            inputs,
            expected: None,
            expected_outputs: None,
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

    /// Populates the table from embedded `.halta` [`TestCase`] entries,
    /// falling back to 3 empty placeholder rows when `cases` is empty.
    pub fn load_test_cases(&mut self, tape_count: usize, cases: &[TestCase]) {
        self.run_generation += 1;
        self.is_running = false;
        self.last_error = None;
        self.rows.clear();
        if cases.is_empty() {
            for _ in 0..3 {
                self.add_row(tape_count);
            }
            return;
        }
        for tc in cases {
            let mut row = self.make_row(tape_count, &tc.inputs);
            row.name = tc.name.clone();
            row.comment = tc.comment.clone();
            row.expected = tc.expected;
            row.expected_outputs = tc.expected_outputs.clone();
            self.rows.push(row);
        }
    }

    /// Exports non-empty/configured rows as [`TestCase`]s for `.halta` serialization.
    pub fn to_test_cases(&self) -> Vec<TestCase> {
        self.rows
            .iter()
            .filter(|r| r.has_persisted_data())
            .map(|r| TestCase {
                name: r.name.clone(),
                comment: r.comment.clone(),
                inputs: r.inputs.iter().map(|e| e.text.clone()).collect(),
                expected: r.expected,
                expected_outputs: r.expected_outputs.clone(),
            })
            .collect()
    }

    /// Cycles a row's expected outcome: `None -> Accepted -> Rejected -> LimitExceeded -> None`.
    pub fn cycle_expected(&mut self, index: usize) {
        if let Some(row) = self.rows.get_mut(index) {
            row.expected = match row.expected {
                None => Some(ExpectedOutcome::Accepted),
                Some(ExpectedOutcome::Accepted) => Some(ExpectedOutcome::Rejected),
                Some(ExpectedOutcome::Rejected) => Some(ExpectedOutcome::LimitExceeded),
                Some(ExpectedOutcome::LimitExceeded) => None,
            };
        }
    }

    pub fn on_document_replaced(&mut self, tape_count: usize) {
        self.load_test_cases(tape_count, &[]);
    }

    pub fn on_machine_changed(&mut self, tape_count: usize) {
        self.run_generation += 1;
        self.is_running = false;
        let count = tape_count.max(1);
        for row in &mut self.rows {
            row.result = None;
            row.inputs.resize_with(count, || TextEdit::new(""));
            if let Some(exp_out) = &mut row.expected_outputs {
                exp_out.resize(count, String::new());
            }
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

    /// Returns `(passed, failed)` counts across rows that have both a result and an expectation.
    pub fn assertion_counts(&self) -> (usize, usize) {
        let mut passed = 0;
        let mut failed = 0;
        for row in &self.rows {
            match row.assertion_result() {
                Some(true) => passed += 1,
                Some(false) => failed += 1,
                None => {}
            }
        }
        (passed, failed)
    }
}
