//! Unified deterministic and non-deterministic Turing Machine simulation engine.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::turing::config::{SimulationConfig, ValidationError, validate_machine};
use crate::turing::machine::{StateId, Transition, TuringMachine};
use crate::turing::pattern::ReadPattern;
use crate::turing::tape::Tape;

/// Index identifying a configuration in a simulation arena.
pub type ConfigId = usize;

/// Execution status of a configuration in [`StepSimulator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfigStatus {
    Active,
    Accepted,
    Rejected,
    Frozen,
}

/// Instantaneous configuration (node in the computation tree).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Configuration {
    pub id: ConfigId,
    /// Enclosing Building Block state IDs from root downwards (empty at root level).
    pub stack: Vec<StateId>,
    pub state: StateId,
    pub tapes: Vec<Tape>,
    /// Branch-scoped variable bindings.
    pub vars: BTreeMap<char, char>,
    pub parent: Option<ConfigId>,
    /// Index into the root machine's `transitions()` that produced this configuration, if any.
    pub last_transition: Option<usize>,
    pub step_index: usize,
    pub status: ConfigStatus,
}

impl Configuration {
    /// Extracts transducer outputs from all tapes in order.
    pub fn outputs(&self) -> Vec<String> {
        self.tapes.iter().map(Tape::output).collect()
    }

    /// Returns `true` when this configuration is at the root machine level.
    pub fn is_at_root(&self) -> bool {
        self.stack.is_empty()
    }
}

/// Final outcome of a [`run_fast`] execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunOutcome {
    Accepted,
    Rejected,
    LimitExceeded,
}

/// Complete result of a [`run_fast`] simulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    pub outcome: RunOutcome,
    pub steps: usize,
    pub configurations_generated: usize,
    /// Tape outputs when `outcome == RunOutcome::Accepted`.
    pub outputs: Option<Vec<String>>,
    /// Full path `[C_0, ..., C_final]` when `outcome == RunOutcome::Accepted`.
    pub trace: Vec<Configuration>,
}

/// Result of a single case executed via [`run_batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchEntry {
    pub inputs: Vec<String>,
    pub result: RunResult,
}

struct Successor {
    stack: Vec<StateId>,
    state: StateId,
    tapes: Vec<Tape>,
    vars: BTreeMap<char, char>,
    last_transition: Option<usize>,
}

fn resolve_machine<'a>(root: &'a TuringMachine, stack: &[StateId]) -> &'a TuringMachine {
    let mut current = root;
    for &block_id in stack {
        current = current
            .state(block_id)
            .and_then(|s| s.inner_machine.as_deref())
            .expect("call stack must reference existing non-empty building blocks");
    }
    current
}

fn select_matching_transitions<'a>(
    machine: &'a TuringMachine,
    state: StateId,
    tapes: &[Tape],
    vars: &BTreeMap<char, char>,
    sim_config: &SimulationConfig,
) -> Result<Vec<(usize, &'a Transition)>, ValidationError> {
    let mut specific: Vec<(usize, &Transition)> = Vec::new();
    let mut negated: Vec<(usize, &Transition)> = Vec::new();

    for (idx, transition) in machine
        .transitions()
        .iter()
        .enumerate()
        .filter(|(_, t)| t.from == state)
    {
        for op in &transition.operations {
            if let ReadPattern::Assign { candidates, .. } = &op.read
                && let Some(&conflict) = candidates.iter().find(|c| vars.contains_key(c))
            {
                return Err(ValidationError::BoundVariableUsedAsLiteral { variable: conflict });
            }
        }

        let all_match = transition
            .operations
            .iter()
            .enumerate()
            .all(|(i, op)| op.read.matches(tapes[i].read()));

        if !all_match {
            continue;
        }

        let has_negation = transition
            .operations
            .iter()
            .any(|op| op.read.is_negation());
        if sim_config.negation_else_priority && has_negation {
            negated.push((idx, transition));
        } else {
            specific.push((idx, transition));
        }
    }

    Ok(if !specific.is_empty() {
        specific
    } else {
        negated
    })
}

