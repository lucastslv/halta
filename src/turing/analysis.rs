//! Pure static analyzers over [`TuringMachine`] graphs and transition rules.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::turing::machine::{StateId, Transition, TuringMachine};

/// Aggregated static analysis report for a [`TuringMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisReport {
    /// States with at least one pair of overlapping outgoing transitions.
    pub nondeterministic_states: Vec<StateId>,
    /// States without a directed path from `initial_state`.
    pub unreachable_states: Vec<StateId>,
    /// States that are unreachable from `initial_state` or cannot reach any final state.
    pub useless_states: Vec<StateId>,
}

impl AnalysisReport {
    /// Returns `true` if no non-deterministic states were found.
    pub fn is_deterministic(&self) -> bool {
        self.nondeterministic_states.is_empty()
    }
}

/// Runs all static analyzers on `machine`.
pub fn analyze_machine(machine: &TuringMachine, ignore_negation_fallback: bool) -> AnalysisReport {
    AnalysisReport {
        nondeterministic_states: find_nondeterministic_states(machine, ignore_negation_fallback),
        unreachable_states: find_unreachable_states(machine),
        useless_states: find_useless_states(machine),
    }
}

/// Returns all state IDs (in ascending order) that have at least one pair of distinct
/// outgoing transitions capable of matching the same $k$-tape symbol tuple simultaneously.
///
/// When `ignore_negation_fallback` is `true`, pairs where one transition is specific
/// (no `!` patterns) and the other uses `!` are ignored because `else`-priority prevents
/// both from firing simultaneously.
pub fn find_nondeterministic_states(
    machine: &TuringMachine,
    ignore_negation_fallback: bool,
) -> Vec<StateId> {
    let mut result = Vec::new();

    for state in machine.states() {
        let outgoing: Vec<&Transition> = machine.transitions_from(state.id).collect();
        let mut is_nd = false;

        'pairs: for i in 0..outgoing.len() {
            for j in (i + 1)..outgoing.len() {
                if transitions_overlap(outgoing[i], outgoing[j], ignore_negation_fallback) {
                    is_nd = true;
                    break 'pairs;
                }
            }
        }

        if is_nd {
            result.push(state.id);
        }
    }

    result
}

/// Returns all state IDs (in ascending order) with no directed path from `initial_state`.
///
/// If the machine has no `initial_state`, every state is considered unreachable.
pub fn find_unreachable_states(machine: &TuringMachine) -> Vec<StateId> {
    let reachable = compute_reachable(machine);
    machine
        .states()
        .map(|s| s.id)
        .filter(|id| !reachable.contains(id))
        .collect()
}

/// Returns all state IDs (in ascending order) that are structurally useless:
/// either unreachable from `initial_state` or lacking any directed path to a final state.
pub fn find_useless_states(machine: &TuringMachine) -> Vec<StateId> {
    let reachable = compute_reachable(machine);
    let co_reachable = compute_co_reachable(machine);

    machine
        .states()
        .map(|s| s.id)
        .filter(|id| !reachable.contains(id) || !co_reachable.contains(id))
        .collect()
}

fn transitions_overlap(t1: &Transition, t2: &Transition, ignore_negation_fallback: bool) -> bool {
    if t1.operations.len() != t2.operations.len() {
        return false;
    }

    if ignore_negation_fallback {
        let neg1 = t1.operations.iter().any(|op| op.read.is_negation());
        let neg2 = t2.operations.iter().any(|op| op.read.is_negation());
        if neg1 != neg2 {
            return false;
        }
    }

    t1.operations
        .iter()
        .zip(&t2.operations)
        .all(|(op1, op2)| op1.read.intersects(&op2.read))
}

fn compute_reachable(machine: &TuringMachine) -> BTreeSet<StateId> {
    let mut visited = BTreeSet::new();
    let Some(start) = machine.initial_state() else {
        return visited;
    };

    let mut queue = VecDeque::new();
    visited.insert(start);
    queue.push_back(start);

    while let Some(curr) = queue.pop_front() {
        for transition in machine.transitions_from(curr) {
            if visited.insert(transition.to) {
                queue.push_back(transition.to);
            }
        }
    }

    visited
}

