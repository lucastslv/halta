//! Interactive step-by-step and fast simulation controller (`Entity<SimulationController>`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{component::input::InputState, *};
use reflap::turing::{
    ConfigId, ConfigStatus, Configuration, OwnedStepSimulator, RunResult, StateId, run_fast,
};

use crate::state::document::{DocumentEvent, DocumentStore};

/// Interactive controller driving [`OwnedStepSimulator`], auto-play timer,
/// fast BFS runs, NDTM frontier actions, and trace inspection.
pub struct SimulationController {
    doc: Entity<DocumentStore>,
    pub tape_inputs: Vec<Entity<InputState>>,
    pub session: Option<OwnedStepSimulator>,
    pub selected_config: Option<ConfigId>,
    pub inspected_trace_step: Option<usize>,
    pub fast_result: Option<RunResult>,
    pub last_error: Option<String>,
    pub is_playing: bool,
    pub step_delay_ms: u64,
    pub tape_scroll_offsets: Vec<isize>,
    play_task: Option<Task<()>>,
    _doc_sub: Subscription,
}

impl SimulationController {
    pub fn new(doc: Entity<DocumentStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tape_count = doc.read(cx).model.machine.tape_count();
        let tape_inputs = build_tape_inputs(tape_count, window, cx);
        let _doc_sub = cx.subscribe_in(&doc, window, |this, _doc, event, window, cx| {
            match event {
                DocumentEvent::DocumentReplaced => {
                    this.stop_play(cx);
                    this.session = None;
                    this.selected_config = None;
                    this.inspected_trace_step = None;
                    this.fast_result = None;
                    this.last_error = None;
                    let new_tapes = this.doc.read(cx).model.machine.tape_count();
                    this.tape_inputs = build_tape_inputs(new_tapes, window, cx);
                    this.tape_scroll_offsets = vec![0; new_tapes];
                    cx.notify();
                }
                DocumentEvent::MachineChanged | DocumentEvent::ConfigChanged => {
                    this.stop_play(cx);
                    this.session = None;
                    this.selected_config = None;
                    this.inspected_trace_step = None;
                    this.fast_result = None;
                    this.last_error = None;
                    let new_tapes = this.doc.read(cx).model.machine.tape_count();
                    if this.tape_inputs.len() != new_tapes {
                        this.tape_inputs = build_tape_inputs(new_tapes, window, cx);
                        this.tape_scroll_offsets = vec![0; new_tapes];
                    }
                    cx.notify();
                }
            }
        });

        Self {
            doc,
            tape_inputs,
            session: None,
            selected_config: None,
            inspected_trace_step: None,
            fast_result: None,
            last_error: None,
            is_playing: false,
            step_delay_ms: 400,
            tape_scroll_offsets: vec![0; tape_count],
            play_task: None,
            _doc_sub,
        }
    }

    /// Reads the current input strings for all tapes.
    pub fn current_inputs(&self, cx: &App) -> Vec<String> {
        self.tape_inputs
            .iter()
            .map(|input| input.read(cx).value().to_string())
            .collect()
    }

    /// Populates the input fields (e.g., from Multiple Run "Depurar") and starts a fresh session.
    pub fn load_inputs_and_start(
        &mut self,
        values: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tape_count = self.doc.read(cx).model.machine.tape_count();
        if self.tape_inputs.len() != tape_count {
            self.tape_inputs = build_tape_inputs(tape_count, window, cx);
            self.tape_scroll_offsets = vec![0; tape_count];
        }
        for (idx, input_entity) in self.tape_inputs.iter().enumerate() {
            let text = values.get(idx).cloned().unwrap_or_default();
            input_entity.update(cx, |state, cx| {
                state.set_value(text, window, cx);
            });
        }
        self.start_or_reset(cx);
    }

    /// Starts a new [`OwnedStepSimulator`] snapshot from the current machine and inputs.
    pub fn start_or_reset(&mut self, cx: &mut Context<Self>) {
        self.stop_play(cx);
        self.fast_result = None;
        self.inspected_trace_step = None;
        self.reset_tape_scrolls();

        let inputs = self.current_inputs(cx);
        let (machine, sim_config) = {
            let store = self.doc.read(cx);
            (
                Arc::new(store.model.machine.clone()),
                store.model.sim_config.clone(),
            )
        };

        match OwnedStepSimulator::new(machine, &inputs, sim_config) {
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
        cx.notify();
    }

    /// Executes a single step across all active frontier configurations.
    /// Automatically initializes the session if none is active yet.
    pub fn step_once(&mut self, cx: &mut Context<Self>) -> bool {
        if self.session.is_none() {
            self.start_or_reset(cx);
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
                self.last_error = None;
                self.reconcile_selected_config();
                self.reset_tape_scrolls();
                let should_continue = processed > 0 && active_count > 0 && !has_accepted;
                cx.notify();
                should_continue
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
                self.stop_play(cx);
                cx.notify();
                false
            }
        }
    }