/// Computes all successor configurations from `config` in one step.
///
/// Handles Building Blocks automatically:
/// - If the current state embeds a non-empty sub-machine, descends recursively to its
///   inner initial state.
/// - Otherwise, matches outgoing transitions at the current level; if none match while
///   inside a sub-machine, ascends to the parent block state and retries up to the root.
fn expand_configuration(
    root: &TuringMachine,
    config: &Configuration,
    sim_config: &SimulationConfig,
) -> Result<Vec<Successor>, ValidationError> {
    let current_machine = resolve_machine(root, &config.stack);

    // Automatic descent into non-empty Building Block sub-machines.
    if current_machine
        .state(config.state)
        .is_some_and(crate::turing::machine::State::has_inner_states)
    {
        let mut next_stack = config.stack.clone();
        let mut next_state = config.state;
        let mut sub = current_machine;

        while let Some(state_obj) = sub.state(next_state)
            && state_obj.has_inner_states()
        {
            let inner = state_obj
                .inner_machine
                .as_deref()
                .expect("has_inner_states guarantees inner_machine is Some");
            let inner_init =
                inner
                    .initial_state()
                    .ok_or(ValidationError::MissingSubMachineInitialState {
                        block_state: next_state,
                    })?;
            next_stack.push(next_state);
            next_state = inner_init;
            sub = inner;
        }

        return Ok(vec![Successor {
            stack: next_stack,
            state: next_state,
            tapes: config.tapes.clone(),
            vars: config.vars.clone(),
            last_transition: None,
        }]);
    }

    // Match transitions at the current level, ascending out of blocks if none match.
    let mut probe_stack = config.stack.clone();
    let mut probe_state = config.state;

    loop {
        let probe_machine = resolve_machine(root, &probe_stack);
        let selected = select_matching_transitions(
            probe_machine,
            probe_state,
            &config.tapes,
            &config.vars,
            sim_config,
        )?;

        if !selected.is_empty() {
            let mut successors = Vec::with_capacity(selected.len());
            for (transition_idx, transition) in selected {
                let mut next_tapes = config.tapes.clone();
                let mut next_vars = config.vars.clone();
                let current_symbols: Vec<char> = next_tapes.iter().map(Tape::read).collect();

                for (i, op) in transition.operations.iter().enumerate() {
                    if let ReadPattern::Assign { var, .. } = op.read {
                        next_vars.insert(var, current_symbols[i]);
                    }
                }

                // Block transitions read without modifying the tape or moving the head.
                if !transition.is_block_transition {
                    for (i, op) in transition.operations.iter().enumerate() {
                        let written = op.write.resolve_with_vars(current_symbols[i], &next_vars);
                        next_tapes[i].write(written);
                        next_tapes[i].move_head(op.direction);
                    }
                }

                successors.push(Successor {
                    stack: probe_stack.clone(),
                    state: transition.to,
                    tapes: next_tapes,
                    vars: next_vars,
                    last_transition: probe_stack.is_empty().then_some(transition_idx),
                });
            }
            return Ok(successors);
        }

        match probe_stack.pop() {
            Some(parent_block) => probe_state = parent_block,
            None => return Ok(Vec::new()),
        }
    }
}

fn reconstruct_trace(arena: &[Configuration], mut current: ConfigId) -> Vec<Configuration> {
    let mut trace = Vec::new();
    loop {
        let cfg = &arena[current];
        trace.push(cfg.clone());
        match cfg.parent {
            Some(parent_id) => current = parent_id,
            None => break,
        }
    }
    trace.reverse();
    trace
}

#[derive(Debug, Clone)]
struct StepCore {
    config: SimulationConfig,
    initial_inputs: Vec<String>,
    arena: Vec<Configuration>,
    frontier: Vec<ConfigId>,
}

impl StepCore {
    fn new<S: AsRef<str>>(
        machine: &TuringMachine,
        inputs: &[S],
        config: SimulationConfig,
    ) -> Result<Self, ValidationError> {
        validate_machine(machine, &config, Some(inputs.len()))?;
        let initial_inputs: Vec<String> = inputs.iter().map(|s| s.as_ref().to_string()).collect();
        let mut core = Self {
            config,
            initial_inputs,
            arena: Vec::new(),
            frontier: Vec::new(),
        };
        core.reset(machine);
        Ok(core)
    }

    fn reset(&mut self, machine: &TuringMachine) {
        self.arena.clear();
        self.frontier.clear();

        let initial_state = machine
            .initial_state()
            .expect("validated machine must have an initial state");
        let tapes = self.initial_inputs.iter().map(|s| Tape::new(s)).collect();
        let status = if self.config.accept_by_final_state && machine.is_final(initial_state) {
            ConfigStatus::Accepted
        } else {
            ConfigStatus::Active
        };

        self.arena.push(Configuration {
            id: 0,
            stack: Vec::new(),
            state: initial_state,
            tapes,
            vars: BTreeMap::new(),
            parent: None,
            last_transition: None,
            step_index: 0,
            status,
        });
        self.frontier.push(0);
    }

