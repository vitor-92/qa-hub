//! The successful result of a validation.

use serde::Serialize;

use crate::documents::{CertificateType, PlateFormat};
use crate::finance::{Bank, CardBrand};
use crate::{Kind, Uf};

/// A validated document in canonical form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Normalized {
    /// Which document this is.
    pub kind: Kind,
    /// Canonical unmasked value: digits, upper-case letters.
    pub value: String,
    /// The value with its official mask, or `value` again when there is none.
    pub formatted: String,
    /// Facts encoded in the document, when it encodes any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Details>,
}

impl Normalized {
    pub(crate) fn new(kind: Kind, value: String, formatted: String) -> Self {
        Self {
            kind,
            value,
            formatted,
            details: None,
        }
    }

    pub(crate) fn with(mut self, details: Details) -> Self {
        self.details = Some(details);
        self
    }
}

/// Information read out of a valid document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = DocumentDetails))]
pub enum Details {
    /// CPF: the 9th digit is the fiscal region where it was issued.
    Cpf {
        /// Fiscal region, 0 to 9.
        fiscal_region: u8,
        /// States in that region.
        states: Vec<Uf>,
    },
    /// CNPJ root, branch and format.
    Cnpj {
        /// Whether the first 12 positions contain letters (the 2026 format).
        alphanumeric: bool,
        /// First 8 positions, shared by every branch of the company.
        root: String,
        /// Positions 9 to 12; `0001` is the head office.
        branch: String,
    },
    /// Título de Eleitor state code.
    TituloEleitor {
        /// The two-digit code, 01 to 28.
        uf_code: u8,
        /// The state, or `None` for code 28 (voters abroad, "ZZ").
        uf: Option<Uf>,
    },
    /// Fields of a civil registry matrícula.
    Certidao {
        /// The registry office's national code (CNS).
        registry_office: String,
        /// Year of registration.
        year: u16,
        /// Book type digit (1 birth, 2 marriage, 4 death, ...).
        book_type: u8,
        /// The certificate the book type maps to, when it is one of the three common ones.
        certificate: Option<CertificateType>,
    },
    /// Plate format.
    Plate {
        /// Old (LLL-NNNN) or Mercosul (LLLNLNN).
        format: PlateFormat,
        /// For an old plate, the Mercosul plate it converts to.
        mercosul_equivalent: Option<String>,
    },
    /// Card brand, when the prefix belongs to one of the supported brands.
    CreditCard {
        /// Detected brand.
        brand: Option<CardBrand>,
    },
    /// Bank account.
    BankAccount {
        /// The bank.
        bank: Bank,
        /// Whether the bank's real check-digit rule was applied. `false`
        /// means only the structure was checked.
        check_digits_verified: bool,
    },
    /// The state a CEP or an Inscrição Estadual belongs to.
    State {
        /// The state.
        uf: Uf,
    },
}
