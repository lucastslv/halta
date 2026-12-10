//! Multi-tape Turing Machine data model.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use thiserror::Error;

use crate::turing::pattern::{ReadPattern, WriteAction};
use crate::turing::tape::Direction;

/// Unique numeric identifier for a state within a machine.
pub type StateId = u32;

/// Error returned when mutating a [`TuringMachine`] violates a structural invariant.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MachineError {
    /// A machine must have at least one tape.
    #[error("invalid tape count {0}: a Turing Machine must have at least 1 tape")]
    InvalidTapeCount(usize),

    /// Attempted to add a state with an ID that already exists.
    #[error("duplicate state id {0}")]
    DuplicateStateId(StateId),

    /// Referenced a state ID that does not exist in the machine.
    #[error("unknown state id {0}")]
    UnknownState(StateId),

    /// Transition operation count does not match the machine's `tape_count`.
    #[error("transition arity mismatch: expected {expected} tape operations, got {actual}")]
    TransitionArityMismatch { expected: usize, actual: usize },
}

/// A state in a Turing Machine, with optional display, layout, and Building Block metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub id: StateId,
    pub name: String,
    pub label: Option<String>,
    pub position: Option<(f64, f64)>,
    /// Optional XML `<tag>` name for a Building Block sub-machine (`turingbb`).
    pub tag: Option<String>,
    /// Optional embedded sub-machine (Building Block). Empty or `None` behaves as a plain state.
    pub inner_machine: Option<Box<TuringMachine>>,
}

impl State {
    /// Creates a new state with default name `"q{id}"` and no metadata.
    pub fn new(id: StateId) -> Self {
        Self {
            id,
            name: format!("q{id}"),
            label: None,
            position: None,
            tag: None,
            inner_machine: None,
        }
    }

    /// Creates a state with an explicit name (falling back to `"q{id}"` if empty).
    pub fn with_name(id: StateId, name: impl Into<String>) -> Self {
        let name = name.into();
        let name = if name.is_empty() {
            format!("q{id}")
        } else {
            name
        };
        Self {
            id,
            name,
            label: None,
            position: None,
            tag: None,
            inner_machine: None,
        }
    }

    /// Returns `true` if this state embeds a non-empty sub-machine.
    pub fn has_inner_states(&self) -> bool {
        self.inner_machine
            .as_deref()
            .is_some_and(|sub| sub.state_count() > 0)
    }
}

/// Operation performed on a single tape during a transition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TapeOperation {
    pub read: ReadPattern,
    pub write: WriteAction,
    pub direction: Direction,
}

impl TapeOperation {
    /// Creates a new tape operation.
    pub const fn new(read: ReadPattern, write: WriteAction, direction: Direction) -> Self {
        Self {
            read,
            write,
            direction,
        }
    }
}

impl fmt::Display for TapeOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ; {} , {}", self.read, self.write, self.direction)
    }
}

/// Transition linking two states with one [`TapeOperation`] per tape.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub from: StateId,
    pub to: StateId,
    pub operations: Vec<TapeOperation>,
    pub is_block_transition: bool,
    pub control_point: Option<(f64, f64)>,
}

impl Transition {
    /// Creates a standard (non-block) transition.
    pub fn new(from: StateId, to: StateId, operations: Vec<TapeOperation>) -> Self {
        Self {
            from,
            to,
            operations,
            is_block_transition: false,
            control_point: None,
        }
    }

    /// Creates a Building Block transition (`block="true"`), keeping symbols intact and staying.
    pub fn block(from: StateId, to: StateId, reads: Vec<ReadPattern>) -> Self {
        let operations = reads
            .into_iter()
            .map(|read| TapeOperation::new(read, WriteAction::Keep, Direction::Stay))
            .collect();
        Self {
            from,
            to,
            operations,
            is_block_transition: true,
            control_point: None,
        }
    }

    /// Returns `true` if two transitions are semantically identical
    /// (ignoring visual `control_point` metadata).
    pub fn semantic_eq(&self, other: &Self) -> bool {
        self.from == other.from
            && self.to == other.to
            && self.is_block_transition == other.is_block_transition
            && self.operations == other.operations
    }
}

