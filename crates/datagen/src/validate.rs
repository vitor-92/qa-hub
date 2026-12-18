//! Validation by kind and detection of unknown input.

use crate::digits::shape;
use crate::documents::{cep, certidao, cnh, cnpj, cpf, ie, pis, plate, renavam, rg, titulo};
use crate::finance::{bank, card};
use crate::{Kind, Normalized, ValidationError};

/// Validates `input` as a `kind`, accepting the masked and unmasked forms.
///
/// Returns the canonical value, its masked form and any facts the
/// document encodes. Records (address, person, company) return
/// [`ValidationError::NotValidatable`].
pub fn validate(kind: Kind, input: &str) -> Result<Normalized, ValidationError> {
    match kind {
        Kind::Cpf => cpf::validate(input),
        Kind::Cnpj => cnpj::validate(input),
        Kind::Rg => rg::validate(input),
        Kind::Cnh => cnh::validate(input),
        Kind::TituloEleitor => titulo::validate(input),
        Kind::Pis => pis::validate(input),
        Kind::Renavam => renavam::validate(input),
        Kind::Certidao => certidao::validate(input),
        Kind::InscricaoEstadual => ie::validate(input),
        Kind::Plate => plate::validate(input),
        Kind::CreditCard => card::validate(input),
        Kind::BankAccount => bank::validate(input),
        Kind::Cep => cep::validate(input),
        Kind::Address | Kind::Person | Kind::Company => {
            Err(ValidationError::NotValidatable { kind })
        }
    }
}

/// Kinds tried by [`detect`], most specific first. Kinds with check
/// digits come before CEP, which only has a range check.
const DETECTION_ORDER: [Kind; 13] = [
    Kind::Cnpj,
    Kind::Cpf,
    Kind::CreditCard,
    Kind::Certidao,
    Kind::TituloEleitor,
    Kind::Pis,
    Kind::Cnh,
    Kind::Renavam,
    Kind::InscricaoEstadual,
    Kind::Rg,
    Kind::Plate,
    Kind::BankAccount,
    Kind::Cep,
];

/// Guesses which document `input` is.
///
/// Returns every kind that validates, best guess first. Several kinds
/// share a length and a check-digit scheme, so an unmasked 11-digit
/// string can be a valid CPF and a valid CNH at once; when the input
/// carries a mask, the kind whose mask it matches goes first. An empty
/// result means no rule accepts the input.
///
/// ```
/// use qa_hub_datagen::{Kind, detect};
///
/// let guesses = detect("529.982.247-25");
/// assert_eq!(guesses[0].kind, Kind::Cpf);
/// assert!(detect("not a document").is_empty());
/// ```
pub fn detect(input: &str) -> Vec<Normalized> {
    let mut found: Vec<Normalized> = DETECTION_ORDER
        .into_iter()
        .filter_map(|kind| validate(kind, input).ok())
        .collect();
    let input_shape = shape(input);
    if input_shape.contains(|c: char| c != '#') {
        // Stable sort: mask matches first, otherwise keep the order above.
        found.sort_by_key(|n| shape(&n.formatted) != input_shape);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(input: &str) -> Option<Kind> {
        detect(input).first().map(|n| n.kind)
    }

    #[test]
    fn detects_common_documents() {
        assert_eq!(first("529.982.247-25"), Some(Kind::Cpf));
        assert_eq!(first("52998224725"), Some(Kind::Cpf));
        assert_eq!(first("11.222.333/0001-81"), Some(Kind::Cnpj));
        assert_eq!(first("12.ABC.345/01DE-35"), Some(Kind::Cnpj));
        assert_eq!(first("4111 1111 1111 1111"), Some(Kind::CreditCard));
        assert_eq!(first("BRA2E19"), Some(Kind::Plate));
        assert_eq!(first("01310-100"), Some(Kind::Cep));
        assert_eq!(first("341 2545 02366-1"), Some(Kind::BankAccount));
        assert_eq!(first("110.042.490.114"), Some(Kind::InscricaoEstadual));
        assert_eq!(first("239.92734.77-0"), Some(Kind::Pis));
        assert_eq!(
            first("104539 01 55 2013 1 00012 021 0000123 21"),
            Some(Kind::Certidao)
        );
        assert_eq!(first("65821310502"), Some(Kind::Cnh));
        assert_eq!(first("xyz"), None);
    }

    #[test]
    fn records_are_not_validatable() {
        assert_eq!(
            validate(Kind::Person, "Maria"),
            Err(ValidationError::NotValidatable { kind: Kind::Person })
        );
    }
}