    fn try_step(&mut self, machine: &TuringMachine) -> Result<usize, ValidationError> {
        let current_frontier = std::mem::take(&mut self.frontier);
        let mut next_frontier = Vec::with_capacity(current_frontier.len());
        let mut processed = 0;

        for (idx, &id) in current_frontier.iter().enumerate() {
            if self.arena[id].status != ConfigStatus::Active {
                next_frontier.push(id);
                continue;
            }

            let successors = match expand_configuration(machine, &self.arena[id], &self.config) {
                Ok(succ) => succ,
                Err(err) => {
                    next_frontier.extend_from_slice(&current_frontier[idx..]);
                    self.frontier = next_frontier;
                    return Err(err);
                }
            };

            processed += 1;
            if successors.is_empty() {
                self.arena[id].status = if self.config.accept_by_halting {
                    ConfigStatus::Accepted
                } else {
                    ConfigStatus::Rejected
                };
                next_frontier.push(id);
                continue;
            }

            let next_step_index = self.arena[id].step_index + 1;
            for succ in successors {
                let next_id = self.arena.len();
                let status = if self.config.accept_by_final_state
                    && succ.stack.is_empty()
                    && machine.is_final(succ.state)
                {
                    ConfigStatus::Accepted
                } else {
                    ConfigStatus::Active
                };
                self.arena.push(Configuration {
                    id: next_id,
                    stack: succ.stack,
                    state: succ.state,
                    tapes: succ.tapes,
                    vars: succ.vars,
                    parent: Some(id),
                    last_transition: succ.last_transition,
                    step_index: next_step_index,
                    status,
                });
                next_frontier.push(next_id);
            }
        }

        self.frontier = next_frontier;
        Ok(processed)
    }

    fn step_by_block(&mut self, machine: &TuringMachine) -> Result<usize, ValidationError> {
        let mut steps_taken = 0;

        while steps_taken < self.config.max_steps {
            let processed = self.try_step(machine)?;
            if processed == 0 {
                break;
            }
            steps_taken += 1;

            let any_active_inside_block = self.frontier.iter().any(|&id| {
                let cfg = &self.arena[id];
                cfg.status == ConfigStatus::Active && !cfg.is_at_root()
            });
            if !any_active_inside_block {
                break;
            }
        }

        Ok(steps_taken)
    }

    fn freeze(&mut self, id: ConfigId) -> bool {
        if let Some(cfg) = self.arena.get_mut(id)
            && cfg.status == ConfigStatus::Active
        {
            cfg.status = ConfigStatus::Frozen;
            return true;
        }
        false
    }

    fn thaw(&mut self, id: ConfigId) -> bool {
        if let Some(cfg) = self.arena.get_mut(id)
            && cfg.status == ConfigStatus::Frozen
        {
            cfg.status = ConfigStatus::Active;
            return true;
        }
        false
    }

    fn remove(&mut self, id: ConfigId) -> bool {
        let before = self.frontier.len();
        self.frontier.retain(|&entry| entry != id);
        self.frontier.len() != before
    }

    fn frontier(&self) -> Vec<&Configuration> {
        self.frontier.iter().map(|&id| &self.arena[id]).collect()
    }

    fn active_count(&self) -> usize {
        self.frontier
            .iter()
            .filter(|&&id| self.arena[id].status == ConfigStatus::Active)
            .count()
    }

    fn accepted_configurations(&self) -> Vec<&Configuration> {
        self.frontier
            .iter()
            .filter_map(|&id| {
                let cfg = &self.arena[id];
                (cfg.status == ConfigStatus::Accepted).then_some(cfg)
            })
            .collect()
    }

    fn has_accepted(&self) -> bool {
        self.frontier
            .iter()
            .any(|&id| self.arena[id].status == ConfigStatus::Accepted)
    }

    fn config(&self, id: ConfigId) -> Option<&Configuration> {
        self.arena.get(id)
    }

    fn configurations_generated(&self) -> usize {
        self.arena.len()
    }

    fn trace(&self, id: ConfigId) -> Option<Vec<&Configuration>> {
        if id >= self.arena.len() {
            return None;
        }
        let mut chain = Vec::new();
        let mut cursor = Some(id);
        while let Some(curr) = cursor {
            let cfg = &self.arena[curr];
            chain.push(cfg);
            cursor = cfg.parent;
        }
        chain.reverse();
        Some(chain)
    }
}

/// Interactive step-by-step Turing Machine simulator supporting branching,
/// freezing/thawing, removal, reset, and full ancestor trace reconstruction.
#[derive(Debug, Clone)]
pub struct StepSimulator<'a> {
    machine: &'a TuringMachine,
    core: StepCore,
}

impl<'a> StepSimulator<'a> {
    /// Creates a new step-by-step simulator after validating the machine and inputs.
    pub fn new<S: AsRef<str>>(
        machine: &'a TuringMachine,
        inputs: &[S],
        config: SimulationConfig,
    ) -> Result<Self, ValidationError> {
        let core = StepCore::new(machine, inputs, config)?;
        Ok(Self { machine, core })
    }

    /// Resets the simulator back to the initial configuration `C_0`.
    pub fn reset(&mut self) {
        self.core.reset(self.machine);
    }

    /// Advances all `Active` configurations in the frontier by 1 step.
    ///
    /// `Frozen`, `Accepted`, and `Rejected` configurations remain untouched.
    /// Returns the number of active configurations processed in this step.
    ///
    /// # Panics
    /// Panics if a runtime validation error (such as reusing a bound variable as a literal
    /// candidate in `}`) occurs. Use [`Self::try_step`] to handle such errors explicitly.
    pub fn step(&mut self) -> usize {
        self.try_step()
            .expect("step failed due to runtime validation error")
    }