impl fmt::Display for Transition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_block_transition {
            for (i, op) in self.operations.iter().enumerate() {
                if i > 0 {
                    f.write_str(" | ")?;
                }
                write!(f, "{}", op.read)?;
            }
        } else {
            for (i, op) in self.operations.iter().enumerate() {
                if i > 0 {
                    f.write_str(" | ")?;
                }
                write!(f, "{op}")?;
            }
        }
        Ok(())
    }
}

/// Free-form annotation preserved in `.jff` files (no simulation effect).
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub text: String,
    pub position: Option<(f64, f64)>,
}

/// Single-tape or multi-tape ($k \ge 1$) Turing Machine.
#[derive(Debug, Clone, PartialEq)]
pub struct TuringMachine {
    tape_count: usize,
    states: BTreeMap<StateId, State>,
    initial_state: Option<StateId>,
    final_states: BTreeSet<StateId>,
    transitions: Vec<Transition>,
    notes: Vec<Note>,
}

impl TuringMachine {
    /// Creates an empty Turing Machine with `tape_count` tapes ($k \ge 1$).
    pub fn new(tape_count: usize) -> Result<Self, MachineError> {
        if tape_count == 0 {
            return Err(MachineError::InvalidTapeCount(0));
        }
        Ok(Self {
            tape_count,
            states: BTreeMap::new(),
            initial_state: None,
            final_states: BTreeSet::new(),
            transitions: Vec::new(),
            notes: Vec::new(),
        })
    }

    /// Returns the fixed number of tapes $k$.
    pub const fn tape_count(&self) -> usize {
        self.tape_count
    }

    /// Allocates and inserts a new state with the smallest available ID $\ge 0$.
    pub fn create_state(&mut self) -> StateId {
        let mut next_id: StateId = 0;
        while self.states.contains_key(&next_id) {
            next_id += 1;
        }
        self.states.insert(next_id, State::new(next_id));
        next_id
    }

    /// Allocates and inserts a new state positioned at `(x, y)`.
    pub fn create_state_at(&mut self, x: f64, y: f64) -> StateId {
        let id = self.create_state();
        if let Some(state) = self.states.get_mut(&id) {
            state.position = Some((x, y));
        }
        id
    }

    /// Inserts an explicit [`State`], returning an error if its ID is already taken.
    pub fn add_state(&mut self, mut state: State) -> Result<(), MachineError> {
        if self.states.contains_key(&state.id) {
            return Err(MachineError::DuplicateStateId(state.id));
        }
        if state.name.is_empty() {
            state.name = format!("q{}", state.id);
        }
        self.states.insert(state.id, state);
        Ok(())
    }

    /// Removes a state along with its initial/final flags and incident transitions.
    pub fn remove_state(&mut self, id: StateId) -> Option<State> {
        let removed = self.states.remove(&id)?;
        if self.initial_state == Some(id) {
            self.initial_state = None;
        }
        self.final_states.remove(&id);
        self.transitions.retain(|t| t.from != id && t.to != id);
        Some(removed)
    }

    /// Returns a state by ID.
    pub fn state(&self, id: StateId) -> Option<&State> {
        self.states.get(&id)
    }

    /// Returns a mutable reference to a state by ID.
    pub fn state_mut(&mut self, id: StateId) -> Option<&mut State> {
        self.states.get_mut(&id)
    }

    /// Returns `true` if this machine uses any Building Block features
    /// (embedded sub-machines, block tags, or block transitions).
    pub fn has_building_blocks(&self) -> bool {
        self.states
            .values()
            .any(|s| s.inner_machine.is_some() || s.tag.is_some())
            || self.transitions.iter().any(|t| t.is_block_transition)
    }

    /// Returns the display name of a state by ID.
    pub fn state_name(&self, id: StateId) -> Option<&str> {
        self.states.get(&id).map(|s| s.name.as_str())
    }

    /// Iterates over all states in canonical ascending `id` order.
    pub fn states(&self) -> impl Iterator<Item = &State> {
        self.states.values()
    }

    /// Returns the number of states in the machine.
    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    /// Sets the initial state, validating that `id` exists in the machine.
    pub fn set_initial_state(&mut self, id: StateId) -> Result<(), MachineError> {
        if !self.states.contains_key(&id) {
            return Err(MachineError::UnknownState(id));
        }
        self.initial_state = Some(id);
        Ok(())
    }

