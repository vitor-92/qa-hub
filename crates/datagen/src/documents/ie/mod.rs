//! Inscrição Estadual (state taxpayer registration). Each state has its own
//! layout and check-digit rule; this module implements São Paulo, Rio de
//! Janeiro and Minas Gerais from the SINTEGRA specifications.
//!
//! The three layouts have different lengths (SP 12, RJ 8, MG 13), so
//! [`validate`] can tell the state from the input alone.

mod mg;
mod rj;
mod sp;

use rand::{Rng, RngExt};

use crate::digits::{clean_digits, digits_of, reject_repeated, render};
use crate::{Details, Kind, Normalized, Uf, ValidationError};

/// States with an implemented rule.
pub const SUPPORTED: [Uf; 3] = [Uf::Sp, Uf::Rj, Uf::Mg];

struct Rule {
    uf: Uf,
    len: usize,
    mask: &'static str,
    /// Random digits, check digits included.
    generate: fn(&mut dyn FnMut(usize) -> Vec<u8>) -> Vec<u8>,
    check: fn(&[u8]) -> bool,
}

const RULES: [Rule; 3] = [
    Rule {
        uf: Uf::Sp,
        len: 12,
        mask: sp::MASK,
        generate: sp::generate,
        check: sp::is_valid,
    },
    Rule {
        uf: Uf::Rj,
        len: 8,
        mask: rj::MASK,
        generate: rj::generate,
        check: rj::is_valid,
    },
    Rule {
        uf: Uf::Mg,
        len: 13,
        mask: mg::MASK,
        generate: mg::generate,
        check: mg::is_valid,
    },
];

fn rule_for(uf: Uf) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.uf == uf)
}

/// A random valid Inscrição Estadual for `uf`, or `None` when the state is
/// not in [`SUPPORTED`].
pub fn generate<R: Rng + ?Sized>(rng: &mut R, uf: Uf, masked: bool) -> Option<String> {
    let rule = rule_for(uf)?;
    let mut random = |n: usize| crate::digits::random_digits(rng, n);
    let digits = (rule.generate)(&mut random);
    Some(render(
        rule.mask,
        crate::digits::digits_to_string(&digits),
        masked,
    ))
}

/// A random supported state.
pub(crate) fn random_state<R: Rng + ?Sized>(rng: &mut R) -> Uf {
    SUPPORTED[rng.random_range(0..SUPPORTED.len())]
}

/// Validates an Inscrição Estadual of SP, RJ or MG, picking the state by length.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    let rule = RULES
        .iter()
        .find(|r| r.len == value.len())
        .ok_or(ValidationError::WrongLength {
            expected: "8 (RJ), 12 (SP) or 13 (MG)",
            found: value.len(),
        })?;
    check(rule, value)
}

/// Validates an Inscrição Estadual against one state's rule.
pub fn validate_for(uf: Uf, input: &str) -> Result<Normalized, ValidationError> {
    let rule = rule_for(uf).ok_or_else(|| ValidationError::UnknownCode {
        what: "Inscrição Estadual state",
        code: uf.code().to_owned(),
    })?;
    let value = clean_digits(input)?;
    if value.len() != rule.len {
        return Err(ValidationError::WrongLength {
            expected: match uf {
                Uf::Rj => "8",
                Uf::Sp => "12",
                _ => "13",
            },
            found: value.len(),
        });
    }
    check(rule, value)
}

fn check(rule: &Rule, value: String) -> Result<Normalized, ValidationError> {
    reject_repeated(&value)?;
    if !(rule.check)(&digits_of(&value)) {
        return Err(ValidationError::BadCheckDigit);
    }
    let formatted = render(rule.mask, value.clone(), true);
    Ok(Normalized::new(Kind::InscricaoEstadual, value, formatted)
        .with(Details::State { uf: rule.uf }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid_examples_from_sintegra() {
        let sp = validate("110.042.490.114").unwrap();
        assert_eq!(sp.details, Some(Details::State { uf: Uf::Sp }));
        let rj = validate("99.999.99-3").unwrap();
        assert_eq!(rj.details, Some(Details::State { uf: Uf::Rj }));
        let mg = validate("062.307.904/0081").unwrap();
        assert_eq!(mg.details, Some(Details::State { uf: Uf::Mg }));
        assert_eq!(mg.value, "0623079040081");
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("110.042.490.115"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("110.042.480.114"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(validate("99.999.99-4"), Err(ValidationError::BadCheckDigit));
        assert_eq!(
            validate("062.307.904/0082"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("062.307.904/0091"),
            Err(ValidationError::BadCheckDigit)
        );
        assert!(matches!(
            validate("123"),
            Err(ValidationError::WrongLength { .. })
        ));
        assert!(matches!(
            validate_for(Uf::Sp, "99.999.99-3"),
            Err(ValidationError::WrongLength { .. })
        ));
        assert!(matches!(
            validate_for(Uf::Ba, "99.999.99-3"),
            Err(ValidationError::UnknownCode { .. })
        ));
    }

    #[test]
    fn unsupported_state_generates_nothing() {
        assert!(generate(&mut crate::test_rng(0), Uf::Ba, false).is_none());
    }
}
