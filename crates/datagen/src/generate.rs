//! Single and batch generation.

use rand::rngs::Xoshiro256PlusPlus;
use rand::{Rng, RngExt, SeedableRng};
use serde::Serialize;

use crate::documents::{cep, certidao, cnh, cnpj, cpf, ie, pis, plate, renavam, rg, titulo};
use crate::finance::{BankAccount, CreditCard, bank, card};
use crate::options::Resolved;
use crate::records::company::{self, CompanySpec};
use crate::records::person::{self, PersonSpec};
use crate::records::{Address, Company, Person, Sex, address, text};
use crate::{GenerateError, Kind, Options};

/// Largest `count` accepted by [`generate_many`].
pub const MAX_BATCH: usize = 10_000;

/// One generated item. Serializes without a tag: documents become plain
/// JSON strings, records become objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GeneratedItem))]
pub enum Value {
    /// A document such as a CPF.
    Text(String),
    /// A credit card.
    CreditCard(CreditCard),
    /// A bank account.
    BankAccount(BankAccount),
    /// An address.
    Address(Address),
    /// A person.
    Person(Person),
    /// A company.
    Company(Company),
}

impl Value {
    /// The string, when this is a document.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// The result of [`generate_many`]. `seed` is the one actually used, so a
/// batch generated without a seed can still be reproduced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Batch {
    /// Kind of every item.
    pub kind: Kind,
    /// Seed that reproduces this batch with the same options.
    pub seed: u64,
    /// The items.
    pub items: Vec<Value>,
}

/// Generates one value of `kind`.
///
/// Fails only when the options are inconsistent; see [`Options::check`].
pub fn generate<R: Rng + ?Sized>(
    kind: Kind,
    options: &Options,
    rng: &mut R,
) -> Result<Value, GenerateError> {
    let resolved = options.resolve(kind)?;
    Ok(generate_resolved(kind, options, &resolved, rng))
}

/// Generates `count` values of `kind` from a seeded generator.
///
/// The same `seed`, options and `reference_date` always give the same
/// items, on every platform: the generator is Xoshiro256++, which `rand`
/// keeps stable. Without a seed a random one is drawn and returned in the
/// [`Batch`]. `count` is capped at [`MAX_BATCH`].
pub fn generate_many(
    kind: Kind,
    count: usize,
    seed: Option<u64>,
    options: &Options,
) -> Result<Batch, GenerateError> {
    if count > MAX_BATCH {
        return Err(GenerateError::TooMany {
            requested: count,
            max: MAX_BATCH,
        });
    }
    let resolved = options.resolve(kind)?;
    let seed = seed.unwrap_or_else(rand::random);
    // Mix the kind into the stream so one seed used for several kinds does
    // not produce the same leading digits in each.
    let stream = (kind as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed ^ stream);
    let items = (0..count)
        .map(|_| generate_resolved(kind, options, &resolved, &mut rng))
        .collect();
    Ok(Batch { kind, seed, items })
}

fn generate_resolved<R: Rng + ?Sized>(
    kind: Kind,
    options: &Options,
    resolved: &Resolved,
    rng: &mut R,
) -> Value {
    let masked = resolved.masked;
    let uf = resolved.uf;
    let text = match kind {
        Kind::Cpf => cpf::generate(rng, uf, masked),
        Kind::Cnpj => cnpj::generate(rng, options.alphanumeric_cnpj, masked),
        Kind::Rg => rg::generate(rng, masked),
        Kind::Cnh => cnh::generate(rng),
        Kind::TituloEleitor => titulo::generate(rng, uf, masked),
        Kind::Pis => pis::generate(rng, masked),
        Kind::Renavam => renavam::generate(rng),
        Kind::Certidao => {
            certidao::generate(rng, options.certificate, resolved.today.year(), masked)
        }
        Kind::InscricaoEstadual => {
            let state = match uf {
                Some(uf) if ie::SUPPORTED.contains(&uf) => uf,
                _ => ie::random_state(rng),
            };
            ie::generate(rng, state, masked).unwrap_or_default()
        }
        Kind::Plate => plate::generate(rng, options.plate_format, masked),
        Kind::Cep => cep::generate(rng, uf, masked),
        Kind::CreditCard => {
            let sex = if rng.random_bool(0.5) {
                Sex::Female
            } else {
                Sex::Male
            };
            let holder = text::fold_accents(&person::name(rng, sex)).to_uppercase();
            return Value::CreditCard(card::generate(
                rng,
                options.card_brand,
                holder,
                resolved.today,
                masked,
            ));
        }
        Kind::BankAccount => return Value::BankAccount(bank::generate(rng, options.bank)),
        Kind::Address => return Value::Address(address::generate(rng, uf, masked)),
        Kind::Person => {
            let spec = PersonSpec {
                uf,
                sex: options.sex,
                min_age: resolved.min_age,
                max_age: resolved.max_age,
                today: resolved.today,
                masked,
            };
            return Value::Person(person::generate(rng, &spec));
        }
        Kind::Company => {
            let spec = CompanySpec {
                uf,
                alphanumeric_cnpj: options.alphanumeric_cnpj,
                today: resolved.today,
                masked,
            };
            return Value::Company(company::generate(rng, &spec));
        }
    };
    Value::Text(text)
}
