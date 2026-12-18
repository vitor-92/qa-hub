//! CNH, the driver's licence registration number (número de registro):
//! 9 base digits and 2 check digits.
//!
//! First digit: weights 9 down to 1, `sum mod 11`; a result of 10 becomes 0
//! and sets a discount of 2. Second digit: weights 1 to 9, `sum mod 11`
//! minus the discount (adding 11 when negative), 10 becomes 0. This is the
//! DENATRAN rule as implemented by validate-docbr and most validators.

use rand::Rng;

use crate::digits::{
    clean_digits, digits_of, digits_to_string, expect_len, random_digits, reject_repeated,
    weighted_sum,
};
use crate::{Kind, Normalized, ValidationError};

fn check_digits(base: &[u8]) -> [u8; 2] {
    let mut first = weighted_sum(base, &[9, 8, 7, 6, 5, 4, 3, 2, 1]) % 11;
    let mut discount = 0;
    if first >= 10 {
        first = 0;
        discount = 2;
    }
    let mut second = (weighted_sum(base, &[1, 2, 3, 4, 5, 6, 7, 8, 9]) % 11) as i32 - discount;
    if second < 0 {
        second += 11;
    }
    if second >= 10 {
        second = 0;
    }
    [first as u8, second as u8]
}

/// A random valid CNH number. CNH has no mask.
pub fn generate<R: Rng + ?Sized>(rng: &mut R) -> String {
    let mut digits = random_digits(rng, 9);
    let dv = check_digits(&digits);
    digits.extend(dv);
    digits_to_string(&digits)
}

/// Validates a CNH number.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    expect_len(&value, 11, "11")?;
    reject_repeated(&value)?;
    let digits = digits_of(&value);
    if check_digits(&digits[..9]) != digits[9..] {
        return Err(ValidationError::BadCheckDigit);
    }
    Ok(Normalized::new(Kind::Cnh, value.clone(), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // Examples from the validate-docbr test suite.
        for cnh in [
            "65821310502",
            "658 213 105 02",
            "10764125809",
            "77625261946",
        ] {
            assert!(validate(cnh).is_ok(), "{cnh}");
        }
    }

    #[test]
    fn known_invalid() {
        assert_eq!(validate("78623161668"), Err(ValidationError::BadCheckDigit));
        assert_eq!(
            validate("00000000000"),
            Err(ValidationError::RepeatedSequence)
        );
        assert!(matches!(
            validate("0123 456 789 10"),
            Err(ValidationError::WrongLength { found: 12, .. })
        ));
    }
}
