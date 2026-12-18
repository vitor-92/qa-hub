//! Generators and validators for Brazilian test data: CPF, CNPJ (numeric
//! and alphanumeric), RG, CNH, Título de Eleitor, PIS, RENAVAM, certificate
//! matrículas, Inscrição Estadual, plates, credit cards, bank accounts,
//! CEPs, addresses, people and companies.
//!
//! The crate is pure: no I/O, no async, no global state. Generation takes
//! any [`rand::Rng`], and [`generate_many`] seeds a portable generator so a
//! seed always reproduces the same batch.
//!
//! # Example
//!
//! ```
//! use qa_hub_datagen::{Date, Kind, Options, Uf, Value, generate_many, validate};
//!
//! let options = Options {
//!     masked: true,
//!     uf: Some(Uf::Sp),
//!     reference_date: Date::new(2026, 7, 1),
//!     ..Options::default()
//! };
//!
//! // Ten CPFs issued in São Paulo; the seed makes the batch reproducible.
//! let batch = generate_many(Kind::Cpf, 10, Some(42), &options)?;
//! assert_eq!(batch.items.len(), 10);
//! assert_eq!(batch, generate_many(Kind::Cpf, 10, Some(42), &options)?);
//!
//! for item in &batch.items {
//!     let cpf = item.as_text().unwrap_or_default();
//!     let normalized = validate(Kind::Cpf, cpf)?;
//!     assert_eq!(normalized.formatted, cpf);
//!     assert_eq!(normalized.value.len(), 11);
//! }
//!
//! // Validation accepts masked and unmasked input and explains failures.
//! assert!(validate(Kind::Cnpj, "12.ABC.345/01DE-35").is_ok());
//! let error = validate(Kind::Cpf, "529.982.247-24").unwrap_err();
//! assert_eq!(error.to_string(), "the check digit does not match");
//!
//! // Records serialize to JSON objects.
//! let people = generate_many(Kind::Person, 1, Some(7), &options)?;
//! let Value::Person(person) = &people.items[0] else { unreachable!() };
//! assert_eq!(person.address.uf, Uf::Sp);
//! assert!(person.email.contains("@example."));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Modules
//!
//! The top-level functions dispatch on [`Kind`]. The per-document modules
//! in [`documents`] and [`finance`] are public too, for callers that want
//! a specific rule such as [`documents::ie::validate_for`].

mod data;
mod date;
mod digits;
pub mod documents;
mod error;
pub mod finance;
mod generate;
mod kind;
mod luhn;
mod normalized;
mod options;
pub mod records;
mod validate;

pub use data::uf::{ParseUfError, Uf};
pub use date::{Date, ParseDateError};
pub use error::{GenerateError, ValidationError};
pub use generate::{Batch, MAX_BATCH, Value, generate, generate_many};
pub use kind::{Kind, ParseKindError};
pub use luhn::{is_luhn_valid, luhn_check_digit};
pub use normalized::{Details, Normalized};
pub use options::{DEFAULT_MAX_AGE, DEFAULT_MIN_AGE, MAX_AGE, Options};
pub use validate::{detect, validate};

/// A seeded generator for unit tests.
#[cfg(test)]
pub(crate) fn test_rng(seed: u64) -> rand::rngs::Xoshiro256PlusPlus {
    use rand::SeedableRng;
    rand::rngs::Xoshiro256PlusPlus::seed_from_u64(seed)
}
