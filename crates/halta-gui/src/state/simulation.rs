//! Interactive step-by-step and fast simulation state driven by Rune's single-state model.

use std::collections::HashMap;
use std::sync::Arc;

use halta::turing::{
    ConfigId, ConfigStatus, Configuration, OwnedStepSimulator, RunResult, SimulationConfig,
    StateId, TuringMachine, run_fast,
};
use rune::TextEdit;

/// Pure state driving [`OwnedStepSimulator`], auto-play pacing, fast BFS runs,
/// NDTM frontier actions, and computation trace inspection.
pub struct SimulationState {
    pub tape_inputs: Vec<TextEdit>,
    pub session: Option<OwnedStepSimulator>,
    pub selected_config: Option<ConfigId>,
    pub inspected_trace_step: Option<usize>,
    pub fast_result: Option<RunResult>,
    pub last_error: Option<String>,
    pub is_playing: bool,
    pub step_delay_ms: u64,
    pub next_step_clock: f64,
    pub steps_taken: usize,
    pub tape_scroll_offsets: Vec<isize>,
}

impl SimulationState {
    pub fn new(tape_count: usize) -> Self {
        let count = tape_count.max(1);
        Self {
            tape_inputs: (0..count).map(|_| TextEdit::new("")).collect(),
            session: None,
            selected_config: None,
            inspected_trace_step: None,
            fast_result: None,
            last_error: None,
            is_playing: false,
            step_delay_ms: 400,
            next_step_clock: 0.0,
            steps_taken: 0,
            tape_scroll_offsets: vec![0; count],
        }
    }

    /// Resets active simulation state when a document is replaced or mutated.
    pub fn on_document_replaced(&mut self, new_tape_count: usize) {
        let count = new_tape_count.max(1);
        self.is_playing = false;
        self.session = None;
        self.selected_config = None;
        self.inspected_trace_step = None;
        self.fast_result = None;
        self.last_error = None;
        self.tape_inputs = (0..count).map(|_| TextEdit::new("")).collect();
        self.tape_scroll_offsets = vec![0; count];
    }

    /// Resets active simulation session while keeping tape inputs when topology changes.
    pub fn on_machine_changed(&mut self, new_tape_count: usize) {
        let count = new_tape_count.max(1);
        self.is_playing = false;
        self.session = None;
        self.selected_config = None;
        self.inspected_trace_step = None;
        self.fast_result = None;
        self.last_error = None;
        if self.tape_inputs.len() != count {
            self.tape_inputs = (0..count).map(|_| TextEdit::new("")).collect();
            self.tape_scroll_offsets = vec![0; count];
        }
    }

    /// Pre-populates tape input strings (useful for demos and headless scenes).
    pub fn set_inputs(&mut self, values: &[&str]) {
        for (idx, edit) in self.tape_inputs.iter_mut().enumerate() {
            let text = values.get(idx).copied().unwrap_or("");
            *edit = TextEdit::new(text);
        }
    }

    /// Reads the current input strings for all tapes.
    pub fn current_inputs(&self) -> Vec<String> {
        self.tape_inputs.iter().map(|e| e.text.clone()).collect()
    }

    /// Starts a new [`OwnedStepSimulator`] snapshot from `machine` and current inputs.
    pub fn start_or_reset(&mut self, machine: &TuringMachine, sim_config: &SimulationConfig) {
        self.is_playing = false;
        self.fast_result = None;
        self.inspected_trace_step = None;
        self.steps_taken = 0;
        self.reset_tape_scrolls();

        let inputs = self.current_inputs();
        match OwnedStepSimulator::new(Arc::new(machine.clone()), &inputs, sim_config.clone()) {
            Ok(sim) => {
                self.selected_config = sim.frontier().first().map(|c| c.id);
                self.session = Some(sim);
                self.last_error = None;
            }
            Err(err) => {
                self.session = None;
                self.selected_config = None;
                self.last_error = Some(err.to_string());
            }
        }
    }

    /// Executes a single step across all active frontier configurations.
    /// Automatically initializes the session if none is active yet.
    /// Returns `true` if the simulation can continue stepping.
    pub fn step_once(&mut self, machine: &TuringMachine, sim_config: &SimulationConfig) -> bool {
        if self.session.is_none() {
            self.start_or_reset(machine, sim_config);
            return self.session.is_some();
        }
        self.inspected_trace_step = None;

        let step_outcome = {
            let Some(sim) = self.session.as_mut() else {
                return false;
            };
            sim.try_step()
                .map(|processed| (processed, sim.active_count(), sim.has_accepted()))
        };

        match step_outcome {
            Ok((processed, active_count, has_accepted)) => {
                if processed > 0 {
                    self.steps_taken += 1;
                }
                self.last_error = None;
                self.reconcile_selected_config();
                self.reset_tape_scrolls();
                processed > 0 && active_count > 0 && !has_accepted
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
                self.is_playing = false;
                false
            }
        }
    }

    /// Runs `run_fast` (BFS) on the current inputs and populates the result & trace.
    pub fn run_fast_now(&mut self, machine: &TuringMachine, sim_config: &SimulationConfig) {
        self.is_playing = false;
        self.inspected_trace_step = None;
        self.reset_tape_scrolls();

        let inputs = self.current_inputs();
        match run_fast(machine, &inputs, sim_config) {
            Ok(result) => {
                self.last_error = None;
                self.session = None;
                self.selected_config = None;
                if !result.trace.is_empty() {
                    self.inspected_trace_step = Some(result.trace.len() - 1);
                }
                self.fast_result = Some(result);
            }
            Err(err) => {
                self.fast_result = None;
                self.last_error = Some(err.to_string());
            }
        }
    }

