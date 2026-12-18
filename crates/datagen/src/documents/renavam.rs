//! RENAVAM, the national vehicle registry code: 10 digits and a check
//! digit. The first 10 digits are weighted 3, 2, 9, 8, 7, 6, 5, 4, 3, 2;
//! the check digit is `(sum * 10) mod 11`, with 10 written as 0 (DENATRAN).
//! Old 9-digit codes are accepted and left-padded with zeros.

use rand::Rng;

use crate::digits::{
    clean_digits, digits_of, digits_to_string, random_digits, reject_repeated, weighted_sum,
};
use crate::{Kind, Normalized, ValidationError};

fn check_digit(base: &[u8]) -> u8 {
    let dv = weighted_sum(base, &[3, 2, 9, 8, 7, 6, 5, 4, 3, 2]) * 10 % 11;
    if dv == 10 { 0 } else { dv as u8 }
}

/// A random valid 11-digit RENAVAM. RENAVAM has no mask.
pub fn generate<R: Rng + ?Sized>(rng: &mut R) -> String {
    let mut digits = random_digits(rng, 10);
    digits.push(check_digit(&digits));
    digits_to_string(&digits)
}

/// Validates an 11-digit RENAVAM, or a 9-digit one from before 2013.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let mut value = clean_digits(input)?;
    match value.len() {
        11 => {}
        9 => value.insert_str(0, "00"),
        found => {
            return Err(ValidationError::WrongLength {
                expected: "9 or 11",
                found,
            });
        }
    }
    reject_repeated(&value)?;
    let digits = digits_of(&value);
    if check_digit(&digits[..10]) != digits[10] {
        return Err(ValidationError::BadCheckDigit);
    }
    Ok(Normalized::new(Kind::Renavam, value.clone(), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // Examples from the validate-docbr test suite.
        for renavam in [
            "13824652268",
            "08543317523",
            "09769017014",
            "01993520012",
            "04598137389",
            "05204907510",
        ] {
            assert!(validate(renavam).is_ok(), "{renavam}");
        }
        // A pre-2013 9-digit code.
        assert_eq!(validate("639884962").unwrap().value, "00639884962");
    }

    #[test]
    fn known_invalid() {
        for bad in ["38872054170", "40999838209", "31789431480", "38919643060"] {
            assert_eq!(validate(bad), Err(ValidationError::BadCheckDigit), "{bad}");
        }
        assert_eq!(
            validate("00000000000"),
            Err(ValidationError::RepeatedSequence)
        );
        assert!(matches!(
            validate("1234567890"),
            Err(ValidationError::WrongLength { found: 10, .. })
        ));
    }
}
