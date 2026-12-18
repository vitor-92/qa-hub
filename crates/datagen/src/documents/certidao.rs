//! Matrícula of civil registry certificates (certidão de nascimento,
//! casamento, óbito): 32 digits defined by CNJ Provimento 2 and 3/2009.
//!
//! Layout: registry office CNS (6), collection (2, `01` own), service (2,
//! `55` civil registry), year (4), book type (1), book (5), page (3),
//! entry (7), check digits (2). Each check digit is a weighted sum mod 11
//! whose weights run 2, 3, ..., 10, 0, 1, 2, ... ending at 10 on the last
//! digit before it; a remainder of 10 becomes 1.

use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};

use crate::digits::{
    clean_digits, digits_of, digits_to_string, expect_len, random_digits, reject_repeated, render,
};
use crate::{Details, Kind, Normalized, ValidationError};

/// `###### ## ## #### # ##### ### ####### ##`
pub const MASK: &str = "###### ## ## #### # ##### ### ####### ##";

/// Which certificate a matrícula belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum CertificateType {
    /// Certidão de nascimento, book type 1.
    Birth,
    /// Certidão de casamento, book type 2.
    Marriage,
    /// Certidão de óbito, book type 4.
    Death,
}

impl CertificateType {
    /// Every type.
    pub const ALL: [CertificateType; 3] = [Self::Birth, Self::Marriage, Self::Death];

    /// The book type digit at position 15.
    pub fn book_type(self) -> u8 {
        match self {
            Self::Birth => 1,
            Self::Marriage => 2,
            Self::Death => 4,
        }
    }

    fn from_book_type(digit: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.book_type() == digit)
    }
}

fn check_digit(digits: &[u8]) -> u8 {
    let mut weight = 32 - digits.len() as u32;
    let mut sum = 0;
    for &d in digits {
        sum += u32::from(d) * weight;
        weight = if weight >= 10 { 0 } else { weight + 1 };
    }
    let r = sum % 11;
    if r == 10 { 1 } else { r as u8 }
}

fn check_digits(first30: &[u8]) -> [u8; 2] {
    let first = check_digit(first30);
    let mut with_first = first30[..30].to_vec();
    with_first.push(first);
    [first, check_digit(&with_first)]
}

fn push_number(digits: &mut Vec<u8>, value: u32, width: usize) {
    let text = format!("{value:0width$}");
    digits.extend(digits_of(&text));
}

/// A random valid matrícula registered between 1980 and `max_year`.
pub fn generate<R: Rng + ?Sized>(
    rng: &mut R,
    certificate: Option<CertificateType>,
    max_year: i32,
    masked: bool,
) -> String {
    let certificate = certificate
        .unwrap_or_else(|| CertificateType::ALL[rng.random_range(0..CertificateType::ALL.len())]);
    let mut digits = random_digits(rng, 6);
    digits.extend([0, 1, 5, 5]);
    let year = rng.random_range(1980..=max_year.max(1980));
    push_number(&mut digits, year as u32, 4);
    digits.push(certificate.book_type());
    push_number(&mut digits, rng.random_range(1..=999), 5);
    push_number(&mut digits, rng.random_range(1..=300), 3);
    push_number(&mut digits, rng.random_range(1..=99_999), 7);
    let dv = check_digits(&digits);
    digits.extend(dv);
    render(MASK, digits_to_string(&digits), masked)
}

/// Validates a 32-digit matrícula.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    expect_len(&value, 32, "32")?;
    reject_repeated(&value)?;
    let digits = digits_of(&value);
    if check_digits(&digits[..30]) != digits[30..] {
        return Err(ValidationError::BadCheckDigit);
    }
    let year = value[10..14].parse().unwrap_or(0);
    let details = Details::Certidao {
        registry_office: value[..6].to_owned(),
        year,
        book_type: digits[14],
        certificate: CertificateType::from_book_type(digits[14]),
    };
    let formatted = render(MASK, value.clone(), true);
    Ok(Normalized::new(Kind::Certidao, value, formatted).with(details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // The matrícula used to illustrate the layout in registry-office
        // material and in validate-docbr's mask test.
        let ok = validate("104539 01 55 2013 1 00012 021 0000123 21").unwrap();
        assert_eq!(
            ok.details,
            Some(Details::Certidao {
                registry_office: "104539".into(),
                year: 2013,
                book_type: 1,
                certificate: Some(CertificateType::Birth),
            })
        );
        // Examples from the validate-docbr test suite.
        for m in [
            "27610201552018226521370659786633",
            "63060821463869579066392970487611",
            "97515678689669694256003642679211",
        ] {
            assert!(validate(m).is_ok(), "{m}");
        }
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("27610201552018226521370659786630"),
            Err(ValidationError::BadCheckDigit)
        );
        assert!(matches!(
            validate("3467875434578764345789654"),
            Err(ValidationError::WrongLength { .. })
        ));
    }
}