    /// Fallible version of [`Self::step`] returning any runtime [`ValidationError`].
    pub fn try_step(&mut self) -> Result<usize, ValidationError> {
        self.core.try_step(self.machine)
    }

    /// Executes steps continuously until all active configurations return to root level
    /// (or halt/accept, or reach `config.max_steps`).
    ///
    /// Returns the number of steps executed.
    pub fn step_by_block(&mut self) -> Result<usize, ValidationError> {
        self.core.step_by_block(self.machine)
    }

    /// Freezes an `Active` configuration so subsequent `step()` calls ignore it.
    pub fn freeze(&mut self, id: ConfigId) -> bool {
        self.core.freeze(id)
    }

    /// Thaws a `Frozen` configuration back to `Active`.
    pub fn thaw(&mut self, id: ConfigId) -> bool {
        self.core.thaw(id)
    }

    /// Removes a configuration from the current frontier.
    pub fn remove(&mut self, id: ConfigId) -> bool {
        self.core.remove(id)
    }

    /// Returns all configurations currently on the frontier.
    pub fn frontier(&self) -> Vec<&Configuration> {
        self.core.frontier()
    }

    /// Returns the number of `Active` configurations on the frontier.
    pub fn active_count(&self) -> usize {
        self.core.active_count()
    }

    /// Returns all `Accepted` configurations currently on the frontier.
    pub fn accepted_configurations(&self) -> Vec<&Configuration> {
        self.core.accepted_configurations()
    }

    /// Returns `true` if any configuration on the frontier has been accepted.
    pub fn has_accepted(&self) -> bool {
        self.core.has_accepted()
    }

    /// Looks up any generated configuration by ID.
    pub fn config(&self, id: ConfigId) -> Option<&Configuration> {
        self.core.config(id)
    }

    /// Total number of configurations generated so far (including `C_0`).
    pub fn configurations_generated(&self) -> usize {
        self.core.configurations_generated()
    }

    /// Reconstructs the full computation trace `[C_0, ..., C_id]`.
    pub fn trace(&self, id: ConfigId) -> Option<Vec<&Configuration>> {
        self.core.trace(id)
    }
}

/// `'static` interactive step-by-step simulator owning an immutable snapshot of a
/// [`TuringMachine`] via [`Arc`]. Ideal for UI frameworks (such as GPUI) where state
/// entities must be `'static`.
#[derive(Debug, Clone)]
pub struct OwnedStepSimulator {
    machine: Arc<TuringMachine>,
    core: StepCore,
}

impl OwnedStepSimulator {
    /// Creates a new owned step-by-step simulator after validating the machine and inputs.
    pub fn new<S: AsRef<str>>(
        machine: Arc<TuringMachine>,
        inputs: &[S],
        config: SimulationConfig,
    ) -> Result<Self, ValidationError> {
        let core = StepCore::new(&machine, inputs, config)?;
        Ok(Self { machine, core })
    }

    /// Returns the immutable machine snapshot associated with this simulation session.
    pub fn machine(&self) -> &TuringMachine {
        &self.machine
    }

    /// Returns the simulation configuration used by this session.
    pub const fn sim_config(&self) -> &SimulationConfig {
        &self.core.config
    }

    /// Resets the simulator back to the initial configuration `C_0`.
    pub fn reset(&mut self) {
        self.core.reset(&self.machine);
    }

    /// Advances all `Active` configurations in the frontier by 1 step.
    pub fn try_step(&mut self) -> Result<usize, ValidationError> {
        self.core.try_step(&self.machine)
    }

    /// Executes steps continuously until all active configurations return to root level.
    pub fn step_by_block(&mut self) -> Result<usize, ValidationError> {
        self.core.step_by_block(&self.machine)
    }

    /// Freezes an `Active` configuration so subsequent steps ignore it.
    pub fn freeze(&mut self, id: ConfigId) -> bool {
        self.core.freeze(id)
    }

    /// Thaws a `Frozen` configuration back to `Active`.
    pub fn thaw(&mut self, id: ConfigId) -> bool {
        self.core.thaw(id)
    }

    /// Removes a configuration from the current frontier.
    pub fn remove(&mut self, id: ConfigId) -> bool {
        self.core.remove(id)
    }

    /// Returns all configurations currently on the frontier.
    pub fn frontier(&self) -> Vec<&Configuration> {
        self.core.frontier()
    }

    /// Returns the number of `Active` configurations on the frontier.
    pub fn active_count(&self) -> usize {
        self.core.active_count()
    }

    /// Returns all `Accepted` configurations currently on the frontier.
    pub fn accepted_configurations(&self) -> Vec<&Configuration> {
        self.core.accepted_configurations()
    }

    /// Returns `true` if any configuration on the frontier has been accepted.
    pub fn has_accepted(&self) -> bool {
        self.core.has_accepted()
    }