    /// Runs `run_fast` (BFS) on the current inputs and populates the result & trace.
    pub fn run_fast_now(&mut self, cx: &mut Context<Self>) {
        self.stop_play(cx);
        self.inspected_trace_step = None;
        self.reset_tape_scrolls();

        let inputs = self.current_inputs(cx);
        let (machine, sim_config) = {
            let store = self.doc.read(cx);
            (store.model.machine.clone(), store.model.sim_config.clone())
        };

        match run_fast(&machine, &inputs, &sim_config) {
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
        cx.notify();
    }

    /// Toggles automatic step-by-step playback using GPUI's async timer.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.is_playing {
            self.stop_play(cx);
            return;
        }
        if self.session.is_none() {
            self.start_or_reset(cx);
            if self.session.is_none() {
                return;
            }
        }
        self.is_playing = true;
        self.play_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let delay = match this.read_with(cx, |s, _| (s.is_playing, s.step_delay_ms)) {
                    Ok((true, ms)) => ms,
                    _ => break,
                };
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;

                let keep_going = this
                    .update(cx, |s, cx| {
                        if !s.is_playing {
                            return false;
                        }
                        let cont = s.step_once(cx);
                        if !cont {
                            s.is_playing = false;
                            s.play_task = None;
                            cx.notify();
                        }
                        cont
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub fn stop_play(&mut self, cx: &mut Context<Self>) {
        self.is_playing = false;
        self.play_task = None;
        cx.notify();
    }

    pub fn set_step_delay_ms(&mut self, ms: u64, cx: &mut Context<Self>) {
        self.step_delay_ms = ms.clamp(40, 3000);
        cx.notify();
    }

    pub fn freeze(&mut self, id: ConfigId, cx: &mut Context<Self>) {
        if let Some(sim) = self.session.as_mut()
            && sim.freeze(id) {
                cx.notify();
            }
    }

    pub fn thaw(&mut self, id: ConfigId, cx: &mut Context<Self>) {
        if let Some(sim) = self.session.as_mut()
            && sim.thaw(id) {
                cx.notify();
            }
    }

    pub fn remove_config(&mut self, id: ConfigId, cx: &mut Context<Self>) {
        if let Some(sim) = self.session.as_mut()
            && sim.remove(id) {
                self.reconcile_selected_config();
                cx.notify();
            }
    }

    pub fn select_config(&mut self, id: ConfigId, cx: &mut Context<Self>) {
        self.selected_config = Some(id);
        self.inspected_trace_step = None;
        self.reset_tape_scrolls();
        cx.notify();
    }

    pub fn inspect_trace_step(&mut self, step: Option<usize>, cx: &mut Context<Self>) {
        self.inspected_trace_step = step;
        self.reset_tape_scrolls();
        cx.notify();
    }

    pub fn scroll_tape(&mut self, tape_idx: usize, delta: isize, cx: &mut Context<Self>) {
        if let Some(offset) = self.tape_scroll_offsets.get_mut(tape_idx) {
            *offset += delta;
            cx.notify();
        }
    }

    pub fn center_tape(&mut self, tape_idx: usize, cx: &mut Context<Self>) {
        if let Some(offset) = self.tape_scroll_offsets.get_mut(tape_idx) {
            *offset = 0;
            cx.notify();
        }
    }

    fn reset_tape_scrolls(&mut self) {
        self.tape_scroll_offsets.fill(0);
    }

    /// Returns the computation trace for the currently selected frontier configuration
    /// or the accepted fast-run trace.
    pub fn current_trace(&self) -> Vec<&Configuration> {
        if let Some(sim) = &self.session
            && let Some(cfg_id) = self.selected_config {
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
                && let Some(cfg) = sim.config(id) {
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
                && last.is_at_root() {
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
        // Keep current selection if it is still on the frontier.
        if let Some(sel) = self.selected_config {
            if frontier.iter().any(|c| c.id == sel) {
                return;
            }
            // Follow direct child of previously selected config when stepping forward.
            if let Some(child) = frontier.iter().find(|c| c.parent == Some(sel)) {
                self.selected_config = Some(child.id);
                return;
            }
        }
        // Prefer Accepted > Active > Frozen > Rejected.
        let best = frontier
            .iter()
            .max_by_key(|c| status_priority(c.status))
            .map(|c| c.id);
        self.selected_config = best;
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

fn build_tape_inputs(
    tape_count: usize,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Entity<InputState>> {
    (0..tape_count)
        .map(|idx| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(format!("Entrada da fita {} (vazio = □)", idx + 1))
            })
        })
        .collect()
}
