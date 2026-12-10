//! Infinite bidirectional tape and head movement primitives.

use std::collections::VecDeque;
use std::fmt;
use std::hash::{Hash, Hasher};

use thiserror::Error;

/// Reserved blank tape symbol (`□`, U+25A1).
pub const BLANK: char = '\u{25A1}';

/// Error returned when parsing an invalid tape head direction.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid move direction '{0}': expected 'L', 'R', or 'S'")]
pub struct DirectionError(pub String);

/// Movement direction of a Turing Machine tape head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Move one cell to the left.
    Left,
    /// Move one cell to the right.
    Right,
    /// Keep the head on the current cell.
    Stay,
}

impl Direction {
    /// Parses a direction from its canonical `.jff` representation (`L`, `R`, `S`).
    pub fn parse(raw: &str) -> Result<Self, DirectionError> {
        match raw {
            "L" => Ok(Self::Left),
            "R" => Ok(Self::Right),
            "S" => Ok(Self::Stay),
            other => Err(DirectionError(other.to_string())),
        }
    }

    /// Returns the canonical single-letter representation (`"L"`, `"R"`, or `"S"`).
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "L",
            Self::Right => "R",
            Self::Stay => "S",
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Infinite bidirectional tape filled with [`BLANK`] outside written cells.
#[derive(Debug, Clone)]
pub struct Tape {
    cells: VecDeque<char>,
    origin: isize,
    head: isize,
}

impl Default for Tape {
    fn default() -> Self {
        Self::new("")
    }
}

impl Tape {
    /// Creates a new tape initialized with `input` starting at position `0`
    /// and the head positioned at `0`.
    pub fn new(input: &str) -> Self {
        let cells: VecDeque<char> = input.chars().collect();
        Self {
            cells,
            origin: 0,
            head: 0,
        }
    }

    /// Returns the current head position coordinate.
    pub const fn head_position(&self) -> isize {
        self.head
    }

    /// Reads the symbol under the tape head, returning [`BLANK`] for unwritten cells.
    pub fn read(&self) -> char {
        self.cell_at(self.head)
    }

    /// Writes `symbol` to the cell currently under the tape head.
    pub fn write(&mut self, symbol: char) {
        if let Some(idx) = self.index_of(self.head) {
            self.cells[idx] = symbol;
            return;
        }

        // Writing BLANK to an already unwritten cell is a no-op.
        if symbol == BLANK {
            return;
        }

        if self.cells.is_empty() {
            self.origin = self.head;
            self.cells.push_back(symbol);
            return;
        }

        if self.head < self.origin {
            let gap = (self.origin - self.head - 1) as usize;
            for _ in 0..gap {
                self.cells.push_front(BLANK);
            }
            self.cells.push_front(symbol);
            self.origin = self.head;
        } else {
            let end = self.origin + self.cells.len() as isize;
            let gap = (self.head - end) as usize;
            for _ in 0..gap {
                self.cells.push_back(BLANK);
            }
            self.cells.push_back(symbol);
        }
    }

    /// Moves the tape head by one cell according to `direction`.
    pub fn move_head(&mut self, direction: Direction) {
        match direction {
            Direction::Left => self.head -= 1,
            Direction::Right => self.head += 1,
            Direction::Stay => {}
        }
    }

    /// Extracts transducer output: consecutive characters starting at the head
    /// moving right until the first [`BLANK`] (exclusive).
    pub fn output(&self) -> String {
        let Some(start) = self.index_of(self.head) else {
            return String::new();
        };

        self.cells
            .range(start..)
            .copied()
            .take_while(|&c| c != BLANK)
            .collect()
    }

    /// Renders the tape around its non-blank content and current head for educational traces.
    /// The cell under the head is enclosed in brackets (e.g. `a [b] c`).
    pub fn format_window(&self, padding: usize) -> String {
        let (min_pos, max_pos) = match self.non_blank_bounds() {
            Some((first, last)) => {
                let first_pos = self.origin + first as isize;
                let last_pos = self.origin + last as isize;
                (first_pos.min(self.head), last_pos.max(self.head))
            }
            None => (self.head, self.head),
        };

        let start = min_pos - padding as isize;
        let end = max_pos + padding as isize;

        let mut parts = Vec::with_capacity((end - start + 1) as usize);
        for pos in start..=end {
            let c = self.cell_at(pos);
            if pos == self.head {
                parts.push(format!("[{c}]"));
            } else {
                parts.push(c.to_string());
            }
        }
        parts.join(" ")
    }

    /// Reads the symbol at absolute tape coordinate `pos`, returning [`BLANK`]
    /// for unwritten cells.
    pub fn cell_at(&self, pos: isize) -> char {
        self.index_of(pos).map_or(BLANK, |idx| self.cells[idx])
    }

    /// Returns the inclusive `(min_pos, max_pos)` world coordinates of non-blank cells,
    /// or `None` if the tape is entirely blank.
    pub fn content_bounds(&self) -> Option<(isize, isize)> {
        let (first, last) = self.non_blank_bounds()?;
        Some((self.origin + first as isize, self.origin + last as isize))
    }

    fn index_of(&self, pos: isize) -> Option<usize> {
        if pos < self.origin {
            return None;
        }
        let offset = (pos - self.origin) as usize;
        (offset < self.cells.len()).then_some(offset)
    }

