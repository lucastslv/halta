//! Transition read patterns and write actions.

use std::fmt;

use thiserror::Error;

use crate::turing::tape::BLANK;

/// Error returned when parsing a read pattern or write action fails.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PatternError {
    /// Combining negation (`!`) and variable assignment (`}`) is forbidden by the spec.
    #[error("invalid read pattern '{0}': cannot combine negation ('!') and variable assignment ('}}')")]
    MixedNegationAndAssignment(String),

    /// Advanced P1 patterns (`!c`, `a,b}x`) are not yet enabled in P0.
    #[error("unsupported read pattern '{0}': negation and variable assignment are planned for P1")]
    UnsupportedPattern(String),

    /// Read pattern does not match any valid syntax.
    #[error("invalid read pattern '{0}': expected a single character, empty string, or '~'")]
    InvalidReadPattern(String),

    /// Write action must be empty (blank) or a single character.
    #[error("invalid write action '{0}': expected empty string or a single character")]
    InvalidWriteAction(String),
}

/// Pattern matched against the symbol under a tape head.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReadPattern {
    /// Matches an exact symbol (including [`BLANK`]).
    Exact(char),
    /// Matches any symbol, including [`BLANK`] (`~`).
    Wildcard,
}

impl ReadPattern {
    /// Parses a textual read rule (e.g. from `.jff`).
    ///
    /// - `""` normalizes to `Exact(BLANK)`.
    /// - `"~"` parses as `Wildcard`.
    /// - Single characters parse as `Exact(c)`.
    pub fn parse(raw: &str) -> Result<Self, PatternError> {
        if raw.is_empty() {
            return Ok(Self::Exact(BLANK));
        }
        if raw == "~" {
            return Ok(Self::Wildcard);
        }
        if raw.contains('!') && raw.contains('}') {
            return Err(PatternError::MixedNegationAndAssignment(raw.to_string()));
        }
        if raw.starts_with('!') || raw.contains('}') {
            return Err(PatternError::UnsupportedPattern(raw.to_string()));
        }

        let mut chars = raw.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            Ok(Self::Exact(ch))
        } else {
            Err(PatternError::InvalidReadPattern(raw.to_string()))
        }
    }

    /// Returns `true` if `symbol` satisfies this read pattern.
    pub const fn matches(&self, symbol: char) -> bool {
        match self {
            Self::Exact(expected) => symbol == *expected,
            Self::Wildcard => true,
        }
    }

    /// Returns `true` if this pattern matches only [`BLANK`].
    pub const fn is_blank(&self) -> bool {
        matches!(self, Self::Exact(c) if *c == BLANK)
    }
}

impl fmt::Display for ReadPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exact(c) => write!(f, "{c}"),
            Self::Wildcard => f.write_str("~"),
        }
    }
}

/// Write operation applied to a tape cell during a transition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WriteAction {
    /// Writes a literal character (including [`BLANK`]).
    Literal(char),
    /// Keeps the symbol that was just read intact (`~`).
    Keep,
}

impl WriteAction {
    /// Parses a textual write action (e.g. from `.jff`).
    ///
    /// - `""` normalizes to `Literal(BLANK)`.
    /// - `"~"` parses as `Keep`.
    /// - Single characters parse as `Literal(c)`.
    pub fn parse(raw: &str) -> Result<Self, PatternError> {
        if raw.is_empty() {
            return Ok(Self::Literal(BLANK));
        }
        if raw == "~" {
            return Ok(Self::Keep);
        }

        let mut chars = raw.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            Ok(Self::Literal(ch))
        } else {
            Err(PatternError::InvalidWriteAction(raw.to_string()))
        }
    }

    /// Resolves the character to write given the previously read symbol.
    pub const fn resolve(&self, current: char) -> char {
        match self {
            Self::Literal(c) => *c,
            Self::Keep => current,
        }
    }

    /// Returns `true` if this action writes [`BLANK`].
    pub const fn is_blank(&self) -> bool {
        matches!(self, Self::Literal(c) if *c == BLANK)
    }
}

impl fmt::Display for WriteAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Literal(c) => write!(f, "{c}"),
            Self::Keep => f.write_str("~"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_read_patterns() {
        assert_eq!(ReadPattern::parse(""), Ok(ReadPattern::Exact(BLANK)));
        assert_eq!(ReadPattern::parse("a"), Ok(ReadPattern::Exact('a')));
        assert_eq!(ReadPattern::parse("~"), Ok(ReadPattern::Wildcard));
        assert!(matches!(
            ReadPattern::parse("!a}x"),
            Err(PatternError::MixedNegationAndAssignment(_))
        ));
        assert!(matches!(
            ReadPattern::parse("ab"),
            Err(PatternError::InvalidReadPattern(_))
        ));
    }

    #[test]
    fn match_read_patterns() {
        assert!(ReadPattern::Exact('a').matches('a'));
        assert!(!ReadPattern::Exact('a').matches('b'));
        assert!(ReadPattern::Wildcard.matches('a'));
        assert!(ReadPattern::Wildcard.matches(BLANK));
    }

    #[test]
    fn parse_and_resolve_write_actions() {
        assert_eq!(WriteAction::parse(""), Ok(WriteAction::Literal(BLANK)));
        assert_eq!(WriteAction::parse("b"), Ok(WriteAction::Literal('b')));
        assert_eq!(WriteAction::parse("~"), Ok(WriteAction::Keep));
        assert!(matches!(
            WriteAction::parse("ab"),
            Err(PatternError::InvalidWriteAction(_))
        ));

        assert_eq!(WriteAction::Literal('b').resolve('a'), 'b');
        assert_eq!(WriteAction::Keep.resolve('a'), 'a');
        assert_eq!(WriteAction::Keep.resolve(BLANK), BLANK);
    }
}
