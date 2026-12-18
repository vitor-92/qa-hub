//! Título de Eleitor (voter registration): an 8-digit sequence, a 2-digit
//! state code (01 SP to 27 TO, 28 for voters abroad) and 2 check digits.
//!
//! First digit: sequence weighted 2 to 9, `sum mod 11`. Second digit: the
//! state code and the first digit weighted 7, 8, 9, `sum mod 11`. A
//! remainder of 10 becomes 0; for SP (01) and MG (02) a remainder of 0
//! becomes 1. Source: the TSE rule as documented by validate-docbr.

use rand::{Rng, RngExt};

use crate::digits::{
    clean_digits, digits_of, digits_to_string, expect_len, random_digits, reject_repeated, render,
    weighted_sum,
};
use crate::{Details, Kind, Normalized, Uf, ValidationError};

/// `#### #### ####`
pub const MASK: &str = "#### #### ####";

/// Code for voters registered abroad (state "ZZ").
const ABROAD: u8 = 28;

fn adjust(remainder: u32, sp_or_mg: bool) -> u8 {
    match remainder {
        10 => 0,
        0 if sp_or_mg => 1,
        r => r as u8,
    }
}

fn check_digits(sequence: &[u8], uf_code: u8) -> [u8; 2] {
    let sp_or_mg = uf_code == 1 || uf_code == 2;
    let first = adjust(
        weighted_sum(sequence, &[2, 3, 4, 5, 6, 7, 8, 9]) % 11,
        sp_or_mg,
    );
    let second = adjust(
        weighted_sum(&[uf_code / 10, uf_code % 10, first], &[7, 8, 9]) % 11,
        sp_or_mg,
    );
    [first, second]
}

/// A random valid título. Without `uf`, the state is random (never abroad).
pub fn generate<R: Rng + ?Sized>(rng: &mut R, uf: Option<Uf>, masked: bool) -> String {
    let mut digits = random_digits(rng, 8);
    let code = match uf {
        Some(uf) => uf.titulo_code(),
        None => rng.random_range(1..=27),
    };
    let dv = check_digits(&digits, code);
    digits.extend([code / 10, code % 10]);
    digits.extend(dv);
    render(MASK, digits_to_string(&digits), masked)
}

/// Validates a 12-digit título. 13-digit títulos (a 9-digit sequence, used
/// in SP and MG) are not supported.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    expect_len(&value, 12, "12")?;
    reject_repeated(&value)?;
    let digits = digits_of(&value);
    let code = digits[8] * 10 + digits[9];
    if !(1..=ABROAD).contains(&code) {
        return Err(ValidationError::UnknownCode {
            what: "Título de Eleitor state code",
            code: value[8..10].to_owned(),
        });
    }
    if check_digits(&digits[..8], code) != digits[10..] {
        return Err(ValidationError::BadCheckDigit);
    }
    let formatted = render(MASK, value.clone(), true);
    Ok(
        Normalized::new(Kind::TituloEleitor, value, formatted).with(Details::TituloEleitor {
            uf_code: code,
            uf: Uf::from_titulo_code(code),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // Examples from the validate-docbr test suite: SP and abroad.
        let sp = validate("1000 0000 0124").unwrap();
        assert_eq!(
            sp.details,
            Some(Details::TituloEleitor {
                uf_code: 1,
                uf: Some(Uf::Sp)
            })
        );
        let abroad = validate("100000002828").unwrap();
        assert_eq!(
            abroad.details,
            Some(Details::TituloEleitor {
                uf_code: 28,
                uf: None
            })
        );
    }

    #[test]
    fn known_invalid() {
        // State codes 00, 29 and 99 do not exist (validate-docbr).
        for bad in ["100000010000", "100000012909", "100000019903"] {
            assert!(
                matches!(validate(bad), Err(ValidationError::UnknownCode { .. })),
                "{bad}"
            );
        }
        assert_eq!(
            validate("100000000125"),
            Err(ValidationError::BadCheckDigit)
        );
    }

    #[test]
    fn state_is_encoded() {
        let mut rng = crate::test_rng(3);
        for uf in Uf::ALL {
            let titulo = validate(&generate(&mut rng, Some(uf), true)).unwrap();
            assert!(
                matches!(titulo.details, Some(Details::TituloEleitor { uf: Some(u), .. }) if u == uf)
            );
        }
    }
}