    /// Looks up any generated configuration by ID.
    pub fn config(&self, id: ConfigId) -> Option<&Configuration> {
        self.core.config(id)
    }

    /// Total number of configurations generated so far (including `C_0`).
    pub fn configurations_generated(&self) -> usize {
        self.core.configurations_generated()
    }

    /// Reconstructs the full computation trace `[C_0, ..., C_id]`.
    pub fn trace(&self, id: ConfigId) -> Option<Vec<&Configuration>> {
        self.core.trace(id)
    }
}

/// Runs a complete breadth-first search (BFS) from the initial configuration.
///
/// BFS guarantees finding a finite accepting computation path in non-deterministic
/// machines even when other branches diverge indefinitely.
pub fn run_fast<S: AsRef<str>>(
    machine: &TuringMachine,
    inputs: &[S],
    config: &SimulationConfig,
) -> Result<RunResult, ValidationError> {
    validate_machine(machine, config, Some(inputs.len()))?;

    let initial_state = machine
        .initial_state()
        .expect("validated machine must have an initial state");
    let initial_tapes: Vec<Tape> = inputs.iter().map(|s| Tape::new(s.as_ref())).collect();

    let mut arena = Vec::new();
    arena.push(Configuration {
        id: 0,
        stack: Vec::new(),
        state: initial_state,
        tapes: initial_tapes,
        vars: BTreeMap::new(),
        parent: None,
        last_transition: None,
        step_index: 0,
        status: ConfigStatus::Active,
    });

    let mut visited = HashSet::new();
    if config.deduplicate_visited {
        visited.insert((
            arena[0].stack.clone(),
            arena[0].state,
            arena[0].tapes.clone(),
            arena[0].vars.clone(),
        ));
    }

    let mut queue = VecDeque::new();
    queue.push_back(0usize);

    let mut max_step_seen = 0usize;
    let mut limit_hit = false;

    while let Some(id) = queue.pop_front() {
        let step_index = arena[id].step_index;
        max_step_seen = max_step_seen.max(step_index);

        // Only root-level final states accept the global machine.
        if config.accept_by_final_state
            && arena[id].is_at_root()
            && machine.is_final(arena[id].state)
        {
            arena[id].status = ConfigStatus::Accepted;
            let outputs = arena[id].outputs();
            let trace = reconstruct_trace(&arena, id);
            return Ok(RunResult {
                outcome: RunOutcome::Accepted,
                steps: step_index,
                configurations_generated: arena.len(),
                outputs: Some(outputs),
                trace,
            });
        }

        let successors = expand_configuration(machine, &arena[id], config)?;
        if successors.is_empty() {
            if config.accept_by_halting {
                arena[id].status = ConfigStatus::Accepted;
                let outputs = arena[id].outputs();
                let trace = reconstruct_trace(&arena, id);
                return Ok(RunResult {
                    outcome: RunOutcome::Accepted,
                    steps: step_index,
                    configurations_generated: arena.len(),
                    outputs: Some(outputs),
                    trace,
                });
            }
            arena[id].status = ConfigStatus::Rejected;
            continue;
        }

        if step_index >= config.max_steps {
            limit_hit = true;
            continue;
        }

        for succ in successors {
            if config.deduplicate_visited
                && !visited.insert((
                    succ.stack.clone(),
                    succ.state,
                    succ.tapes.clone(),
                    succ.vars.clone(),
                ))
            {
                continue;
            }

            if arena.len() >= config.max_configurations {
                limit_hit = true;
                break;
            }

            let next_id = arena.len();
            arena.push(Configuration {
                id: next_id,
                stack: succ.stack,
                state: succ.state,
                tapes: succ.tapes,
                vars: succ.vars,
                parent: Some(id),
                last_transition: succ.last_transition,
                step_index: step_index + 1,
                status: ConfigStatus::Active,
            });
            queue.push_back(next_id);
        }
    }

    let outcome = if limit_hit {
        RunOutcome::LimitExceeded
    } else {
        RunOutcome::Rejected
    };

    Ok(RunResult {
        outcome,
        steps: max_step_seen,
        configurations_generated: arena.len(),
        outputs: None,
        trace: Vec::new(),
    })
}

