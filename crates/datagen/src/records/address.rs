//! Postal addresses. The state, city and CEP range are real; the street
//! and neighbourhood are deliberately generic.

use rand::{Rng, RngExt, seq::IndexedRandom};
use serde::Serialize;

use crate::data::streets::{COMPLEMENTS, NEIGHBORHOODS, STREETS};
use crate::documents::cep;
use crate::{Uf, digits::render};

/// A generated address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GeneratedAddress))]
pub struct Address {
    /// Street name, generic such as "Rua das Flores".
    pub street: String,
    /// House number.
    pub number: String,
    /// Apartment, block or similar.
    pub complement: Option<String>,
    /// Neighbourhood, generic.
    pub neighborhood: String,
    /// A real municipality of the state.
    pub city: String,
    /// The state.
    pub uf: Uf,
    /// A CEP in the state's Correios range (not necessarily the city's).
    pub cep: String,
}

pub(crate) fn pick<'a, R: Rng + ?Sized>(rng: &mut R, items: &'a [&'a str]) -> &'a str {
    items.choose(rng).copied().unwrap_or_default()
}

/// A random address, in `uf` when given.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, uf: Option<Uf>, masked: bool) -> Address {
    let uf = uf.unwrap_or_else(|| Uf::ALL[rng.random_range(0..Uf::ALL.len())]);
    let street = pick(rng, STREETS).to_owned();
    let number = rng.random_range(1..=3000).to_string();
    let complement = rng
        .random_bool(0.4)
        .then(|| pick(rng, COMPLEMENTS).to_owned());
    let neighborhood = pick(rng, NEIGHBORHOODS).to_owned();
    let city = pick(rng, uf.info().cities).to_owned();
    let cep = render(
        cep::MASK,
        format!("{:08}", cep::generate_number(rng, uf)),
        masked,
    );
    Address {
        street,
        number,
        complement,
        neighborhood,
        city,
        uf,
        cep,
    }
}
