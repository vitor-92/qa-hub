//! Small helpers shared by the document modules: input cleaning, masks and
//! weighted sums.

use rand::{Rng, RngExt};

use crate::ValidationError;

/// Characters treated as mask punctuation and ignored by validators.
const SEPARATORS: [char; 4] = ['.', '-', '/', ' '];

/// Trims `input`, drops mask separators and upper-cases letters.
///
/// `allowed` receives the index the character will have in the output and
/// the upper-cased character; returning `false` rejects the input.
pub(crate) fn clean(
    input: &str,
    allowed: impl Fn(usize, char) -> bool,
) -> Result<String, ValidationError> {
    let trimmed = input.trim();
    let mut out = String::with_capacity(trimmed.len());
    for (position, character) in trimmed.chars().enumerate() {
        if SEPARATORS.contains(&character) {
            continue;
        }
        let upper = character.to_ascii_uppercase();
        if !allowed(out.len(), upper) {
            return Err(ValidationError::InvalidCharacter {
                character,
                position,
            });
        }
        out.push(upper);
    }
    if out.is_empty() {
        Err(ValidationError::Empty)
    } else {
        Ok(out)
    }
}

/// [`clean`] that accepts digits only.
pub(crate) fn clean_digits(input: &str) -> Result<String, ValidationError> {
    clean(input, |_, c| c.is_ascii_digit())
}

/// Fails with [`ValidationError::WrongLength`] unless `value` has `len` characters.
pub(crate) fn expect_len(
    value: &str,
    len: usize,
    expected: &'static str,
) -> Result<(), ValidationError> {
    if value.len() == len {
        Ok(())
    } else {
        Err(ValidationError::WrongLength {
            expected,
            found: value.len(),
        })
    }
}

/// Fails with [`ValidationError::RepeatedSequence`] when every character is equal.
pub(crate) fn reject_repeated(value: &str) -> Result<(), ValidationError> {
    let mut bytes = value.bytes();
    match bytes.next() {
        Some(first) if value.len() > 1 && bytes.all(|b| b == first) => {
            Err(ValidationError::RepeatedSequence)
        }
        _ => Ok(()),
    }
}

/// Numeric values of an ASCII digit string. Call only on cleaned input.
pub(crate) fn digits_of(value: &str) -> Vec<u8> {
    value.bytes().map(|b| b.wrapping_sub(b'0')).collect()
}

/// Renders digit values back into a string.
pub(crate) fn digits_to_string(digits: &[u8]) -> String {
    digits.iter().map(|d| char::from(b'0' + d % 10)).collect()
}

/// `n` uniformly random digits, never all equal when `n > 1`.
pub(crate) fn random_digits<R: Rng + ?Sized>(rng: &mut R, n: usize) -> Vec<u8> {
    let mut digits: Vec<u8> = (0..n).map(|_| rng.random_range(0..10u8)).collect();
    break_repetition(&mut digits);
    digits
}

/// Changes the first digit when every digit is equal, so generated bases
/// never produce a known-invalid repeated sequence.
pub(crate) fn break_repetition(digits: &mut [u8]) {
    if let Some((&first, rest)) = digits.split_first()
        && !rest.is_empty()
        && rest.iter().all(|&d| d == first)
    {
        digits[0] = (first + 1) % 10;
    }
}

/// `sum(digits[i] * weights[i])`, over the shorter of the two.
pub(crate) fn weighted_sum(digits: &[u8], weights: &[u32]) -> u32 {
    digits
        .iter()
        .zip(weights)
        .map(|(&d, &w)| u32::from(d) * w)
        .sum()
}

/// The most common mod-11 rule: remainder 0 or 1 gives 0, otherwise `11 - r`.
pub(crate) fn mod11(sum: u32) -> u8 {
    let r = sum % 11;
    if r < 2 { 0 } else { (11 - r) as u8 }
}

/// Fills `#` placeholders in `mask` with the characters of `value`.
pub(crate) fn apply_mask(mask: &str, value: &str) -> String {
    let mut chars = value.chars();
    let mut out = String::with_capacity(mask.len());
    for m in mask.chars() {
        if m == '#' {
            match chars.next() {
                Some(c) => out.push(c),
                None => break,
            }
        } else {
            out.push(m);
        }
    }
    out.extend(chars);
    out
}

/// `apply_mask` when `masked`, otherwise the value unchanged.
pub(crate) fn render(mask: &str, value: String, masked: bool) -> String {
    if masked {
        apply_mask(mask, &value)
    } else {
        value
    }
}

/// The shape of a string: every letter or digit becomes `#`.
pub(crate) fn shape(input: &str) -> String {
    input
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { '#' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_drops_separators_and_reports_position() {
        assert_eq!(clean_digits(" 529.982.247-25 ").unwrap(), "52998224725");
        assert_eq!(
            clean_digits("12a").unwrap_err(),
            ValidationError::InvalidCharacter {
                character: 'a',
                position: 2
            }
        );
        assert_eq!(clean_digits(" .-/ ").unwrap_err(), ValidationError::Empty);
    }

    #[test]
    fn mask_round_trip() {
        assert_eq!(apply_mask("###.###-##", "12345678"), "123.456-78");
        assert_eq!(shape("123.456-78"), "###.###-##");
    }

    #[test]
    fn repetition_is_broken() {
        let mut digits = [7, 7, 7];
        break_repetition(&mut digits);
        assert_eq!(digits, [8, 7, 7]);
        assert!(reject_repeated("777").is_err());
        assert!(reject_repeated("787").is_ok());
    }
}
