//! Typed errors for `.jff` XML parsing and serialization.

use thiserror::Error;

use crate::turing::{DirectionError, MachineError, PatternError, StateId};

/// Errors produced while reading or writing `.jff` XML documents.
#[derive(Debug, Error)]
pub enum JffError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML error: {0}")]
    Xml(#[from] quick_xml::Error),

    #[error("XML attribute error: {0}")]
    XmlAttr(#[from] quick_xml::events::attributes::AttrError),

    #[error("UTF-8 encoding error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("missing <structure> root element")]
    MissingStructureRoot,

    #[error("missing <type> tag in <structure>")]
    MissingTypeTag,

    #[error("unsupported structure type '{0}': expected 'turing' or 'turingbb'")]
    UnsupportedStructureType(String),

    #[error("cyclic building block reference on tag '<{0}>'")]
    CyclicBlockReference(String),

    #[error("invalid <tapes> value '{0}': expected an integer >= 1")]
    InvalidTapeCount(String),

    #[error("missing required attribute '{attribute}' on <{element}>")]
    MissingAttribute {
        element: &'static str,
        attribute: &'static str,
    },

    #[error("invalid state id '{0}': expected a non-negative integer")]
    InvalidStateId(String),

    #[error("duplicate state id {0}")]
    DuplicateStateId(StateId),

    #[error("unknown state id {0} referenced by transition")]
    UnknownStateId(StateId),

    #[error("multiple states marked with <initial/>")]
    MultipleInitialStates,

    #[error("invalid numeric value '{value}' in <{element}>")]
    InvalidFloat {
        element: &'static str,
        value: String,
    },

    #[error("invalid tape index '{tape}': expected integer in 1..={tape_count}")]
    InvalidTapeIndex { tape: String, tape_count: usize },

    #[error("missing <{element}> inside <transition>")]
    MissingTransitionEndpoint { element: &'static str },

    #[error("{0}")]
    InvalidDirection(#[from] DirectionError),

    #[error("{0}")]
    InvalidPattern(#[from] PatternError),

    #[error("{0}")]
    Machine(#[from] MachineError),
}
