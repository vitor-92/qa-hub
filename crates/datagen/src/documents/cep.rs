//! CEP, the postal code: 8 digits with no check digit. Validation checks
//! that the code falls in the range Correios assigns to a state.

use rand::{Rng, RngExt};

use crate::digits::{clean_digits, expect_len, reject_repeated, render};
use crate::{Details, Kind, Normalized, Uf, ValidationError};

/// `#####-###`
pub const MASK: &str = "#####-###";

/// A random CEP inside the state's Correios range.
pub(crate) fn generate_number<R: Rng + ?Sized>(rng: &mut R, uf: Uf) -> u32 {
    let ranges = uf.info().cep_ranges;
    let (low, high) = ranges[rng.random_range(0..ranges.len())];
    let cep = rng.random_range(low..=high);
    if reject_repeated(&format!("{cep:08}")).is_err() {
        // 11111-111 and friends; step to a neighbour inside the range.
        if cep < high { cep + 1 } else { cep - 1 }
    } else {
        cep
    }
}

/// A random CEP, in `uf` when given.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, uf: Option<Uf>, masked: bool) -> String {
    let uf = uf.unwrap_or_else(|| Uf::ALL[rng.random_range(0..Uf::ALL.len())]);
    render(MASK, format!("{:08}", generate_number(rng, uf)), masked)
}

/// Validates a CEP and finds its state.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    expect_len(&value, 8, "8")?;
    reject_repeated(&value)?;
    let number: u32 = value.parse().unwrap_or(0);
    let uf = Uf::from_cep(number).ok_or_else(|| ValidationError::UnknownCode {
        what: "CEP range",
        code: value.clone(),
    })?;
    let formatted = render(MASK, value.clone(), true);
    Ok(Normalized::new(Kind::Cep, value, formatted).with(Details::State { uf }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid() {
        // Avenida Paulista, São Paulo, and Praça dos Três Poderes, Brasília.
        let sp = validate("01310-100").unwrap();
        assert_eq!(sp.details, Some(Details::State { uf: Uf::Sp }));
        let df = validate("70150900").unwrap();
        assert_eq!(df.formatted, "70150-900");
        assert_eq!(df.details, Some(Details::State { uf: Uf::Df }));
    }

    #[test]
    fn known_invalid() {
        assert!(matches!(
            validate("00999-999"),
            Err(ValidationError::UnknownCode { .. })
        ));
        assert_eq!(
            validate("22222-222"),
            Err(ValidationError::RepeatedSequence)
        );
        assert!(matches!(
            validate("1310-100"),
            Err(ValidationError::WrongLength { .. })
        ));
    }
}
