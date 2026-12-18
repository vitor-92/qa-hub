//! A fictional company with CNPJ, state registration, contact and address.

use rand::{Rng, RngExt};
use serde::Serialize;

use super::address::{self, Address, pick};
use super::{phone, text};
use crate::data::companies::{ACTIVITIES, BRANDS, LEGAL_FORMS};
use crate::data::names::SURNAMES;
use crate::documents::{cnpj, ie};
use crate::{Date, Uf};

/// A generated company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GeneratedCompany))]
pub struct Company {
    /// Razão social, the registered name.
    pub corporate_name: String,
    /// Nome fantasia, the trade name.
    pub trade_name: String,
    /// CNPJ of the head office.
    pub cnpj: String,
    /// Inscrição Estadual, present when the state is SP, RJ or MG.
    pub state_registration: Option<String>,
    /// Date the company was opened.
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub opening_date: Date,
    /// E-mail under the reserved `example.com` domain.
    pub email: String,
    /// Landline with an area code of the company's state.
    pub phone: String,
    /// Head office address.
    pub address: Address,
}

/// Inputs for [`generate`], already checked.
pub(crate) struct CompanySpec {
    pub(crate) uf: Option<Uf>,
    pub(crate) alphanumeric_cnpj: bool,
    pub(crate) today: Date,
    pub(crate) masked: bool,
}

pub(crate) fn generate<R: Rng + ?Sized>(rng: &mut R, spec: &CompanySpec) -> Company {
    // Without a requested state, pick one with an Inscrição Estadual rule
    // so the record is complete.
    let uf = spec.uf.unwrap_or_else(|| ie::random_state(rng));
    let (activity, short) = ACTIVITIES[rng.random_range(0..ACTIVITIES.len())];
    let family = pick(rng, SURNAMES);
    let legal_form = pick(rng, LEGAL_FORMS);
    let corporate_name = format!("{family} {activity} {legal_form}");
    let trade_name = if rng.random_bool(0.5) {
        format!("{family} {short}")
    } else {
        format!("{} {short}", pick(rng, BRANDS))
    };
    let cnpj = cnpj::generate(rng, spec.alphanumeric_cnpj, spec.masked);
    let state_registration = ie::generate(rng, uf, spec.masked);
    let latest = spec.today.to_days() - 30;
    let earliest = spec.today.years_before(40).to_days();
    let opening_date = Date::from_days(rng.random_range(earliest..=latest));
    let email = format!("contato@{}.example.com", text::slug(&trade_name));
    let phone = phone::landline(rng, uf, spec.masked);
    let address = address::generate(rng, Some(uf), spec.masked);
    Company {
        corporate_name,
        trade_name,
        cnpj,
        state_registration,
        opening_date,
        email,
        phone,
        address,
    }
}