    fn non_blank_bounds(&self) -> Option<(usize, usize)> {
        let first = self.cells.iter().position(|&c| c != BLANK)?;
        let last = self.cells.iter().rposition(|&c| c != BLANK)?;
        Some((first, last))
    }
}

impl PartialEq for Tape {
    fn eq(&self, other: &Self) -> bool {
        match (self.non_blank_bounds(), other.non_blank_bounds()) {
            (None, None) => true,
            (Some((s1, e1)), Some((s2, e2))) => {
                let rel_head_1 = self.head - (self.origin + s1 as isize);
                let rel_head_2 = other.head - (other.origin + s2 as isize);
                rel_head_1 == rel_head_2
                    && (e1 - s1) == (e2 - s2)
                    && self.cells.range(s1..=e1).eq(other.cells.range(s2..=e2))
            }
            _ => false,
        }
    }
}

impl Eq for Tape {}

impl Hash for Tape {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self.non_blank_bounds() {
            None => {
                0u8.hash(state);
            }
            Some((start, end)) => {
                1u8.hash(state);
                let rel_head = self.head - (self.origin + start as isize);
                rel_head.hash(state);
                (end - start + 1).hash(state);
                for &c in self.cells.range(start..=end) {
                    c.hash(state);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::DefaultHasher;

    use super::*;

    fn hash_of(tape: &Tape) -> u64 {
        let mut hasher = DefaultHasher::new();
        tape.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn empty_initialization_reads_blank_and_outputs_empty() {
        let tape = Tape::new("");
        assert_eq!(tape.read(), BLANK);
        assert_eq!(tape.output(), "");
    }

    #[test]
    fn text_initialization_reads_first_char_and_outputs_all() {
        let tape = Tape::new("abc");
        assert_eq!(tape.read(), 'a');
        assert_eq!(tape.output(), "abc");
    }

    #[test]
    fn left_expansion_supports_negative_positions() {
        let mut tape = Tape::new("a");
        for _ in 0..3 {
            tape.move_head(Direction::Left);
        }
        tape.write('z');
        for _ in 0..3 {
            tape.move_head(Direction::Right);
        }
        assert_eq!(tape.read(), 'a');
        for _ in 0..3 {
            tape.move_head(Direction::Left);
        }
        assert_eq!(tape.read(), 'z');
        assert_eq!(tape.output(), "z");
    }

    #[test]
    fn right_expansion_reads_blank_and_writes_correctly() {
        let mut tape = Tape::new("a");
        tape.move_head(Direction::Right);
        tape.move_head(Direction::Right);
        assert_eq!(tape.read(), BLANK);
        tape.write('x');
        assert_eq!(tape.read(), 'x');
        assert_eq!(tape.output(), "x");
    }

    #[test]
    fn stay_keeps_head_unchanged() {
        let mut tape = Tape::new("ab");
        tape.move_head(Direction::Stay);
        assert_eq!(tape.head_position(), 0);
        assert_eq!(tape.read(), 'a');
    }

    #[test]
    fn output_stops_at_embedded_blank() {
        let mut tape = Tape::new(&format!("ab{BLANK}cd"));
        assert_eq!(tape.output(), "ab");

        tape.move_head(Direction::Right);
        tape.move_head(Direction::Right);
        assert_eq!(tape.read(), BLANK);
        assert_eq!(tape.output(), "");

        tape.move_head(Direction::Right);
        assert_eq!(tape.read(), 'c');
        assert_eq!(tape.output(), "cd");
    }

    #[test]
    fn normalized_equality_and_hash() {
        let mut padded = Tape::new(&format!("{BLANK}{BLANK}a{BLANK}"));
        padded.move_head(Direction::Right);
        padded.move_head(Direction::Right);
        let compact = Tape::new("a");
        assert_eq!(padded, compact);
        assert_eq!(hash_of(&padded), hash_of(&compact));

        let mut blank_shifted = Tape::new(&format!("{BLANK}{BLANK}{BLANK}"));
        blank_shifted.move_head(Direction::Right);
        blank_shifted.move_head(Direction::Right);
        let blank_zero = Tape::new(&BLANK.to_string());
        assert_eq!(blank_shifted, blank_zero);
        assert_eq!(hash_of(&blank_shifted), hash_of(&blank_zero));

        let head_a = Tape::new("ab");
        let mut head_b = Tape::new("ab");
        head_b.move_head(Direction::Right);
        assert_ne!(head_a, head_b);
    }

    #[test]
    fn cell_at_and_content_bounds_report_world_coordinates() {
        let mut tape = Tape::new("");
        assert_eq!(tape.content_bounds(), None);
        assert_eq!(tape.cell_at(-5), BLANK);

        tape.move_head(Direction::Left);
        tape.move_head(Direction::Left);
        tape.write('x');
        tape.move_head(Direction::Right);
        tape.move_head(Direction::Right);
        tape.move_head(Direction::Right);
        tape.write('y');

        assert_eq!(tape.content_bounds(), Some((-2, 1)));
        assert_eq!(tape.cell_at(-2), 'x');
        assert_eq!(tape.cell_at(0), BLANK);
        assert_eq!(tape.cell_at(1), 'y');
        assert_eq!(tape.cell_at(99), BLANK);
    }
}
