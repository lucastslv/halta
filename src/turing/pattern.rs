//! Transition read patterns and write actions.

use std::collections::BTreeMap;
use std::fmt;

use thiserror::Error;

use crate::turing::tape::BLANK;

/// Error returned when parsing a read pattern or write action fails.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PatternError {
    /// Combining negation (`!`) and variable assignment (`}`) is forbidden by the spec.
    #[error(
        "invalid read pattern '{0}': cannot combine negation ('!') and variable assignment ('}}')"
    )]
    MixedNegationAndAssignment(String),

    /// Negation syntax requires either `!` (not blank) or `!c` (single char after `!`).
    #[error("invalid negation pattern '{0}': expected '!' or '!<char>'")]
    InvalidNegationPattern(String),

    /// Variable assignment requires `s1,s2,...}v` with single-char candidates and a single-char var.
    #[error("invalid assignment pattern '{0}': expected 's1,s2,...}}v' with single-character symbols")]
    InvalidAssignmentPattern(String),

    /// Read pattern does not match any valid syntax.
    #[error("invalid read pattern '{0}': expected empty string, a single char, '~', '!c', or 's1,s2}}v'")]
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
    /// Matches any symbol except the specified character (`!c`; `!` normalizes to `Not(BLANK)`).
    Not(char),
    /// Matches any symbol in `candidates` and binds the matched symbol to `var` (`s1,s2}v`).
    Assign { candidates: Vec<char>, var: char },
}

impl ReadPattern {
    /// Parses a textual read rule (e.g. from `.jff`).
    ///
    /// - `""` normalizes to `Exact(BLANK)`.
    /// - `"~"` parses as `Wildcard`.
    /// - `"!"` normalizes to `Not(BLANK)`; `"!c"` parses as `Not(c)`.
    /// - `"s1,s2,...}v"` parses as `Assign { candidates, var }`.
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

        if let Some(rest) = raw.strip_prefix('!') {
            if rest.is_empty() {
                return Ok(Self::Not(BLANK));
            }
            let mut chars = rest.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                return Ok(Self::Not(ch));
            }
            return Err(PatternError::InvalidNegationPattern(raw.to_string()));
        }

        if raw.contains('}') {
            return parse_assignment(raw);
        }

        let mut chars = raw.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            Ok(Self::Exact(ch))
        } else {
            Err(PatternError::InvalidReadPattern(raw.to_string()))
        }
    }

    /// Returns `true` if `symbol` satisfies this read pattern.
    pub fn matches(&self, symbol: char) -> bool {
        match self {
            Self::Exact(expected) => symbol == *expected,
            Self::Wildcard => true,
            Self::Not(excluded) => symbol != *excluded,
            Self::Assign { candidates, .. } => candidates.contains(&symbol),
        }
    }

    /// Returns `true` if this pattern matches only [`BLANK`].
    pub const fn is_blank(&self) -> bool {
        matches!(self, Self::Exact(c) if *c == BLANK)
    }

    /// Returns `true` if this pattern is a negation (`!c`).
    pub const fn is_negation(&self) -> bool {
        matches!(self, Self::Not(_))
    }

    /// Returns `true` if `self` and `other` can both match at least one common tape symbol.
    pub fn intersects(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Wildcard, _) | (_, Self::Wildcard) => true,
            (Self::Not(_), Self::Not(_)) => true,
            (Self::Not(excluded), Self::Exact(c)) | (Self::Exact(c), Self::Not(excluded)) => {
                c != excluded
            }
            (Self::Not(excluded), Self::Assign { candidates, .. })
            | (Self::Assign { candidates, .. }, Self::Not(excluded)) => {
                candidates.iter().any(|c| c != excluded)
            }
            (Self::Exact(a), Self::Exact(b)) => a == b,
            (Self::Exact(a), Self::Assign { candidates, .. })
            | (Self::Assign { candidates, .. }, Self::Exact(a)) => candidates.contains(a),
            (
                Self::Assign {
                    candidates: left, ..
                },
                Self::Assign {
                    candidates: right, ..
                },
            ) => left.iter().any(|c| right.contains(c)),
        }
    }

    /// Formats this pattern for `.jff` XML serialization.
    ///
    /// Returns `None` when the pattern is `Exact(BLANK)` (which must be emitted as an empty tag).
    /// Serializes `Not(BLANK)` as `"!"` so literal `□` is never written to XML.
    pub fn to_jff_text(&self) -> Option<String> {
        match self {
            Self::Exact(c) if *c == BLANK => None,
            Self::Exact(c) => Some(c.to_string()),
            Self::Wildcard => Some("~".to_string()),
            Self::Not(c) if *c == BLANK => Some("!".to_string()),
            Self::Not(c) => Some(format!("!{c}")),
            Self::Assign { candidates, var } => Some(format_assignment(candidates, *var)),
        }
    }
}

fn parse_assignment(raw: &str) -> Result<ReadPattern, PatternError> {
    let mut split = raw.split('}');
    let lhs = split.next().unwrap_or("");
    let rhs = split.next().unwrap_or("");
    if split.next().is_some() || lhs.is_empty() {
        return Err(PatternError::InvalidAssignmentPattern(raw.to_string()));
    }

    let mut rhs_chars = rhs.chars();
    let var = match (rhs_chars.next(), rhs_chars.next()) {
        (Some(v), None) if v != '~' => v,
        _ => return Err(PatternError::InvalidAssignmentPattern(raw.to_string())),
    };

    let mut candidates = Vec::new();
    for part in lhs.split(',') {
        let mut chars = part.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => candidates.push(c),
            _ => return Err(PatternError::InvalidAssignmentPattern(raw.to_string())),
        }
    }

    if candidates.is_empty() {
        return Err(PatternError::InvalidAssignmentPattern(raw.to_string()));
    }

    Ok(ReadPattern::Assign { candidates, var })
}

