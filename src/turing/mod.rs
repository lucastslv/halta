//! Pure domain model and simulation engine for Turing Machines.

pub mod pattern;
pub mod tape;

pub use pattern::{PatternError, ReadPattern, WriteAction};
pub use tape::{BLANK, Direction, DirectionError, Tape};
