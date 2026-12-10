//! Unified deterministic and non-deterministic Turing Machine simulation engine.

use std::collections::{BTreeMap, HashSet, VecDeque};

use crate::turing::config::{SimulationConfig, ValidationError, validate_machine};
use crate::turing::machine::{StateId, TuringMachine};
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
    pub state: StateId,
    pub tapes: Vec<Tape>,
    /// Branch-scoped variable bindings (populated by P1 patterns; preserved in core).
    pub vars: BTreeMap<char, char>,
    pub parent: Option<ConfigId>,
    pub step_index: usize,
    pub status: ConfigStatus,
}

impl Configuration {
    /// Extracts transducer outputs from all tapes in order.
    pub fn outputs(&self) -> Vec<String> {
        self.tapes.iter().map(Tape::output).collect()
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

/// Computes all successor `(state, tapes, vars)` triples from `config` in one step.
///
/// Each matching transition clones the tape vector once, applies every tape's write
/// and head movement independently, and yields exactly one successor.
fn expand_configuration(
    machine: &TuringMachine,
    config: &Configuration,
) -> Vec<(StateId, Vec<Tape>, BTreeMap<char, char>)> {
    let mut successors = Vec::new();

    for transition in machine.transitions_from(config.state) {
        let all_match = transition
            .operations
            .iter()
            .enumerate()
            .all(|(i, op)| op.read.matches(config.tapes[i].read()));

        if !all_match {
            continue;
        }

        let mut next_tapes = config.tapes.clone();
        let next_vars = config.vars.clone();

        for (i, op) in transition.operations.iter().enumerate() {
            let current = next_tapes[i].read();
            let written = op.write.resolve(current);
            next_tapes[i].write(written);
            next_tapes[i].move_head(op.direction);
        }

        successors.push((transition.to, next_tapes, next_vars));
    }

    successors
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

/// Interactive step-by-step Turing Machine simulator supporting branching,
/// freezing/thawing, removal, reset, and full ancestor trace reconstruction.
#[derive(Debug, Clone)]
pub struct StepSimulator<'a> {
    machine: &'a TuringMachine,
    config: SimulationConfig,
    initial_inputs: Vec<String>,
    arena: Vec<Configuration>,
    frontier: Vec<ConfigId>,
}

impl<'a> StepSimulator<'a> {
    /// Creates a new step-by-step simulator after validating the machine and inputs.
    pub fn new<S: AsRef<str>>(
        machine: &'a TuringMachine,
        inputs: &[S],
        config: SimulationConfig,
    ) -> Result<Self, ValidationError> {
        validate_machine(machine, &config, Some(inputs.len()))?;

        let initial_inputs: Vec<String> = inputs.iter().map(|s| s.as_ref().to_string()).collect();
        let mut sim = Self {
            machine,
            config,
            initial_inputs,
            arena: Vec::new(),
            frontier: Vec::new(),
        };
        sim.reset();
        Ok(sim)
    }

    /// Resets the simulator back to the initial configuration `C_0`.
    pub fn reset(&mut self) {
        self.arena.clear();
        self.frontier.clear();

        let initial_state = self
            .machine
            .initial_state()
            .expect("validated machine must have an initial state");
        let tapes = self.initial_inputs.iter().map(|s| Tape::new(s)).collect();
        let status = if self.config.accept_by_final_state && self.machine.is_final(initial_state) {
            ConfigStatus::Accepted
        } else {
            ConfigStatus::Active
        };

        self.arena.push(Configuration {
            id: 0,
            state: initial_state,
            tapes,
            vars: BTreeMap::new(),
            parent: None,
            step_index: 0,
            status,
        });
        self.frontier.push(0);
    }

    /// Advances all `Active` configurations in the frontier by 1 step.
    ///
    /// `Frozen`, `Accepted`, and `Rejected` configurations remain untouched.
    /// Returns the number of active configurations processed in this step.
    pub fn step(&mut self) -> usize {
        let current_frontier = std::mem::take(&mut self.frontier);
        let mut next_frontier = Vec::with_capacity(current_frontier.len());
        let mut processed = 0;

        for id in current_frontier {
            if self.arena[id].status != ConfigStatus::Active {
                next_frontier.push(id);
                continue;
            }

            processed += 1;
            let successors = expand_configuration(self.machine, &self.arena[id]);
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
            for (next_state, next_tapes, next_vars) in successors {
                let next_id = self.arena.len();
                let status =
                    if self.config.accept_by_final_state && self.machine.is_final(next_state) {
                        ConfigStatus::Accepted
                    } else {
                        ConfigStatus::Active
                    };
                self.arena.push(Configuration {
                    id: next_id,
                    state: next_state,
                    tapes: next_tapes,
                    vars: next_vars,
                    parent: Some(id),
                    step_index: next_step_index,
                    status,
                });
                next_frontier.push(next_id);
            }
        }

        self.frontier = next_frontier;
        processed
    }

    /// Freezes an `Active` configuration so subsequent `step()` calls ignore it.
    pub fn freeze(&mut self, id: ConfigId) -> bool {
        if let Some(cfg) = self.arena.get_mut(id)
            && cfg.status == ConfigStatus::Active
        {
            cfg.status = ConfigStatus::Frozen;
            return true;
        }
        false
    }

    /// Thaws a `Frozen` configuration back to `Active`.
    pub fn thaw(&mut self, id: ConfigId) -> bool {
        if let Some(cfg) = self.arena.get_mut(id)
            && cfg.status == ConfigStatus::Frozen
        {
            cfg.status = ConfigStatus::Active;
            return true;
        }
        false
    }

    /// Removes a configuration from the current frontier.
    pub fn remove(&mut self, id: ConfigId) -> bool {
        let before = self.frontier.len();
        self.frontier.retain(|&entry| entry != id);
        self.frontier.len() != before
    }

    /// Returns all configurations currently on the frontier.
    pub fn frontier(&self) -> Vec<&Configuration> {
        self.frontier.iter().map(|&id| &self.arena[id]).collect()
    }

    /// Returns the number of `Active` configurations on the frontier.
    pub fn active_count(&self) -> usize {
        self.frontier
            .iter()
            .filter(|&&id| self.arena[id].status == ConfigStatus::Active)
            .count()
    }

    /// Returns all `Accepted` configurations currently on the frontier.
    pub fn accepted_configurations(&self) -> Vec<&Configuration> {
        self.frontier
            .iter()
            .filter_map(|&id| {
                let cfg = &self.arena[id];
                (cfg.status == ConfigStatus::Accepted).then_some(cfg)
            })
            .collect()
    }

    /// Returns `true` if any configuration on the frontier has been accepted.
    pub fn has_accepted(&self) -> bool {
        self.frontier
            .iter()
            .any(|&id| self.arena[id].status == ConfigStatus::Accepted)
    }

    /// Looks up any generated configuration by ID.
    pub fn config(&self, id: ConfigId) -> Option<&Configuration> {
        self.arena.get(id)
    }

    /// Total number of configurations generated so far (including `C_0`).
    pub fn configurations_generated(&self) -> usize {
        self.arena.len()
    }

    /// Reconstructs the full computation trace `[C_0, ..., C_id]`.
    pub fn trace(&self, id: ConfigId) -> Option<Vec<&Configuration>> {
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
        state: initial_state,
        tapes: initial_tapes,
        vars: BTreeMap::new(),
        parent: None,
        step_index: 0,
        status: ConfigStatus::Active,
    });

    let mut visited = HashSet::new();
    if config.deduplicate_visited {
        visited.insert((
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

        if config.accept_by_final_state && machine.is_final(arena[id].state) {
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

        let successors = expand_configuration(machine, &arena[id]);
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

        for (next_state, next_tapes, next_vars) in successors {
            if config.deduplicate_visited
                && !visited.insert((next_state, next_tapes.clone(), next_vars.clone()))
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
                state: next_state,
                tapes: next_tapes,
                vars: next_vars,
                parent: Some(id),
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
}