fn compute_co_reachable(machine: &TuringMachine) -> BTreeSet<StateId> {
    let mut reverse_adj: BTreeMap<StateId, Vec<StateId>> = BTreeMap::new();
    for transition in machine.transitions() {
        reverse_adj
            .entry(transition.to)
            .or_default()
            .push(transition.from);
    }

    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();

    for &final_id in machine.final_states() {
        if visited.insert(final_id) {
            queue.push_back(final_id);
        }
    }

    while let Some(curr) = queue.pop_front() {
        if let Some(preds) = reverse_adj.get(&curr) {
            for &pred in preds {
                if visited.insert(pred) {
                    queue.push_back(pred);
                }
            }
        }
    }

    visited
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turing::machine::TapeOperation;
    use crate::turing::pattern::{ReadPattern, WriteAction};
    use crate::turing::tape::Direction;

    fn op(read: &str) -> TapeOperation {
        TapeOperation::new(
            ReadPattern::parse(read).unwrap(),
            WriteAction::Keep,
            Direction::Right,
        )
    }

    #[test]
    fn detects_nondeterminism_on_single_and_multi_tape() {
        // 2-tape machine:
        // q0 has (a, ~) and (a, b) -> overlap on BOTH tapes -> non-deterministic.
        // q1 has (a, ~) and (b, ~) -> disjoint on tape 1 -> deterministic.
        let mut tm = TuringMachine::new(2).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q2).unwrap();

        tm.add_transition(Transition::new(q0, q1, vec![op("a"), op("~")]))
            .unwrap();
        tm.add_transition(Transition::new(q0, q2, vec![op("a"), op("b")]))
            .unwrap();
        tm.add_transition(Transition::new(q1, q2, vec![op("a"), op("~")]))
            .unwrap();
        tm.add_transition(Transition::new(q1, q2, vec![op("b"), op("~")]))
            .unwrap();

        assert_eq!(find_nondeterministic_states(&tm, true), vec![q0]);
        assert_eq!(find_nondeterministic_states(&tm, false), vec![q0]);
    }

    #[test]
    fn respects_ignore_negation_fallback_flag() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q1).unwrap();
        tm.add_final_state(q2).unwrap();

        // Specific `b` and negated `!a` intersect on `b`.
        tm.add_transition(Transition::new(q0, q1, vec![op("b")]))
            .unwrap();
        tm.add_transition(Transition::new(q0, q2, vec![op("!a")]))
            .unwrap();

        assert_eq!(find_nondeterministic_states(&tm, true), Vec::<StateId>::new());
        assert_eq!(find_nondeterministic_states(&tm, false), vec![q0]);

        // Two negations `!a` and `!b` always overlap even with else-priority enabled.
        tm.add_transition(Transition::new(q0, q1, vec![op("!b")]))
            .unwrap();
        assert_eq!(find_nondeterministic_states(&tm, true), vec![q0]);
    }

    #[test]
    fn detects_unreachable_and_useless_states() {
        // q0 (initial) -> q1 -> q2 (final)
        // q0 -> q3 (dead-end: reachable, cannot reach final -> useless)
        // q4 -> q2 (unreachable, can reach final -> unreachable & useless)
        // q5 (isolated -> unreachable & useless)
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        let q2 = tm.create_state();
        let q3 = tm.create_state();
        let q4 = tm.create_state();
        let q5 = tm.create_state();
        tm.set_initial_state(q0).unwrap();
        tm.add_final_state(q2).unwrap();

        tm.add_transition(Transition::new(q0, q1, vec![op("a")]))
            .unwrap();
        tm.add_transition(Transition::new(q1, q2, vec![op("b")]))
            .unwrap();
        tm.add_transition(Transition::new(q0, q3, vec![op("c")]))
            .unwrap();
        tm.add_transition(Transition::new(q4, q2, vec![op("d")]))
            .unwrap();

        let report = analyze_machine(&tm, true);
        assert!(report.is_deterministic());
        assert_eq!(report.unreachable_states, vec![q4, q5]);
        assert_eq!(report.useless_states, vec![q3, q4, q5]);
    }
}
