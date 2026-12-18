//! Vehicle plates: the old format `LLL-NNNN` and the Mercosul format
//! `LLLNLNN` (in use since 2018). Plates have no check digit.

use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};

use crate::digits::{clean, expect_len};
use crate::{Details, Kind, Normalized, ValidationError};

/// Plate layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum PlateFormat {
    /// Three letters, four digits, written `ABC-1234`.
    Old,
    /// Three letters, digit, letter, two digits, written `ABC1D23`.
    Mercosul,
}

fn letter<R: Rng + ?Sized>(rng: &mut R) -> char {
    char::from(b'A' + rng.random_range(0..26u8))
}

fn digit<R: Rng + ?Sized>(rng: &mut R) -> char {
    char::from(b'0' + rng.random_range(0..10u8))
}

/// A random plate. The mask only adds the hyphen of the old format;
/// Mercosul plates are written without separators.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, format: Option<PlateFormat>, masked: bool) -> String {
    let format = format.unwrap_or_else(|| {
        if rng.random_bool(0.5) {
            PlateFormat::Old
        } else {
            PlateFormat::Mercosul
        }
    });
    let mut plate: String = (0..3).map(|_| letter(rng)).collect();
    plate.push(digit(rng));
    plate.push(match format {
        PlateFormat::Old => digit(rng),
        PlateFormat::Mercosul => letter(rng),
    });
    plate.push(digit(rng));
    plate.push(digit(rng));
    if masked { format_plate(&plate) } else { plate }
}

fn format_plate(plate: &str) -> String {
    if plate.as_bytes().get(4).is_some_and(u8::is_ascii_digit) {
        format!("{}-{}", &plate[..3], &plate[3..])
    } else {
        plate.to_owned()
    }
}

/// Validates a plate in either format, with or without the hyphen.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean(input, |_, c| c.is_ascii_alphanumeric())?;
    expect_len(&value, 7, "7")?;
    let b = value.as_bytes();
    let shape_ok = b[..3].iter().all(u8::is_ascii_uppercase)
        && b[3].is_ascii_digit()
        && b[5..].iter().all(u8::is_ascii_digit);
    if !shape_ok {
        return Err(ValidationError::InvalidFormat {
            reason: "a plate is three letters, a digit, a letter or digit, and two digits",
        });
    }
    let (format, mercosul_equivalent) = if b[4].is_ascii_digit() {
        // The old-to-Mercosul conversion maps the 5th digit 0-9 to A-J.
        let mut converted = value.clone().into_bytes();
        converted[4] = b'A' + (b[4] - b'0');
        let converted = String::from_utf8_lossy(&converted).into_owned();
        (PlateFormat::Old, Some(converted))
    } else {
        (PlateFormat::Mercosul, None)
    };
    let formatted = format_plate(&value);
    Ok(
        Normalized::new(Kind::Plate, value, formatted).with(Details::Plate {
            format,
            mercosul_equivalent,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // BRA2E19 is the plate shown in Mercosul plate announcements.
        let mercosul = validate("BRA2E19").unwrap();
        assert_eq!(mercosul.formatted, "BRA2E19");
        let old = validate("abc-1234").unwrap();
        assert_eq!(old.value, "ABC1234");
        assert_eq!(old.formatted, "ABC-1234");
        assert_eq!(
            old.details,
            Some(Details::Plate {
                format: PlateFormat::Old,
                mercosul_equivalent: Some("ABC1C34".into())
            })
        );
    }

    #[test]
    fn known_invalid() {
        for bad in ["AB12345", "ABCD123", "ABC1DE3", "1BC1234"] {
            assert!(
                matches!(validate(bad), Err(ValidationError::InvalidFormat { .. })),
                "{bad}"
            );
        }
        assert!(matches!(
            validate("ABC123"),
            Err(ValidationError::WrongLength { .. })
        ));
    }
}