    /// Clears the initial state.
    pub fn clear_initial_state(&mut self) {
        self.initial_state = None;
    }

    /// Returns the initial state ID, if set.
    pub const fn initial_state(&self) -> Option<StateId> {
        self.initial_state
    }

    /// Marks `id` as a final (accepting) state.
    pub fn add_final_state(&mut self, id: StateId) -> Result<(), MachineError> {
        if !self.states.contains_key(&id) {
            return Err(MachineError::UnknownState(id));
        }
        self.final_states.insert(id);
        Ok(())
    }

    /// Unmarks `id` as a final state.
    pub fn remove_final_state(&mut self, id: StateId) -> bool {
        self.final_states.remove(&id)
    }

    /// Returns `true` if `id` is in the set of final states.
    pub fn is_final(&self, id: StateId) -> bool {
        self.final_states.contains(&id)
    }

    /// Returns the sorted set of final state IDs.
    pub const fn final_states(&self) -> &BTreeSet<StateId> {
        &self.final_states
    }

    /// Adds a transition after validating endpoints and arity.
    ///
    /// Returns `Ok(true)` if inserted, or `Ok(false)` if an exact semantic duplicate
    /// already exists.
    pub fn add_transition(&mut self, transition: Transition) -> Result<bool, MachineError> {
        if transition.operations.len() != self.tape_count {
            return Err(MachineError::TransitionArityMismatch {
                expected: self.tape_count,
                actual: transition.operations.len(),
            });
        }
        if !self.states.contains_key(&transition.from) {
            return Err(MachineError::UnknownState(transition.from));
        }
        if !self.states.contains_key(&transition.to) {
            return Err(MachineError::UnknownState(transition.to));
        }
        if self.transitions.iter().any(|existing| existing.semantic_eq(&transition)) {
            return Ok(false);
        }
        self.transitions.push(transition);
        Ok(true)
    }

    /// Returns all transitions in insertion order.
    pub fn transitions(&self) -> &[Transition] {
        &self.transitions
    }

    /// Returns a mutable reference to the transition at `index`.
    pub fn transition_mut(&mut self, index: usize) -> Option<&mut Transition> {
        self.transitions.get_mut(index)
    }

    /// Removes and returns the transition at `index`.
    pub fn remove_transition(&mut self, index: usize) -> Option<Transition> {
        (index < self.transitions.len()).then(|| self.transitions.remove(index))
    }

    /// Replaces the transition at `index` after validating endpoints, arity, and
    /// semantic uniqueness against all other transitions.
    ///
    /// Returns `Ok(true)` if updated, or `Ok(false)` if `index` is out of bounds or
    /// another transition is already semantically identical.
    pub fn update_transition(
        &mut self,
        index: usize,
        updated: Transition,
    ) -> Result<bool, MachineError> {
        if index >= self.transitions.len() {
            return Ok(false);
        }
        if updated.operations.len() != self.tape_count {
            return Err(MachineError::TransitionArityMismatch {
                expected: self.tape_count,
                actual: updated.operations.len(),
            });
        }
        if !self.states.contains_key(&updated.from) {
            return Err(MachineError::UnknownState(updated.from));
        }
        if !self.states.contains_key(&updated.to) {
            return Err(MachineError::UnknownState(updated.to));
        }
        if self
            .transitions
            .iter()
            .enumerate()
            .any(|(i, existing)| i != index && existing.semantic_eq(&updated))
        {
            return Ok(false);
        }
        self.transitions[index] = updated;
        Ok(true)
    }

    /// Iterates over all transitions originating from `state_id`.
    pub fn transitions_from(&self, state_id: StateId) -> impl Iterator<Item = &Transition> {
        self.transitions.iter().filter(move |t| t.from == state_id)
    }

    /// Appends a note annotation.
    pub fn add_note(&mut self, note: Note) {
        self.notes.push(note);
    }

    /// Returns all notes attached to the machine.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Returns a mutable reference to all notes attached to the machine.
    pub fn notes_mut(&mut self) -> &mut Vec<Note> {
        &mut self.notes
    }

