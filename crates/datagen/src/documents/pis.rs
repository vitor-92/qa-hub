//! PIS/PASEP/NIS/NIT, the social integration number: 10 digits and a
//! mod-11 check digit with weights 3, 2, 9, 8, 7, 6, 5, 4, 3, 2. The check
//! digit is `11 - (sum mod 11)`, and 10 or 11 become 0 (Caixa rule).

use rand::Rng;

use crate::digits::{
    clean_digits, digits_of, digits_to_string, expect_len, random_digits, reject_repeated, render,
    weighted_sum,
};
use crate::{Kind, Normalized, ValidationError};

/// `###.#####.##-#`
pub const MASK: &str = "###.#####.##-#";

fn check_digit(base: &[u8]) -> u8 {
    let dv = 11 - weighted_sum(base, &[3, 2, 9, 8, 7, 6, 5, 4, 3, 2]) % 11;
    if dv >= 10 { 0 } else { dv as u8 }
}

/// A random valid PIS.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, masked: bool) -> String {
    let mut digits = random_digits(rng, 10);
    digits.push(check_digit(&digits));
    render(MASK, digits_to_string(&digits), masked)
}

/// Validates a PIS/PASEP/NIS.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    expect_len(&value, 11, "11")?;
    reject_repeated(&value)?;
    let digits = digits_of(&value);
    if check_digit(&digits[..10]) != digits[10] {
        return Err(ValidationError::BadCheckDigit);
    }
    let formatted = render(MASK, value.clone(), true);
    Ok(Normalized::new(Kind::Pis, value, formatted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // The masking example in the validate-docbr test suite.
        let ok = validate("23992734770").unwrap();
        assert_eq!(ok.formatted, "239.92734.77-0");
        assert!(validate("239.92734.77-0").is_ok());
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("239.92734.77-1"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("000.00000.00-0"),
            Err(ValidationError::RepeatedSequence)
        );
    }
}