fn format_assignment(candidates: &[char], var: char) -> String {
    let mut out = String::new();
    for (i, &c) in candidates.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.push('}');
    out.push(var);
    out
}

impl fmt::Display for ReadPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exact(c) => write!(f, "{c}"),
            Self::Wildcard => f.write_str("~"),
            Self::Not(c) => write!(f, "!{c}"),
            Self::Assign { candidates, var } => f.write_str(&format_assignment(candidates, *var)),
        }
    }
}

/// Write operation applied to a tape cell during a transition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WriteAction {
    /// Writes a literal character (or the bound value if the char exists in branch `vars`).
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

    /// Resolves the character to write without variable bindings.
    pub const fn resolve(&self, current: char) -> char {
        match self {
            Self::Literal(c) => *c,
            Self::Keep => current,
        }
    }

    /// Resolves the character to write using branch-scoped variable bindings:
    /// 1. `Keep` (`~`) preserves `current`.
    /// 2. If `Literal(c)` is bound in `vars`, writes `vars[c]`.
    /// 3. Otherwise writes literal `c`.
    pub fn resolve_with_vars(&self, current: char, vars: &BTreeMap<char, char>) -> char {
        match self {
            Self::Keep => current,
            Self::Literal(c) => vars.get(c).copied().unwrap_or(*c),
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
        assert_eq!(ReadPattern::parse("!"), Ok(ReadPattern::Not(BLANK)));
        assert_eq!(ReadPattern::parse("!a"), Ok(ReadPattern::Not('a')));
        assert_eq!(
            ReadPattern::parse("a,b}x"),
            Ok(ReadPattern::Assign {
                candidates: vec!['a', 'b'],
                var: 'x',
            })
        );

        assert!(matches!(
            ReadPattern::parse("!a}x"),
            Err(PatternError::MixedNegationAndAssignment(_))
        ));
        assert!(matches!(
            ReadPattern::parse("!ab"),
            Err(PatternError::InvalidNegationPattern(_))
        ));
        assert!(matches!(
            ReadPattern::parse("a,bc}x"),
            Err(PatternError::InvalidAssignmentPattern(_))
        ));
        assert!(matches!(
            ReadPattern::parse("a,b}xy"),
            Err(PatternError::InvalidAssignmentPattern(_))
        ));
        assert!(matches!(
            ReadPattern::parse("}x"),
            Err(PatternError::InvalidAssignmentPattern(_))
        ));
        assert!(matches!(
            ReadPattern::parse("ab"),
            Err(PatternError::InvalidReadPattern(_))
        ));
    }

    #[test]
    fn match_and_intersect_read_patterns() {
        assert!(ReadPattern::Exact('a').matches('a'));
        assert!(!ReadPattern::Exact('a').matches('b'));
        assert!(ReadPattern::Wildcard.matches('a'));
        assert!(ReadPattern::Wildcard.matches(BLANK));

        assert!(ReadPattern::Not(BLANK).matches('a'));
        assert!(!ReadPattern::Not(BLANK).matches(BLANK));
        assert!(ReadPattern::Not('a').matches('b'));
        assert!(!ReadPattern::Not('a').matches('a'));

        let assign = ReadPattern::Assign {
            candidates: vec!['a', 'b'],
            var: 'x',
        };
        assert!(assign.matches('a'));
        assert!(assign.matches('b'));
        assert!(!assign.matches('c'));

        // Intersection checks.
        assert!(!ReadPattern::Not(BLANK).intersects(&ReadPattern::Exact(BLANK)));
        assert!(ReadPattern::Not(BLANK).intersects(&ReadPattern::Exact('a')));
        assert!(ReadPattern::Not('a').intersects(&ReadPattern::Not('b')));
        assert!(ReadPattern::Not('a').intersects(&assign));
        assert!(!ReadPattern::Not('a').intersects(&ReadPattern::Assign {
            candidates: vec!['a'],
            var: 'x',
        }));
        assert!(assign.intersects(&ReadPattern::Exact('b')));
        assert!(!assign.intersects(&ReadPattern::Exact('c')));
        assert!(assign.intersects(&ReadPattern::Wildcard));
    }

    #[test]
    fn jff_text_avoids_literal_blank() {
        assert_eq!(ReadPattern::Exact(BLANK).to_jff_text(), None);
        assert_eq!(ReadPattern::Not(BLANK).to_jff_text().as_deref(), Some("!"));
        assert_eq!(ReadPattern::Not('a').to_jff_text().as_deref(), Some("!a"));
        assert_eq!(
            ReadPattern::Assign {
                candidates: vec!['a', 'b'],
                var: 'x',
            }
            .to_jff_text()
            .as_deref(),
            Some("a,b}x")
        );
    }

    #[test]
    fn parse_and_resolve_write_actions_with_vars() {
        assert_eq!(WriteAction::parse(""), Ok(WriteAction::Literal(BLANK)));
        assert_eq!(WriteAction::parse("b"), Ok(WriteAction::Literal('b')));
        assert_eq!(WriteAction::parse("~"), Ok(WriteAction::Keep));
        assert!(matches!(
            WriteAction::parse("ab"),
            Err(PatternError::InvalidWriteAction(_))
        ));

        let mut vars = BTreeMap::new();
        vars.insert('x', 'a');

        assert_eq!(WriteAction::Literal('x').resolve_with_vars('0', &vars), 'a');
        assert_eq!(WriteAction::Literal('b').resolve_with_vars('0', &vars), 'b');
        assert_eq!(WriteAction::Keep.resolve_with_vars('0', &vars), '0');
    }
}
