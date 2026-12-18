//! The catalogue of everything the crate can generate.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Everything the crate generates. Serialized in snake_case
/// (`"titulo_eleitor"`), which is also what [`FromStr`] accepts.
///
/// The declaration order feeds the batch seed, so add new kinds at the end
/// to keep existing seeds reproducible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = DataKind))]
pub enum Kind {
    /// CPF, individual taxpayer number.
    Cpf,
    /// CNPJ, company taxpayer number, numeric or alphanumeric.
    Cnpj,
    /// RG, identity card, São Paulo rule.
    Rg,
    /// CNH, driver's licence number.
    Cnh,
    /// Título de Eleitor, voter registration.
    TituloEleitor,
    /// PIS/PASEP/NIS.
    Pis,
    /// RENAVAM, vehicle registry code.
    Renavam,
    /// Matrícula of a birth, marriage or death certificate.
    Certidao,
    /// Inscrição Estadual, state taxpayer registration (SP, RJ, MG).
    InscricaoEstadual,
    /// Vehicle plate, old or Mercosul.
    Plate,
    /// Credit card with expiry and CVV.
    CreditCard,
    /// Bank account with agency and check digits.
    BankAccount,
    /// CEP, postal code.
    Cep,
    /// Postal address.
    Address,
    /// Person record.
    Person,
    /// Company record.
    Company,
}

/// The string is not a kind name.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown kind {0:?}")]
pub struct ParseKindError(pub String);

impl Kind {
    /// Every kind, documents first.
    pub const ALL: [Kind; 16] = [
        Kind::Cpf,
        Kind::Cnpj,
        Kind::Rg,
        Kind::Cnh,
        Kind::TituloEleitor,
        Kind::Pis,
        Kind::Renavam,
        Kind::Certidao,
        Kind::InscricaoEstadual,
        Kind::Plate,
        Kind::CreditCard,
        Kind::BankAccount,
        Kind::Cep,
        Kind::Address,
        Kind::Person,
        Kind::Company,
    ];

    /// The snake_case identifier, as serialized.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Cpf => "cpf",
            Kind::Cnpj => "cnpj",
            Kind::Rg => "rg",
            Kind::Cnh => "cnh",
            Kind::TituloEleitor => "titulo_eleitor",
            Kind::Pis => "pis",
            Kind::Renavam => "renavam",
            Kind::Certidao => "certidao",
            Kind::InscricaoEstadual => "inscricao_estadual",
            Kind::Plate => "plate",
            Kind::CreditCard => "credit_card",
            Kind::BankAccount => "bank_account",
            Kind::Cep => "cep",
            Kind::Address => "address",
            Kind::Person => "person",
            Kind::Company => "company",
        }
    }

    /// Whether [`validate`](crate::validate) has a rule for this kind.
    /// Records (address, person, company) do not.
    pub fn is_validatable(self) -> bool {
        !matches!(self, Kind::Address | Kind::Person | Kind::Company)
    }

    /// Whether generation yields a record rather than a single string.
    pub fn is_record(self) -> bool {
        matches!(
            self,
            Kind::CreditCard | Kind::BankAccount | Kind::Address | Kind::Person | Kind::Company
        )
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Kind {
    type Err = ParseKindError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Kind::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| ParseKindError(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_serde() {
        for kind in Kind::ALL {
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{kind}\""));
            assert_eq!(kind.as_str().parse::<Kind>().unwrap(), kind);
        }
        assert!("CPF".parse::<Kind>().is_err());
    }
}
