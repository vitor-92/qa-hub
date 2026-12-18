//! Error types returned by validators and generators.

use serde::Serialize;
use thiserror::Error;

use crate::{Kind, Uf};

/// Why an input is not a valid document.
///
/// Serializes with an `error` tag, for example
/// `{"error":"wrong_length","expected":"11","found":10}`, so an HTTP layer
/// can return it as is.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum ValidationError {
    /// Nothing left after trimming whitespace and mask separators.
    #[error("the input is empty")]
    Empty,
    /// A character that is neither part of the document nor a mask separator.
    #[error("invalid character {character:?} at position {position}")]
    InvalidCharacter {
        /// The offending character, as typed.
        character: char,
        /// Zero-based position in the trimmed input, counted in characters.
        position: usize,
    },
    /// The document has the wrong number of significant characters.
    #[error("expected {expected} characters, found {found}")]
    WrongLength {
        /// Accepted length or lengths, e.g. `"11"` or `"13, 16 or 19"`.
        expected: &'static str,
        /// Significant characters found after removing the mask.
        found: usize,
    },
    /// Every character is the same, e.g. `111.111.111-11`. These pass some
    /// check-digit rules but are never issued.
    #[error("all characters are equal, a known-invalid sequence")]
    RepeatedSequence,
    /// The check digit or digits do not match the rest of the document.
    #[error("the check digit does not match")]
    BadCheckDigit,
    /// The characters are allowed but not in this arrangement.
    #[error("invalid format: {reason}")]
    InvalidFormat {
        /// A short English explanation.
        reason: &'static str,
    },
    /// A code inside the document (a state, a bank, a CEP range) is unknown.
    #[error("unknown {what}: {code}")]
    UnknownCode {
        /// What the code identifies, e.g. `"bank code"`.
        what: &'static str,
        /// The code as found in the input.
        code: String,
    },
    /// The kind is a generated record (person, company, address), not a
    /// document with a validation rule.
    #[error("{kind} has no validation rule")]
    NotValidatable {
        /// The kind that was asked for.
        kind: Kind,
    },
}

/// Why a generation request was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum GenerateError {
    /// More items than [`MAX_BATCH`](crate::MAX_BATCH) were requested.
    #[error("{requested} items requested, the maximum is {max}")]
    TooMany {
        /// Requested count.
        requested: usize,
        /// The cap, [`MAX_BATCH`](crate::MAX_BATCH).
        max: usize,
    },
    /// `min_age` is greater than `max_age`, or `max_age` is above
    /// [`MAX_AGE`](crate::MAX_AGE).
    #[error("invalid age range {min}..={max}")]
    InvalidAgeRange {
        /// Requested minimum age.
        min: u8,
        /// Requested maximum age.
        max: u8,
    },
    /// The kind has no rule for the requested state, e.g. an Inscrição
    /// Estadual for a state other than SP, RJ or MG.
    #[error("{kind} is not supported for {uf}")]
    UnsupportedUf {
        /// The kind that was asked for.
        kind: Kind,
        /// The requested state.
        uf: Uf,
    },
}