    /// Removes and returns the note at `index`.
    pub fn remove_note(&mut self, index: usize) -> Option<Note> {
        (index < self.notes.len()).then(|| self.notes.remove(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turing::tape::BLANK;

    #[test]
    fn rejects_zero_tape_count() {
        assert_eq!(
            TuringMachine::new(0),
            Err(MachineError::InvalidTapeCount(0))
        );
    }

    #[test]
    fn auto_assigns_smallest_available_state_id_and_orders_canonically() {
        let mut tm = TuringMachine::new(1).unwrap();
        tm.add_state(State::new(2)).unwrap();
        let id0 = tm.create_state();
        let id1 = tm.create_state();
        let id3 = tm.create_state();
        assert_eq!((id0, id1, id3), (0, 1, 3));

        let ids: Vec<StateId> = tm.states().map(|s| s.id).collect();
        assert_eq!(ids, vec![0, 1, 2, 3]);
    }

    #[test]
    fn enforces_transition_arity_and_deduplicates_exact_transitions() {
        let mut tm = TuringMachine::new(2).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();

        let wrong_arity = Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('b'),
                Direction::Right,
            )],
        );
        assert_eq!(
            tm.add_transition(wrong_arity),
            Err(MachineError::TransitionArityMismatch {
                expected: 2,
                actual: 1
            })
        );

        let valid = Transition::new(
            q0,
            q1,
            vec![
                TapeOperation::new(
                    ReadPattern::Exact('a'),
                    WriteAction::Literal('a'),
                    Direction::Right,
                ),
                TapeOperation::new(
                    ReadPattern::Exact(BLANK),
                    WriteAction::Literal('a'),
                    Direction::Right,
                ),
            ],
        );
        assert_eq!(tm.add_transition(valid.clone()), Ok(true));
        assert_eq!(tm.add_transition(valid), Ok(false));
        assert_eq!(tm.transitions().len(), 1);
    }

    #[test]
    fn formats_canonical_transitions() {
        let t1 = Transition::new(
            0,
            1,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('b'),
                Direction::Right,
            )],
        );
        assert_eq!(t1.to_string(), "a ; b , R");

        let t3 = Transition::new(
            0,
            1,
            vec![
                TapeOperation::new(
                    ReadPattern::Exact('a'),
                    WriteAction::Literal('a'),
                    Direction::Right,
                ),
                TapeOperation::new(
                    ReadPattern::Exact(BLANK),
                    WriteAction::Literal('a'),
                    Direction::Right,
                ),
                TapeOperation::new(ReadPattern::Wildcard, WriteAction::Keep, Direction::Stay),
            ],
        );
        assert_eq!(t3.to_string(), format!("a ; a , R | {BLANK} ; a , R | ~ ; ~ , S"));
    }

    #[test]
    fn supports_editing_states_transitions_and_notes() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state_at(10.0, 20.0);
        let q1 = tm.create_state_at(100.0, 20.0);
        assert_eq!(tm.state(q0).unwrap().position, Some((10.0, 20.0)));

        let t0 = Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('b'),
                Direction::Right,
            )],
        );
        let t1 = Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('c'),
                WriteAction::Literal('d'),
                Direction::Left,
            )],
        );
        tm.add_transition(t0.clone()).unwrap();
        tm.add_transition(t1.clone()).unwrap();

        // Updating index 1 to match index 0 semantically is rejected as duplicate.
        assert_eq!(tm.update_transition(1, t0), Ok(false));

        // Updating index 1 to a distinct rule succeeds.
        let t1_updated = Transition::new(
            q0,
            q1,
            vec![TapeOperation::new(
                ReadPattern::Exact('x'),
                WriteAction::Keep,
                Direction::Stay,
            )],
        );
        assert_eq!(tm.update_transition(1, t1_updated.clone()), Ok(true));
        assert_eq!(tm.transitions()[1], t1_updated);

        tm.transition_mut(0).unwrap().control_point = Some((55.0, 5.0));
        assert_eq!(tm.transitions()[0].control_point, Some((55.0, 5.0)));
        assert!(tm.remove_transition(1).is_some());
        assert_eq!(tm.transitions().len(), 1);

        tm.add_note(Note {
            text: "hello".to_string(),
            position: Some((5.0, 5.0)),
        });
        tm.notes_mut()[0].text = "updated".to_string();
        assert_eq!(tm.notes()[0].text, "updated");
        assert!(tm.remove_note(0).is_some());
        assert!(tm.notes().is_empty());
    }
}
