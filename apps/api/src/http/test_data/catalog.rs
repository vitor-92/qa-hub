//! What each generator accepts, described for a client that renders option
//! controls without knowing the kinds in advance.

use qa_hub_datagen::{
    DEFAULT_MAX_AGE, DEFAULT_MIN_AGE, Kind, MAX_AGE, MAX_BATCH, Uf,
    documents::{CertificateType, PlateFormat, ie},
    finance::{Bank, CardBrand},
    records::Sex,
};
use serde::Serialize;
use utoipa::ToSchema;

use super::MAX_VALIDATE_BATCH;

/// The generators, in display order, with their options.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestDataCatalog {
    /// Largest `count` accepted by generate and export.
    #[schema(example = 10000)]
    pub max_batch: usize,
    /// Most values accepted by validate-batch.
    #[schema(example = 1000)]
    pub max_validate_batch: usize,
    pub kinds: Vec<KindInfo>,
}

/// One generator.
#[derive(Debug, Serialize, ToSchema)]
pub struct KindInfo {
    #[schema(value_type = qa_hub_datagen::Kind)]
    pub kind: Kind,
    pub category: KindCategory,
    pub output: KindOutput,
    /// Whether `POST /v1/test-data/validate` has a rule for this kind.
    pub is_validatable: bool,
    /// Options this kind reads; any other option is ignored.
    pub options: Vec<OptionSpec>,
    /// Column names of the CSV and SQL exports, in order.
    pub columns: Vec<String>,
}

/// Group the generator is listed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum KindCategory {
    PersonalDocuments,
    Company,
    Vehicles,
    Finance,
    Address,
    Records,
}

/// Whether an item is a single string or an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum KindOutput {
    Text,
    Record,
}

/// Name of a generation option, as used in the `options` object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OptionName {
    Masked,
    Uf,
    AlphanumericCnpj,
    Certificate,
    PlateFormat,
    CardBrand,
    Bank,
    Sex,
    MinAge,
    MaxAge,
}

/// How a client should render an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OptionControl {
    /// A boolean, `false` unless set.
    Toggle,
    /// One of `choices`, or unset for a random choice.
    Select,
    /// An integer between `min` and `max`.
    Number,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OptionSpec {
    pub name: OptionName,
    pub control: OptionControl,
    /// Allowed values of a `select`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<OptionChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    /// Value used when the option is not sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OptionChoice {
    /// What to send, e.g. `SP` or `mercosul`.
    #[schema(example = "SP")]
    pub value: String,
    /// English display name, e.g. `São Paulo`. Clients may translate by `value`.
    #[schema(example = "São Paulo")]
    pub label: String,
}

impl OptionSpec {
    fn toggle(name: OptionName) -> Self {
        Self {
            name,
            control: OptionControl::Toggle,
            choices: Vec::new(),
            min: None,
            max: None,
            default: None,
        }
    }

    fn select(name: OptionName, choices: Vec<OptionChoice>) -> Self {
        Self {
            control: OptionControl::Select,
            choices,
            ..Self::toggle(name)
        }
    }

    fn number(name: OptionName, default: u8) -> Self {
        Self {
            control: OptionControl::Number,
            min: Some(0),
            max: Some(MAX_AGE.into()),
            default: Some(default.into()),
            ..Self::toggle(name)
        }
    }
}

/// Display order, grouped by category.
const ORDER: [(Kind, KindCategory); 16] = [
    (Kind::Cpf, KindCategory::PersonalDocuments),
    (Kind::Rg, KindCategory::PersonalDocuments),
    (Kind::Cnh, KindCategory::PersonalDocuments),
    (Kind::TituloEleitor, KindCategory::PersonalDocuments),
    (Kind::Pis, KindCategory::PersonalDocuments),
    (Kind::Certidao, KindCategory::PersonalDocuments),
    (Kind::Cnpj, KindCategory::Company),
    (Kind::InscricaoEstadual, KindCategory::Company),
    (Kind::Plate, KindCategory::Vehicles),
    (Kind::Renavam, KindCategory::Vehicles),
    (Kind::CreditCard, KindCategory::Finance),
    (Kind::BankAccount, KindCategory::Finance),
    (Kind::Cep, KindCategory::Address),
    (Kind::Address, KindCategory::Address),
    (Kind::Person, KindCategory::Records),
    (Kind::Company, KindCategory::Records),
];

