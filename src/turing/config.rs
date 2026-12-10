//! Explicit simulation configuration and pre-simulation validation.

use thiserror::Error;

use crate::turing::machine::{StateId, TuringMachine};
use crate::turing::tape::Direction;

/// Default maximum step depth before a run stops with `LimitExceeded`.
pub const DEFAULT_MAX_STEPS: usize = 10_000;

/// Default maximum configurations generated during BFS before stopping.
pub const DEFAULT_MAX_CONFIGURATIONS: usize = 100_000;

/// Explicit, side-effect-free configuration governing Turing Machine execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationConfig {
    /// Accept a configuration when its state belongs to `final_states` (checked from step 0).
    pub accept_by_final_state: bool,
    /// Accept a configuration when it halts (zero applicable transitions).
    pub accept_by_halting: bool,
    /// Allow transitions originating from final states during validation.
    pub allow_transitions_from_final_state: bool,
    /// Allow transitions that use [`Direction::Stay`] (`S`).
    pub allow_stay: bool,
    /// Maximum number of transition steps along a path before returning `LimitExceeded`.
    pub max_steps: usize,
    /// Maximum total configurations generated during BFS before returning `LimitExceeded`.
    pub max_configurations: usize,
    /// Deduplicate visited `(state, tapes)` pairs in BFS to prune trivial cycles.
    pub deduplicate_visited: bool,
    /// Treat transitions using negation (`!`) as fallback (`else`) when specific transitions match.
    pub negation_else_priority: bool,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            accept_by_final_state: true,
            accept_by_halting: false,
            allow_transitions_from_final_state: false,
            allow_stay: true,
            max_steps: DEFAULT_MAX_STEPS,
            max_configurations: DEFAULT_MAX_CONFIGURATIONS,
            deduplicate_visited: false,
            negation_else_priority: true,
        }
    }
}

/// Error returned when a machine or input fails pre-simulation validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// No initial state has been set on the machine.
    #[error("machine has no initial state")]
    MissingInitialState,

    /// A transition's operation count does not match `machine.tape_count()`.
    #[error("transition arity mismatch: expected {expected} tapes, got {actual}")]
    TransitionArityMismatch { expected: usize, actual: usize },

    /// A final state has at least one outgoing transition while disallowed by config.
    #[error("final state q{0} has outgoing transitions (set allow_transitions_from_final_state = true to permit)")]
    TransitionsFromFinalState(StateId),

    /// A transition uses `Direction::Stay` while `allow_stay` is false.
    #[error("transition from q{from} to q{to} uses 'S' (Stay), which is disabled")]
    StayDirectionNotAllowed { from: StateId, to: StateId },

    /// Number of provided tape inputs does not match `machine.tape_count()`.
    #[error("input arity mismatch: machine has {expected} tape(s), but {actual} input(s) were provided")]
    InputArityMismatch { expected: usize, actual: usize },

    /// A variable already bound along this computation branch was used as a literal candidate in `}`.
    #[error("bound variable '{variable}' cannot be used as a literal candidate on the left side of '}}'")]
    BoundVariableUsedAsLiteral { variable: char },
}

/// Validates a [`TuringMachine`] against `config` (and optionally an input vector length).
pub fn validate_machine(
    machine: &TuringMachine,
    config: &SimulationConfig,
    input_count: Option<usize>,
) -> Result<(), ValidationError> {
    if machine.initial_state().is_none() {
        return Err(ValidationError::MissingInitialState);
    }

    for transition in machine.transitions() {
        if transition.operations.len() != machine.tape_count() {
            return Err(ValidationError::TransitionArityMismatch {
                expected: machine.tape_count(),
                actual: transition.operations.len(),
            });
        }

        if !config.allow_transitions_from_final_state && machine.is_final(transition.from) {
            return Err(ValidationError::TransitionsFromFinalState(transition.from));
        }

        if !config.allow_stay
            && transition
                .operations
                .iter()
                .any(|op| op.direction == Direction::Stay)
        {
            return Err(ValidationError::StayDirectionNotAllowed {
                from: transition.from,
                to: transition.to,
            });
        }
    }

    if let Some(actual) = input_count
        && actual != machine.tape_count()
    {
        return Err(ValidationError::InputArityMismatch {
            expected: machine.tape_count(),
            actual,
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turing::machine::{TapeOperation, Transition};
    use crate::turing::pattern::{ReadPattern, WriteAction};

    #[test]
    fn rejects_missing_initial_state() {
        let mut tm = TuringMachine::new(1).unwrap();
        tm.create_state();
        assert_eq!(
            validate_machine(&tm, &SimulationConfig::default(), Some(1)),
            Err(ValidationError::MissingInitialState)
        );
    }

    #[test]
    fn rejects_and_allows_transitions_from_final_state() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q0).unwrap();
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

        let default_cfg = SimulationConfig::default();
        assert_eq!(
            validate_machine(&tm, &default_cfg, Some(1)),
            Err(ValidationError::TransitionsFromFinalState(q0))
        );

        let permissive_cfg = SimulationConfig {
            allow_transitions_from_final_state: true,
            ..default_cfg
        };
        assert_eq!(validate_machine(&tm, &permissive_cfg, Some(1)), Ok(()));
    }

    #[test]
    fn rejects_stay_when_disabled_and_input_arity_mismatch() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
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

        let no_stay = SimulationConfig {
            allow_stay: false,
            ..SimulationConfig::default()
        };
        assert_eq!(
            validate_machine(&tm, &no_stay, Some(1)),
            Err(ValidationError::StayDirectionNotAllowed { from: q0, to: q0 })
        );

        assert_eq!(
            validate_machine(&tm, &SimulationConfig::default(), Some(2)),
            Err(ValidationError::InputArityMismatch {
                expected: 1,
                actual: 2
            })
        );
    }
}
