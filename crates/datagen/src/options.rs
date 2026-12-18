//! Generation options shared by every kind. Options that do not apply to
//! a kind are ignored, so one form in the UI can drive every generator.

use serde::{Deserialize, Serialize};

use crate::documents::{CertificateType, PlateFormat, ie};
use crate::finance::{Bank, CardBrand};
use crate::records::Sex;
use crate::{Date, GenerateError, Kind, Uf};

/// Default minimum age of a generated person.
pub const DEFAULT_MIN_AGE: u8 = 18;
/// Default maximum age of a generated person.
pub const DEFAULT_MAX_AGE: u8 = 80;
/// Highest accepted `max_age`.
pub const MAX_AGE: u8 = 120;

/// Options for [`generate`](crate::generate). Every field is optional;
/// `Options::default()` gives unmasked values with random choices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GenerateOptions))]
pub struct Options {
    /// Apply the official mask (`529.982.247-25`) to documents, CEPs and
    /// phones. Validation accepts both forms either way.
    pub masked: bool,
    /// State for CPF fiscal region, Título de Eleitor, CEP, address,
    /// phones, Inscrição Estadual, person and company.
    pub uf: Option<Uf>,
    /// Generate CNPJs in the alphanumeric format (from July 2026).
    pub alphanumeric_cnpj: bool,
    /// Certificate type for [`Kind::Certidao`].
    pub certificate: Option<CertificateType>,
    /// Plate format for [`Kind::Plate`].
    pub plate_format: Option<PlateFormat>,
    /// Brand for [`Kind::CreditCard`].
    pub card_brand: Option<CardBrand>,
    /// Bank for [`Kind::BankAccount`].
    pub bank: Option<Bank>,
    /// Sex for [`Kind::Person`].
    pub sex: Option<Sex>,
    /// Minimum age for [`Kind::Person`]; default [`DEFAULT_MIN_AGE`].
    pub min_age: Option<u8>,
    /// Maximum age for [`Kind::Person`]; default [`DEFAULT_MAX_AGE`].
    pub max_age: Option<u8>,
    /// "Today" for ages, card expiry, certificate years and opening dates.
    /// Defaults to the system date (UTC); set it for fully reproducible
    /// output.
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, format = Date))]
    pub reference_date: Option<Date>,
}

/// Options checked against a kind, with defaults filled in.
pub(crate) struct Resolved {
    pub(crate) masked: bool,
    pub(crate) uf: Option<Uf>,
    pub(crate) min_age: u8,
    pub(crate) max_age: u8,
    pub(crate) today: Date,
}

impl Options {
    /// Checks the options for `kind`: the age range, and the state for an
    /// Inscrição Estadual.
    pub fn check(&self, kind: Kind) -> Result<(), GenerateError> {
        self.resolve(kind).map(|_| ())
    }

    pub(crate) fn resolve(&self, kind: Kind) -> Result<Resolved, GenerateError> {
        let min_age = self.min_age.unwrap_or(DEFAULT_MIN_AGE);
        let max_age = self.max_age.unwrap_or(DEFAULT_MAX_AGE.max(min_age));
        if min_age > max_age || max_age > MAX_AGE {
            return Err(GenerateError::InvalidAgeRange {
                min: min_age,
                max: max_age,
            });
        }
        if kind == Kind::InscricaoEstadual
            && let Some(uf) = self.uf
            && !ie::SUPPORTED.contains(&uf)
        {
            return Err(GenerateError::UnsupportedUf { kind, uf });
        }
        Ok(Resolved {
            masked: self.masked,
            uf: self.uf,
            min_age,
            max_age,
            today: self.reference_date.unwrap_or_else(Date::today),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_partial_json() {
        let options: Options = serde_json::from_str(
            r#"{"masked":true,"uf":"MG","card_brand":"elo","reference_date":"2026-07-01"}"#,
        )
        .unwrap();
        assert!(options.masked);
        assert_eq!(options.uf, Some(Uf::Mg));
        assert_eq!(options.card_brand, Some(CardBrand::Elo));
        assert_eq!(options.reference_date, Date::new(2026, 7, 1));
        assert!(serde_json::from_str::<Options>(r#"{"colour":"red"}"#).is_err());
    }

    #[test]
    fn rejects_bad_ranges_and_states() {
        let ages = Options {
            min_age: Some(50),
            max_age: Some(20),
            ..Options::default()
        };
        assert!(matches!(
            ages.check(Kind::Person),
            Err(GenerateError::InvalidAgeRange { .. })
        ));
        let old_only = Options {
            min_age: Some(90),
            ..Options::default()
        };
        assert!(old_only.check(Kind::Person).is_ok());
        let bahia = Options {
            uf: Some(Uf::Ba),
            ..Options::default()
        };
        assert!(matches!(
            bahia.check(Kind::InscricaoEstadual),
            Err(GenerateError::UnsupportedUf { .. })
        ));
        assert!(bahia.check(Kind::Company).is_ok());
    }
}