pub fn catalog() -> TestDataCatalog {
    TestDataCatalog {
        max_batch: MAX_BATCH,
        max_validate_batch: MAX_VALIDATE_BATCH,
        kinds: ORDER
            .into_iter()
            .map(|(kind, category)| KindInfo {
                kind,
                category,
                output: if kind.is_record() {
                    KindOutput::Record
                } else {
                    KindOutput::Text
                },
                is_validatable: kind.is_validatable(),
                options: options_for(kind),
                columns: super::export::columns(kind)
                    .iter()
                    .map(|column| (*column).to_owned())
                    .collect(),
            })
            .collect(),
    }
}

/// The options each generator reads, matching the crate's documentation.
fn options_for(kind: Kind) -> Vec<OptionSpec> {
    use OptionName as O;

    let masked = || OptionSpec::toggle(O::Masked);
    let any_uf = || OptionSpec::select(O::Uf, uf_choices(&Uf::ALL));
    match kind {
        Kind::Cpf | Kind::TituloEleitor | Kind::Cep | Kind::Address => vec![masked(), any_uf()],
        Kind::Cnpj => vec![masked(), OptionSpec::toggle(O::AlphanumericCnpj)],
        Kind::Rg | Kind::Pis => vec![masked()],
        Kind::Cnh | Kind::Renavam => Vec::new(),
        Kind::Certidao => vec![
            masked(),
            OptionSpec::select(
                O::Certificate,
                choices(&CertificateType::ALL, |certificate| match certificate {
                    CertificateType::Birth => "Birth",
                    CertificateType::Marriage => "Marriage",
                    CertificateType::Death => "Death",
                }),
            ),
        ],
        Kind::InscricaoEstadual => vec![
            masked(),
            OptionSpec::select(O::Uf, uf_choices(&ie::SUPPORTED)),
        ],
        Kind::Plate => vec![
            masked(),
            OptionSpec::select(
                O::PlateFormat,
                choices(
                    &[PlateFormat::Old, PlateFormat::Mercosul],
                    |format| match format {
                        PlateFormat::Old => "Old (ABC-1234)",
                        PlateFormat::Mercosul => "Mercosul (ABC1D23)",
                    },
                ),
            ),
        ],
        Kind::CreditCard => vec![
            masked(),
            OptionSpec::select(O::CardBrand, choices(&CardBrand::ALL, CardBrand::name)),
        ],
        Kind::BankAccount => vec![OptionSpec::select(O::Bank, choices(&Bank::ALL, Bank::name))],
        Kind::Person => vec![
            masked(),
            any_uf(),
            OptionSpec::select(
                O::Sex,
                choices(&[Sex::Female, Sex::Male], |sex| match sex {
                    Sex::Female => "Female",
                    Sex::Male => "Male",
                }),
            ),
            OptionSpec::number(O::MinAge, DEFAULT_MIN_AGE),
            OptionSpec::number(O::MaxAge, DEFAULT_MAX_AGE),
        ],
        Kind::Company => vec![masked(), any_uf(), OptionSpec::toggle(O::AlphanumericCnpj)],
    }
}

fn uf_choices(ufs: &[Uf]) -> Vec<OptionChoice> {
    choices(ufs, Uf::name)
}

/// Choices whose value is the serde name, so they round-trip into `Options`.
fn choices<T: Serialize + Copy>(
    values: &[T],
    label: impl Fn(T) -> &'static str,
) -> Vec<OptionChoice> {
    values
        .iter()
        .map(|&value| OptionChoice {
            value: serde_json::to_value(value)
                .ok()
                .and_then(|json| json.as_str().map(str::to_owned))
                .unwrap_or_default(),
            label: label(value).to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use qa_hub_datagen::Options;
    use serde_json::json;

    use super::*;

    #[test]
    fn lists_every_kind_once() {
        let catalog = catalog();
        assert_eq!(catalog.kinds.len(), Kind::ALL.len());
        for kind in Kind::ALL {
            assert_eq!(catalog.kinds.iter().filter(|k| k.kind == kind).count(), 1);
        }
    }

    /// Every choice the catalog offers is accepted by the generator options.
    #[test]
    fn choices_round_trip_into_options() {
        for info in catalog().kinds {
            for option in &info.options {
                let name = serde_json::to_value(option.name).unwrap();
                let name = name.as_str().unwrap();
                for choice in &option.choices {
                    let parsed: Result<Options, _> =
                        serde_json::from_value(json!({ name: choice.value }));
                    assert!(parsed.is_ok(), "{name}={} is not accepted", choice.value);
                }
                if option.control == OptionControl::Toggle {
                    assert!(serde_json::from_value::<Options>(json!({ name: true })).is_ok());
                }
            }
        }
    }
}