    /// Toggles automatic step-by-step playback using Rune's logical clock.
    pub fn toggle_play(
        &mut self,
        machine: &TuringMachine,
        sim_config: &SimulationConfig,
        clock: f64,
    ) {
        if self.is_playing {
            self.is_playing = false;
            return;
        }
        if self.session.is_none() {
            self.start_or_reset(machine, sim_config);
            if self.session.is_none() {
                return;
            }
        }
        self.is_playing = true;
        self.next_step_clock = clock + (self.step_delay_ms as f64 / 1000.0);
    }

    pub fn set_step_delay_ms(&mut self, ms: u64) {
        self.step_delay_ms = ms.clamp(40, 3000);
    }

    pub fn freeze(&mut self, id: ConfigId) {
        if let Some(sim) = self.session.as_mut() {
            sim.freeze(id);
        }
    }

    pub fn thaw(&mut self, id: ConfigId) {
        if let Some(sim) = self.session.as_mut() {
            sim.thaw(id);
        }
    }

    pub fn remove_config(&mut self, id: ConfigId) {
        if let Some(sim) = self.session.as_mut()
            && sim.remove(id)
        {
            self.reconcile_selected_config();
        }
    }

    pub fn select_config(&mut self, id: ConfigId) {
        self.selected_config = Some(id);
        self.inspected_trace_step = None;
        self.reset_tape_scrolls();
    }

    pub fn inspect_trace_step(&mut self, step: Option<usize>) {
        self.inspected_trace_step = step;
        self.reset_tape_scrolls();
    }

    pub fn scroll_tape(&mut self, tape_idx: usize, delta: isize) {
        if let Some(offset) = self.tape_scroll_offsets.get_mut(tape_idx) {
            *offset += delta;
        }
    }

    pub fn center_tape(&mut self, tape_idx: usize) {
        if let Some(offset) = self.tape_scroll_offsets.get_mut(tape_idx) {
            *offset = 0;
        }
    }

    fn reset_tape_scrolls(&mut self) {
        self.tape_scroll_offsets.fill(0);
    }

    /// Returns the computation trace for the currently selected frontier configuration
    /// or the accepted fast-run trace.
    pub fn current_trace(&self) -> Vec<&Configuration> {
        if let Some(sim) = &self.session
            && let Some(cfg_id) = self.selected_config
        {
            return sim.trace(cfg_id).unwrap_or_default();
        }
        if let Some(fast) = &self.fast_result {
            return fast.trace.iter().collect();
        }
        Vec::new()
    }

    /// Returns the single configuration currently displayed on the tape strip & highlighted.
    pub fn displayed_configuration(&self) -> Option<&Configuration> {
        if let Some(step) = self.inspected_trace_step {
            let trace = self.current_trace();
            if let Some(&cfg) = trace.get(step) {
                return Some(cfg);
            }
        }
        if let Some(sim) = &self.session {
            if let Some(id) = self.selected_config
                && let Some(cfg) = sim.config(id)
            {
                return Some(cfg);
            }
            return sim.frontier().into_iter().next();
        }
        self.fast_result.as_ref().and_then(|r| r.trace.last())
    }

    /// Map of state IDs to their simulation highlight status for the graph canvas.
    pub fn state_highlights(&self) -> HashMap<StateId, ConfigStatus> {
        let mut map = HashMap::new();
        if let Some(step) = self.inspected_trace_step {
            let trace = self.current_trace();
            if let Some(&cfg) = trace.get(step) {
                if cfg.is_at_root() {
                    map.insert(cfg.state, cfg.status);
                }
                return map;
            }
        }
        if let Some(sim) = &self.session {
            for cfg in sim.frontier() {
                if cfg.is_at_root() {
                    map.entry(cfg.state)
                        .and_modify(|existing| {
                            if status_priority(cfg.status) > status_priority(*existing) {
                                *existing = cfg.status;
                            }
                        })
                        .or_insert(cfg.status);
                }
            }
        } else if let Some(fast) = &self.fast_result
            && let Some(last) = fast.trace.last()
            && last.is_at_root()
        {
            map.insert(last.state, last.status);
        }
        map
    }

    /// Transition index that produced the currently displayed configuration.
    pub fn highlighted_transition(&self) -> Option<usize> {
        self.displayed_configuration()
            .and_then(|cfg| cfg.last_transition)
    }

    fn reconcile_selected_config(&mut self) {
        let Some(sim) = &self.session else {
            self.selected_config = None;
            return;
        };
        let frontier = sim.frontier();
        if frontier.is_empty() {
            self.selected_config = None;
            return;
        }
        if let Some(sel) = self.selected_config {
            if frontier.iter().any(|c| c.id == sel) {
                return;
            }
            if let Some(child) = frontier.iter().find(|c| c.parent == Some(sel)) {
                self.selected_config = Some(child.id);
                return;
            }
        }
        self.selected_config = frontier
            .iter()
            .max_by_key(|c| status_priority(c.status))
            .map(|c| c.id);
    }
}

fn status_priority(status: ConfigStatus) -> u8 {
    match status {
        ConfigStatus::Accepted => 4,
        ConfigStatus::Active => 3,
        ConfigStatus::Frozen => 2,
        ConfigStatus::Rejected => 1,
    }
}
