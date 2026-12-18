//! RG (identity card), São Paulo rule.
//!
//! RG numbering is set by each state and most states publish no check-digit
//! rule. This module implements the São Paulo (SSP-SP) rule, which is also
//! what most test-data tools use: 8 digits weighted 2 to 9 from the left,
//! check digit `11 - (sum mod 11)`, where 10 is written `X` and 11 is `0`.

use rand::Rng;

use crate::digits::{clean, digits_of, digits_to_string, expect_len, reject_repeated, render};
use crate::{Kind, Normalized, ValidationError};

/// `##.###.###-#`
pub const MASK: &str = "##.###.###-#";

fn check_char(base: &[u8]) -> char {
    let sum = crate::digits::weighted_sum(base, &[2, 3, 4, 5, 6, 7, 8, 9]);
    match 11 - sum % 11 {
        10 => 'X',
        11 => '0',
        dv => char::from(b'0' + dv as u8),
    }
}

/// A random RG that passes the São Paulo rule.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, masked: bool) -> String {
    let digits = crate::digits::random_digits(rng, 8);
    let mut value = digits_to_string(&digits);
    value.push(check_char(&digits));
    render(MASK, value, masked)
}

/// Validates an RG against the São Paulo rule. `x` is accepted for `X`.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean(input, |i, c| c.is_ascii_digit() || (i == 8 && c == 'X'))?;
    expect_len(&value, 9, "9")?;
    reject_repeated(&value)?;
    let digits = digits_of(&value[..8]);
    if value.ends_with(check_char(&digits)) {
        let formatted = render(MASK, value.clone(), true);
        Ok(Normalized::new(Kind::Rg, value, formatted))
    } else {
        Err(ValidationError::BadCheckDigit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // 3.021.415-4, a worked example from Portuguese-language explanations
        // of the SP rule, written with 8 digits.
        assert!(validate("03.021.415-4").is_ok());
        assert!(validate("030214154").is_ok());
        // Check digit 10 is written X.
        assert_eq!(validate("10.000.006-x").unwrap().value, "10000006X");
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("03.021.415-5"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("11.111.111-1"),
            Err(ValidationError::RepeatedSequence)
        );
        assert!(matches!(
            validate("0302141X4"),
            Err(ValidationError::InvalidCharacter { character: 'X', .. })
        ));
    }
}
