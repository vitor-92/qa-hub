//! A fictional person with consistent documents, contact and address.

use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};

use super::address::{self, Address, pick};
use super::{phone, text};
use crate::data::names::{FEMALE, MALE, SURNAMES};
use crate::documents::{cpf, rg};
use crate::{Date, Uf};

/// Sex as recorded on Brazilian documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Sex {
    /// Feminino.
    Female,
    /// Masculino.
    Male,
}

/// A generated person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GeneratedPerson))]
pub struct Person {
    /// Full name: a given name and two surnames.
    pub name: String,
    /// Sex, matching the given name.
    pub sex: Sex,
    /// Birth date.
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub birth_date: Date,
    /// Age on the reference date.
    pub age: u8,
    /// CPF whose fiscal region matches the address state.
    pub cpf: String,
    /// RG under the São Paulo rule.
    pub rg: String,
    /// E-mail on a reserved domain (RFC 2606), derived from the name.
    pub email: String,
    /// Mobile phone with an area code of the address state.
    pub mobile_phone: String,
    /// Home address.
    pub address: Address,
}

/// Inputs for [`generate`], already checked.
pub(crate) struct PersonSpec {
    pub(crate) uf: Option<Uf>,
    pub(crate) sex: Option<Sex>,
    pub(crate) min_age: u8,
    pub(crate) max_age: u8,
    pub(crate) today: Date,
    pub(crate) masked: bool,
}

/// A random name for `sex`.
pub(crate) fn name<R: Rng + ?Sized>(rng: &mut R, sex: Sex) -> String {
    let given = pick(rng, if sex == Sex::Female { FEMALE } else { MALE });
    let first = pick(rng, SURNAMES);
    let mut last = pick(rng, SURNAMES);
    if last == first {
        last =
            SURNAMES[(SURNAMES.iter().position(|s| *s == first).unwrap_or(0) + 1) % SURNAMES.len()];
    }
    format!("{given} {first} {last}")
}

/// A random birth date giving an age within `min_age..=max_age` on `today`.
pub(crate) fn birth_date<R: Rng + ?Sized>(
    rng: &mut R,
    today: Date,
    min_age: u8,
    max_age: u8,
) -> Date {
    // Latest: exactly min_age today. Earliest: one day after turning max_age + 1.
    let latest = today.years_before(i32::from(min_age)).to_days();
    let earliest = today.years_before(i32::from(max_age) + 1).to_days() + 1;
    Date::from_days(rng.random_range(earliest..=latest.max(earliest)))
}

pub(crate) fn generate<R: Rng + ?Sized>(rng: &mut R, spec: &PersonSpec) -> Person {
    let sex = spec.sex.unwrap_or_else(|| {
        if rng.random_bool(0.5) {
            Sex::Female
        } else {
            Sex::Male
        }
    });
    let name = name(rng, sex);
    let birth_date = birth_date(rng, spec.today, spec.min_age, spec.max_age);
    let address = address::generate(rng, spec.uf, spec.masked);
    let uf = address.uf;
    let cpf = cpf::generate(rng, Some(uf), spec.masked);
    let rg = rg::generate(rng, spec.masked);
    let mobile_phone = phone::mobile(rng, uf, spec.masked);
    let email = email(rng, &name);
    Person {
        age: u8::try_from(birth_date.years_until(spec.today)).unwrap_or(0),
        name,
        sex,
        birth_date,
        cpf,
        rg,
        email,
        mobile_phone,
        address,
    }
}

fn email<R: Rng + ?Sized>(rng: &mut R, name: &str) -> String {
    let mut parts = name.split(' ');
    let given = text::slug(parts.next().unwrap_or_default());
    let last = text::slug(parts.next_back().unwrap_or_default());
    let domain = pick(rng, &["example.com", "example.net", "example.org"]);
    let number = rng.random_range(1..100);
    format!("{given}.{last}{number}@{domain}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birth_date_respects_age_bounds() {
        let mut rng = crate::test_rng(8);
        let today = Date::new(2024, 2, 29).unwrap();
        for (min, max) in [(18, 18), (0, 0), (30, 40), (0, 120)] {
            for _ in 0..200 {
                let birth = birth_date(&mut rng, today, min, max);
                let age = birth.years_until(today);
                assert!(
                    (i32::from(min)..=i32::from(max)).contains(&age),
                    "{birth} -> {age}"
                );
            }
        }
    }
}
