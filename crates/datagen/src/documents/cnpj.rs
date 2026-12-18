//! CNPJ, the company taxpayer number, in both formats.
//!
//! Numeric: 8 root digits, 4 branch digits, 2 check digits. Alphanumeric
//! (issued from July 2026): the first 12 positions may also hold `A`-`Z`.
//! Both use the same mod-11 weights; each character counts as its ASCII
//! code minus 48, so `0`-`9` keep their value and `A` is 17.

use rand::{Rng, RngExt};

use crate::digits::{expect_len, mod11, reject_repeated, render};
use crate::{Details, Kind, Normalized, ValidationError};

/// `##.###.###/####-##`
pub const MASK: &str = "##.###.###/####-##";

const ALPHABET: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const HEAD_OFFICE: &[u8; 4] = b"0001";

fn weighted(chars: &[u8], weights: &[u32]) -> u32 {
    chars
        .iter()
        .zip(weights)
        .map(|(&c, &w)| u32::from(c.wrapping_sub(b'0')) * w)
        .sum()
}

/// Check digits for the first 12 positions, as ASCII bytes.
fn check_digits(first12: &[u8]) -> [u8; 2] {
    let first = mod11(weighted(first12, &[5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2]));
    let mut with_first = first12[..12].to_vec();
    with_first.push(b'0' + first);
    let second = mod11(weighted(
        &with_first,
        &[6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2],
    ));
    [b'0' + first, b'0' + second]
}

/// A random valid head-office CNPJ (branch `0001`). With `alphanumeric`,
/// the root mixes digits and at least one letter.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, alphanumeric: bool, masked: bool) -> String {
    let mut chars: Vec<u8> = if alphanumeric {
        let mut root: Vec<u8> = (0..8)
            .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())])
            .collect();
        let letter = ALPHABET[rng.random_range(10..ALPHABET.len())];
        root[rng.random_range(0..8)] = letter;
        root
    } else {
        crate::digits::random_digits(rng, 8)
            .into_iter()
            .map(|d| b'0' + d)
            .collect()
    };
    chars.extend_from_slice(HEAD_OFFICE);
    let dv = check_digits(&chars);
    chars.extend(dv);
    render(MASK, String::from_utf8_lossy(&chars).into_owned(), masked)
}

/// Validates a numeric or alphanumeric CNPJ, masked or not. Lower-case
/// letters are accepted and normalized to upper case.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = crate::digits::clean(input, |i, c| {
        c.is_ascii_digit() || (i < 12 && c.is_ascii_uppercase())
    })?;
    expect_len(&value, 14, "14")?;
    reject_repeated(&value)?;
    let bytes = value.as_bytes();
    if check_digits(&bytes[..12]) != bytes[12..] {
        return Err(ValidationError::BadCheckDigit);
    }
    let formatted = render(MASK, value.clone(), true);
    let details = Details::Cnpj {
        alphanumeric: bytes.iter().any(u8::is_ascii_uppercase),
        root: value[..8].to_owned(),
        branch: value[8..12].to_owned(),
    };
    Ok(Normalized::new(Kind::Cnpj, value, formatted).with(details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid_numeric() {
        // Classic example used in Receita Federal material and tutorials.
        let ok = validate("11.222.333/0001-81").unwrap();
        assert_eq!(ok.value, "11222333000181");
        assert!(validate("11222333000181").is_ok());
    }

    #[test]
    fn known_valid_alphanumeric() {
        // The example in Receita Federal's alphanumeric CNPJ announcement
        // and Serpro's check-digit guide.
        let ok = validate("12.ABC.345/01DE-35").unwrap();
        assert_eq!(ok.value, "12ABC34501DE35");
        assert_eq!(ok.formatted, "12.ABC.345/01DE-35");
        assert!(matches!(
            ok.details,
            Some(Details::Cnpj {
                alphanumeric: true,
                ..
            })
        ));
        assert!(validate("12abc34501de35").is_ok());
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("11.222.333/0001-82"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("12.ABC.345/01DE-36"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("00.000.000/0000-00"),
            Err(ValidationError::RepeatedSequence)
        );
        // Check digits are always numeric.
        assert!(matches!(
            validate("12ABC34501DE3A"),
            Err(ValidationError::InvalidCharacter { character: 'A', .. })
        ));
    }
}
