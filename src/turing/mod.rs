//! Pure domain model and simulation engine for Turing Machines.

pub mod config;
pub mod machine;
pub mod pattern;
pub mod simulator;
pub mod tape;

pub use config::{
    DEFAULT_MAX_CONFIGURATIONS, DEFAULT_MAX_STEPS, SimulationConfig, ValidationError,
    validate_machine,
};
pub use machine::{MachineError, Note, State, StateId, TapeOperation, Transition, TuringMachine};
pub use pattern::{PatternError, ReadPattern, WriteAction};
pub use simulator::{
    BatchEntry, ConfigId, ConfigStatus, Configuration, RunOutcome, RunResult, StepSimulator,
    run_batch, run_fast,
};
pub use tape::{BLANK, Direction, DirectionError, Tape};