/// Executes multiple input cases independently via [`run_fast`].
pub fn run_batch<S: AsRef<str>>(
    machine: &TuringMachine,
    cases: &[Vec<S>],
    config: &SimulationConfig,
) -> Result<Vec<BatchEntry>, ValidationError> {
    validate_machine(machine, config, None)?;

    let mut entries = Vec::with_capacity(cases.len());
    for case in cases {
        let result = run_fast(machine, case, config)?;
        let inputs = case.iter().map(|s| s.as_ref().to_string()).collect();
        entries.push(BatchEntry { inputs, result });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turing::machine::{TapeOperation, Transition};
    use crate::turing::pattern::{ReadPattern, WriteAction};
    use crate::turing::tape::{BLANK, Direction};

    #[test]
    fn initial_state_already_final_accepts_in_zero_steps() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q0).unwrap();

        let cfg = SimulationConfig::default();
        let fast = run_fast(&tm, &["abc"], &cfg).unwrap();
        assert_eq!(fast.outcome, RunOutcome::Accepted);
        assert_eq!(fast.steps, 0);
        assert_eq!(fast.outputs, Some(vec!["abc".to_string()]));
        assert_eq!(fast.trace.len(), 1);

        let step = StepSimulator::new(&tm, &["abc"], cfg).unwrap();
        assert!(step.has_accepted());
        assert_eq!(step.active_count(), 0);
    }

    #[test]
    fn accept_by_halting_and_both_flags_disabled() {
        // Machine without final states that halts after 3 steps on "aaa".
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_transition(Transition::new(
            q0,
            q0,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('b'),
                Direction::Right,
            )],
        ))
        .unwrap();

        let halt_cfg = SimulationConfig {
            accept_by_final_state: false,
            accept_by_halting: true,
            ..SimulationConfig::default()
        };
        let res = run_fast(&tm, &["aaa"], &halt_cfg).unwrap();
        assert_eq!(res.outcome, RunOutcome::Accepted);
        assert_eq!(res.steps, 3);

        let none_cfg = SimulationConfig {
            accept_by_final_state: false,
            accept_by_halting: false,
            ..SimulationConfig::default()
        };
        let rejected = run_fast(&tm, &["aaa"], &none_cfg).unwrap();
        assert_eq!(rejected.outcome, RunOutcome::Rejected);
    }

    #[test]
    fn infinite_loop_returns_limit_exceeded() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_transition(Transition::new(
            q0,
            q0,
            vec![TapeOperation::new(
                ReadPattern::Exact(BLANK),
                WriteAction::Literal(BLANK),
                Direction::Right,
            )],
        ))
        .unwrap();

        let cfg = SimulationConfig {
            max_steps: 100,
            ..SimulationConfig::default()
        };
        let res = run_fast(&tm, &[""], &cfg).unwrap();
        assert_eq!(res.outcome, RunOutcome::LimitExceeded);
        assert!(res.steps <= 100);

        let halt_cfg = SimulationConfig {
            accept_by_final_state: false,
            accept_by_halting: true,
            max_steps: 50,
            ..SimulationConfig::default()
        };
        let res_halt = run_fast(&tm, &[""], &halt_cfg).unwrap();
        assert_eq!(res_halt.outcome, RunOutcome::LimitExceeded);
        assert!(res_halt.steps <= 50);
    }

    #[test]
    fn bfs_finds_accepting_branch_despite_diverging_cycle() {
        // q0 loops forever on 'a' (Stay) AND branches non-deterministically to q1 -> q2 (final).
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q2).unwrap();

        tm.add_transition(Transition::new(
            q0,
            q0,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('a'),
                Direction::Stay,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('a'),
                Direction::Right,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q1,
            q2,
            vec![TapeOperation::new(
                ReadPattern::Exact('b'),
                WriteAction::Literal('b'),
                Direction::Right,
            )],
        ))
        .unwrap();

        let res = run_fast(&tm, &["ab"], &SimulationConfig::default()).unwrap();
        assert_eq!(res.outcome, RunOutcome::Accepted);
        assert_eq!(res.steps, 2);
        assert_eq!(res.trace.len(), 3);
    }

    #[test]
    fn step_simulator_freeze_thaw_remove_and_reset() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q1).unwrap();
        tm.add_transition(Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('a'),
                Direction::Right,
            )],
        ))
        .unwrap();

        let mut sim = StepSimulator::new(&tm, &["a"], SimulationConfig::default()).unwrap();
        assert!(sim.freeze(0));
        assert_eq!(sim.step(), 0);
        assert_eq!(sim.frontier()[0].status, ConfigStatus::Frozen);

        assert!(sim.thaw(0));
        assert_eq!(sim.step(), 1);
        assert!(sim.has_accepted());
        assert_eq!(sim.trace(1).unwrap().len(), 2);

        assert!(sim.remove(1));
        assert!(sim.frontier().is_empty());

        sim.reset();
        assert_eq!(sim.frontier().len(), 1);
        assert_eq!(sim.frontier()[0].step_index, 0);
    }

    #[test]
    fn negation_else_priority_prefers_specific_over_negated() {
        // q0 has specific `b ; B , S -> q1` and negated `!a ; X , S -> q2`.
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q1).unwrap();
        tm.add_final_state(q2).unwrap();

        tm.add_transition(Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('b'),
                WriteAction::Literal('B'),
                Direction::Stay,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q0,
            q2,
            vec![TapeOperation::new(
                ReadPattern::Not('a'),
                WriteAction::Literal('X'),
                Direction::Stay,
            )],
        ))
        .unwrap();

        // With else-priority (default), reading 'b' fires ONLY specific -> q1 ("B").
        let priority_cfg = SimulationConfig::default();
        let mut sim = StepSimulator::new(&tm, &["b"], priority_cfg.clone()).unwrap();
        sim.step();
        assert_eq!(sim.frontier().len(), 1);
        assert_eq!(sim.frontier()[0].state, q1);
        assert_eq!(sim.frontier()[0].outputs(), vec!["B"]);

        // Reading 'c' falls back to `!a` -> q2 ("X").
        let fallback = run_fast(&tm, &["c"], &priority_cfg).unwrap();
        assert_eq!(fallback.outcome, RunOutcome::Accepted);
        assert_eq!(fallback.outputs, Some(vec!["X".to_string()]));

        // With priority disabled, reading 'b' branches into both q1 and q2.
        let no_priority_cfg = SimulationConfig {
            negation_else_priority: false,
            ..priority_cfg
        };
        let mut nd_sim = StepSimulator::new(&tm, &["b"], no_priority_cfg).unwrap();
        nd_sim.step();
        assert_eq!(nd_sim.frontier().len(), 2);
    }

    #[test]
    fn variable_binding_works_in_same_step_and_isolates_branches() {
        // Branch 1: q0 --(a,b}x ; x , R)--> q1 --(□ ; x , L)--> q3 (final)
        // Branch 2: q0 --(a ; a , R)--> q2 --(□ ; x , L)--> q3 (final) -- writes literal 'x'!
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        let q3 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q3).unwrap();

        tm.add_transition(Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::parse("a,b}x").unwrap(),
                WriteAction::Literal('x'),
                Direction::Right,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q1,
            q3,
            vec![TapeOperation::new(
                ReadPattern::Exact(BLANK),
                WriteAction::Literal('x'),
                Direction::Left,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q0,
            q2,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('a'),
                Direction::Right,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q2,
            q3,
            vec![TapeOperation::new(
                ReadPattern::Exact(BLANK),
                WriteAction::Literal('x'),
                Direction::Left,
            )],
        ))
        .unwrap();

        let mut sim = StepSimulator::new(&tm, &["a"], SimulationConfig::default()).unwrap();
        sim.step();
        assert_eq!(sim.frontier().len(), 2);
        sim.step();

        let mut outputs: Vec<String> = sim
            .accepted_configurations()
            .into_iter()
            .map(|c| c.outputs()[0].clone())
            .collect();
        outputs.sort();
        // Branch 1 bound x='a' -> "aa"; Branch 2 never bound x -> literal "ax".
        assert_eq!(outputs, vec!["aa", "ax"]);
    }

    #[test]
    fn bound_variable_used_as_literal_candidate_returns_error() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q2).unwrap();

        tm.add_transition(Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::parse("a}x").unwrap(),
                WriteAction::Keep,
                Direction::Right,
            )],
        ))
        .unwrap();
        // Reuses already-bound variable 'x' as a candidate on the left of '}'.
        tm.add_transition(Transition::new(
            q1,
            q2,
            vec![TapeOperation::new(
                ReadPattern::parse("x,b}y").unwrap(),
                WriteAction::Keep,
                Direction::Right,
            )],
        ))
        .unwrap();

        let err = run_fast(&tm, &["ab"], &SimulationConfig::default()).unwrap_err();
        assert_eq!(
            err,
            ValidationError::BoundVariableUsedAsLiteral { variable: 'x' }
        );
    }

    #[test]
    fn building_blocks_descent_ascent_block_transition_and_step_by_block() {
        // Sub-machine ShiftPastZeros: moves right over '0's, converting them to '1'.
        let mut shift = TuringMachine::new(1).unwrap();
        let s0 = shift.create_state();
        shift.set_initial_state(s0).unwrap();
        shift
            .add_transition(Transition::new(
                s0,
                s0,
                vec![TapeOperation::new(
                    ReadPattern::Exact('0'),
                    WriteAction::Literal('1'),
                    Direction::Right,
                )],
            ))
            .unwrap();

        // Root machine: ShiftRight (initial) --(block: a)--> Done (final).
        let mut root = TuringMachine::new(1).unwrap();
        let b0 = root.create_state();
        let b1 = root.create_state();
        root.set_initial_state(b0).unwrap();
        root.add_final_state(b1).unwrap();
        root.state_mut(b0).unwrap().inner_machine = Some(Box::new(shift));
        root.add_transition(Transition::block(b0, b1, vec![ReadPattern::Exact('a')]))
            .unwrap();

        let cfg = SimulationConfig::default();
        // Fast run on "00ab": converts 00 -> 11, block transition reads 'a' without moving head -> output "ab".
        let fast = run_fast(&root, &["00ab"], &cfg).unwrap();
        assert_eq!(fast.outcome, RunOutcome::Accepted);
        assert_eq!(fast.outputs, Some(vec!["ab".to_string()]));

        // Fast run on "00c": block halts on 'c', root block transition expects 'a' -> Rejected.
        let rejected = run_fast(&root, &["00c"], &cfg).unwrap();
        assert_eq!(rejected.outcome, RunOutcome::Rejected);

        // Step-by-block completes the entire block in one call and lands at root final state b1.
        let mut sim = StepSimulator::new(&root, &["00ab"], cfg).unwrap();
        let steps = sim.step_by_block().unwrap();
        assert_eq!(steps, 4); // descend + 2 inner moves + ascend/block transition
        assert!(sim.has_accepted());
        let accepted = sim.accepted_configurations()[0];
        assert!(accepted.is_at_root());
        assert_eq!(accepted.state, b1);
        assert_eq!(accepted.outputs(), vec!["ab"]);
    }

    #[test]
    fn building_block_internal_final_state_does_not_accept_globally() {
        // Inner sub-machine marks its own state as final, but root has NO final states.
        let mut inner = TuringMachine::new(1).unwrap();
        let s0 = inner.create_state();
        let s1 = inner.create_state();
        inner.set_initial_state(s0).unwrap();
        inner.add_final_state(s1).unwrap();
        inner
            .add_transition(Transition::new(
                s0,
                s1,
                vec![TapeOperation::new(
                    ReadPattern::Exact('a'),
                    WriteAction::Literal('a'),
                    Direction::Right,
                )],
            ))
            .unwrap();

        let mut root = TuringMachine::new(1).unwrap();
        let b0 = root.create_state();
        root.set_initial_state(b0).unwrap();
        root.state_mut(b0).unwrap().inner_machine = Some(Box::new(inner));

        // Even though inner reached s1 (final inside inner), root is not final -> Rejected!
        let res = run_fast(&root, &["a"], &SimulationConfig::default()).unwrap();
        assert_eq!(res.outcome, RunOutcome::Rejected);
    }

    #[test]
    fn nested_building_blocks_descend_and_ascend_multiple_levels() {
        // Level 2 (innermost): replaces 'a' with 'b' and moves right.
        let mut inner = TuringMachine::new(1).unwrap();
        let i0 = inner.create_state();
        inner.set_initial_state(i0).unwrap();
        inner
            .add_transition(Transition::new(
                i0,
                i0,
                vec![TapeOperation::new(
                    ReadPattern::Exact('a'),
                    WriteAction::Literal('b'),
                    Direction::Right,
                )],
            ))
            .unwrap();

        // Level 1 (outer): embeds `inner` at state o0, has no transitions of its own.
        let mut outer = TuringMachine::new(1).unwrap();
        let o0 = outer.create_state();
        outer.set_initial_state(o0).unwrap();
        outer.state_mut(o0).unwrap().inner_machine = Some(Box::new(inner));

        // Level 0 (root): r0 (embeds outer) --(block: c)--> r1 (final).
        let mut root = TuringMachine::new(1).unwrap();
        let r0 = root.create_state();
        let r1 = root.create_state();
        root.set_initial_state(r0).unwrap();
        root.add_final_state(r1).unwrap();
        root.state_mut(r0).unwrap().inner_machine = Some(Box::new(outer));
        root.add_transition(Transition::block(r0, r1, vec![ReadPattern::Exact('c')]))
            .unwrap();

        let fast = run_fast(&root, &["aac!"], &SimulationConfig::default()).unwrap();
        assert_eq!(fast.outcome, RunOutcome::Accepted);
        assert_eq!(fast.outputs, Some(vec!["c!".to_string()]));
        // Descend straight to depth 2 (`[r0, o0]`), run 2 steps, ascend 2 levels and fire r0 -> r1.
        assert_eq!(fast.trace[1].stack, vec![r0, o0]);
        assert_eq!(fast.trace.last().unwrap().stack, Vec::<StateId>::new());
    }

    #[test]
    fn owned_step_simulator_tracks_last_transition_and_matches_step_simulator() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q1).unwrap();
        tm.add_transition(Transition::new(
            q0,
            q0,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('A'),
                Direction::Right,
            )],
        ))
        .unwrap();
        tm.add_transition(Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact(BLANK),
                WriteAction::Keep,
                Direction::Stay,
            )],
        ))
        .unwrap();

        let mut sim =
            OwnedStepSimulator::new(Arc::new(tm), &["a"], SimulationConfig::default()).unwrap();
        assert_eq!(sim.frontier()[0].last_transition, None);

        assert_eq!(sim.try_step().unwrap(), 1);
        assert_eq!(sim.frontier()[0].last_transition, Some(0));
        assert_eq!(sim.frontier()[0].state, q0);

        assert_eq!(sim.try_step().unwrap(), 1);
        assert_eq!(sim.frontier()[0].last_transition, Some(1));
        assert!(sim.has_accepted());
        assert_eq!(sim.trace(sim.frontier()[0].id).unwrap().len(), 3);
    }
}
