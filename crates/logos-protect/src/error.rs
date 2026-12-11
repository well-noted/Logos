//! Errors. No message ever carries a cell's value: only the row, the column and what was
//! wrong, so an error printed to a terminal or a log can't leak protected data.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtectError {
    /// The dictionary isn't valid TOML or has a key of the wrong kind.
    Dictionary(String),
    /// The data file isn't a well-formed table. `line` is 1-based in the file.
    Table {
        line: usize,
        problem: &'static str,
    },
    /// A cell can't be transformed. `row` is the 1-based data row (the header is row 0).
    Cell {
        row: usize,
        column: String,
        problem: &'static str,
    },
    /// The file may not be transformed at all (restricted, withdrawn).
    Refused(String),
    /// The pseudonym key can't be read or made. Never carries key bytes.
    Key(String),
    Io(String),
}

impl fmt::Display for ProtectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtectError::Dictionary(m) => write!(f, "dictionary: {m}"),
            ProtectError::Table { line, problem } => write!(f, "data file line {line}: {problem}"),
            ProtectError::Cell {
                row,
                column,
                problem,
            } => write!(f, "row {row}, column `{column}`: {problem}"),
            ProtectError::Refused(m) => write!(f, "refused: {m}"),
            ProtectError::Key(m) => write!(f, "pseudonym key: {m}"),
            ProtectError::Io(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ProtectError {}
