//! CPF, the individual taxpayer number: 9 base digits and 2 mod-11 check
//! digits. The 9th digit is the fiscal region of issue.

use rand::{Rng, RngExt};

use crate::digits::{
    clean_digits, digits_of, digits_to_string, expect_len, mod11, random_digits, reject_repeated,
    render, weighted_sum,
};
use crate::{Details, Kind, Normalized, Uf, ValidationError};

/// `###.###.###-##`
pub const MASK: &str = "###.###.###-##";

fn check_digits(base: &[u8]) -> [u8; 2] {
    let first = mod11(weighted_sum(base, &[10, 9, 8, 7, 6, 5, 4, 3, 2]));
    let mut with_first = base[..9].to_vec();
    with_first.push(first);
    let second = mod11(weighted_sum(&with_first, &[11, 10, 9, 8, 7, 6, 5, 4, 3, 2]));
    [first, second]
}

/// A random valid CPF. With `uf`, the 9th digit is that state's fiscal region.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, uf: Option<Uf>, masked: bool) -> String {
    let mut digits = random_digits(rng, 8);
    let region = match uf {
        Some(uf) => uf.cpf_region(),
        None => rng.random_range(0..10),
    };
    digits.push(region);
    crate::digits::break_repetition(&mut digits);
    let dv = check_digits(&digits);
    digits.extend(dv);
    render(MASK, digits_to_string(&digits), masked)
}

/// Validates a CPF, masked or not.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    expect_len(&value, 11, "11")?;
    reject_repeated(&value)?;
    let digits = digits_of(&value);
    if check_digits(&digits[..9]) != digits[9..] {
        return Err(ValidationError::BadCheckDigit);
    }
    let region = digits[8];
    let formatted = render(MASK, value.clone(), true);
    Ok(
        Normalized::new(Kind::Cpf, value, formatted).with(Details::Cpf {
            fiscal_region: region,
            states: Uf::in_cpf_region(region),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // Widely published example CPF.
        let ok = validate("529.982.247-25").unwrap();
        assert_eq!(ok.value, "52998224725");
        assert_eq!(ok.formatted, "529.982.247-25");
        assert_eq!(
            ok.details,
            Some(Details::Cpf {
                fiscal_region: 7,
                states: vec![Uf::Es, Uf::Rj]
            })
        );
        assert!(validate("52998224725").is_ok());
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("529.982.247-24"),
            Err(ValidationError::BadCheckDigit)
        );
        assert_eq!(
            validate("111.111.111-11"),
            Err(ValidationError::RepeatedSequence)
        );
        assert_eq!(
            validate("529.982.247-2"),
            Err(ValidationError::WrongLength {
                expected: "11",
                found: 10
            })
        );
        assert!(matches!(
            validate("529.982.247-2x"),
            Err(ValidationError::InvalidCharacter { character: 'x', .. })
        ));
    }

    #[test]
    fn region_follows_state() {
        let mut rng = crate::test_rng(1);
        for uf in Uf::ALL {
            let cpf = generate(&mut rng, Some(uf), false);
            assert_eq!(cpf.as_bytes()[8] - b'0', uf.cpf_region(), "{uf}");
        }
    }
}
