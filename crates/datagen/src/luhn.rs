//! The Luhn (mod 10) algorithm used by payment cards (ISO/IEC 7812-1).

use crate::digits::{clean_digits, digits_of};

/// The Luhn check digit for `payload`, the digits without the check digit.
///
/// ```
/// assert_eq!(qa_hub_datagen::luhn_check_digit(&[7, 9, 9, 2, 7, 3, 9, 8, 7, 1]), 3);
/// ```
pub fn luhn_check_digit(payload: &[u8]) -> u8 {
    let sum: u32 = payload
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            let d = u32::from(d);
            if i % 2 == 0 {
                let doubled = d * 2;
                if doubled > 9 { doubled - 9 } else { doubled }
            } else {
                d
            }
        })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

/// Whether `input` passes the Luhn check. Spaces, dots and hyphens are
/// ignored; any other non-digit, or fewer than two digits, fails.
///
/// ```
/// assert!(qa_hub_datagen::is_luhn_valid("7992 7398 713"));
/// assert!(!qa_hub_datagen::is_luhn_valid("7992 7398 710"));
/// ```
pub fn is_luhn_valid(input: &str) -> bool {
    let Ok(clean) = clean_digits(input) else {
        return false;
    };
    let digits = digits_of(&clean);
    match digits.split_last() {
        Some((&check, payload)) if !payload.is_empty() => luhn_check_digit(payload) == check,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wikipedia_example() {
        // The worked example from the Luhn algorithm article.
        assert!(is_luhn_valid("79927398713"));
        for wrong in 0..10 {
            if wrong != 3 {
                assert!(!is_luhn_valid(&format!("7992739871{wrong}")));
            }
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(!is_luhn_valid(""));
        assert!(!is_luhn_valid("0"));
        assert!(!is_luhn_valid("4111a1111"));
    }
}
