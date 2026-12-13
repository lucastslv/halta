//! Error types for loading, validating, and serializing Halta projects (`.halta` and `.jff`).

use thiserror::Error;

use crate::jff::JffError;
use crate::turing::{MachineError, PatternError, StateId};

/// Errors produced when parsing, validating, or writing a [`crate::project::HaltaProject`].
#[derive(Debug, Error)]
pub enum ProjectError {
    /// Filesystem I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON syntax or schema deserialization error in a `.halta` file.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// Underlying `.jff` XML parsing or serialization error.
    #[error(transparent)]
    Jff(#[from] JffError),

    /// Underlying domain model invariant error.
    #[error(transparent)]
    Machine(#[from] MachineError),

    /// Transition read pattern or write action parse error.
    #[error(transparent)]
    InvalidPattern(#[from] PatternError),

    /// Could not determine whether the file is `.halta` or `.jff`.
    #[error("could not detect file format (expected .halta JSON or .jff XML)")]
    UnknownFormat,

    /// The `.halta` document had an unexpected `"format"` identifier.
    #[error("unsupported project format '{0}': expected \"halta\"")]
    UnsupportedFormat(String),

    /// The `.halta` document had an unsupported `"version"`.
    #[error("unsupported .halta version {found} (maximum supported version is {max_supported})")]
    UnsupportedVersion { found: u32, max_supported: u32 },

    /// Machine declared zero tapes.
    #[error("invalid tape count {0}: a Turing Machine must have at least 1 tape")]
    InvalidTapeCount(usize),

    /// Two states in the same machine share the same numeric ID.
    #[error("duplicate state id {0}")]
    DuplicateStateId(StateId),

    /// An initial state, final state, or transition references a state ID that does not exist.
    #[error("unknown state id {0}")]
    UnknownStateId(StateId),

    /// A transition's `ops` array length does not match `machine.tapes`.
    #[error("transition arity mismatch: expected {expected} tape operation(s), got {actual}")]
    TransitionArityMismatch { expected: usize, actual: usize },

    /// An operation's `move` field was not `"L"`, `"R"`, or `"S"`.
    #[error("invalid head direction '{0}': expected 'L', 'R', or 'S'")]
    InvalidDirection(String),

    /// A state, note, or control point had partial or non-finite coordinates.
    #[error("invalid coordinates: {0}")]
    InvalidCoordinates(String),

    /// A test case's `inputs` length did not match the machine's tape count.
    #[error("test case #{index} input arity mismatch: expected {expected} tape(s), got {actual}")]
    TestInputArityMismatch {
        index: usize,
        expected: usize,
        actual: usize,
    },

    /// A test case's `expected_outputs` length did not match the machine's tape count.
    #[error(
        "test case #{index} expected_outputs arity mismatch: expected {expected} tape(s), got {actual}"
    )]
    TestOutputArityMismatch {
        index: usize,
        expected: usize,
        actual: usize,
    },

    /// The `view` block had non-finite pan coordinates or non-positive zoom.
    #[error("invalid canvas view: {0}")]
    InvalidView(String),
}
