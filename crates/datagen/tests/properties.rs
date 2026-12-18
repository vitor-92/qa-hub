//! Property tests over every generator: generated values validate, masked
//! and unmasked forms agree, and seeds reproduce batches.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use proptest::prelude::*;
use qa_hub_datagen::documents::{CertificateType, PlateFormat};
use qa_hub_datagen::finance::{Bank, CardBrand};
use qa_hub_datagen::records::Sex;
use qa_hub_datagen::{
    Date, Details, Kind, MAX_BATCH, Options, Uf, Value, detect, generate_many, is_luhn_valid,
    validate,
};

fn reference() -> Option<Date> {
    Date::new(2026, 7, 1)
}

fn pick<T: Clone + std::fmt::Debug + 'static>(items: &'static [T]) -> impl Strategy<Value = T> {
    prop::sample::select(items)
}

fn options() -> impl Strategy<Value = Options> {
    (
        any::<bool>(),
        prop::option::of(pick(&Uf::ALL)),
        any::<bool>(),
        prop::option::of(pick(&CertificateType::ALL)),
        prop::option::of(pick(&[PlateFormat::Old, PlateFormat::Mercosul])),
        prop::option::of(pick(&CardBrand::ALL)),
        prop::option::of(pick(&Bank::ALL)),
        prop::option::of(pick(&[Sex::Female, Sex::Male])),
        (0u8..=60, 0u8..=60),
    )
        .prop_map(
            |(
                masked,
                uf,
                alphanumeric_cnpj,
                certificate,
                plate_format,
                card_brand,
                bank,
                sex,
                (a, b),
            )| {
                Options {
                    masked,
                    uf,
                    alphanumeric_cnpj,
                    certificate,
                    plate_format,
                    card_brand,
                    bank,
                    sex,
                    min_age: Some(a.min(b)),
                    max_age: Some(a.max(b)),
                    reference_date: reference(),
                }
            },
        )
}

/// Kinds whose options are valid for any state.
fn kind() -> impl Strategy<Value = Kind> {
    pick(&Kind::ALL)
}

fn batch(kind: Kind, seed: u64, options: &Options) -> Vec<Value> {
    let mut options = options.clone();
    if kind == Kind::InscricaoEstadual
        && options
            .uf
            .is_some_and(|uf| ![Uf::Sp, Uf::Rj, Uf::Mg].contains(&uf))
    {
        options.uf = None;
    }
    generate_many(kind, 4, Some(seed), &options).unwrap().items
}

/// The string `validate` should accept for a generated value, if any.
fn validatable_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) => Some(text.clone()),
        Value::CreditCard(card) => Some(card.number.clone()),
        Value::BankAccount(account) => Some(account.formatted.clone()),
        _ => None,
    }
}

proptest! {
    #[test]
    fn every_generated_document_validates(kind in kind(), seed in any::<u64>(), options in options()) {
        for value in batch(kind, seed, &options) {
            if let Some(text) = validatable_text(&value) {
                let result = validate(kind, &text);
                prop_assert!(result.is_ok(), "{kind} {text:?}: {result:?}");
            }
        }
    }

    #[test]
    fn masked_and_unmasked_round_trip(kind in kind(), seed in any::<u64>(), options in options()) {
        prop_assume!(kind.is_validatable());
        let masked = batch(kind, seed, &Options { masked: true, ..options.clone() });
        let plain = batch(kind, seed, &Options { masked: false, ..options });
        for (masked, plain) in masked.iter().zip(&plain) {
            let (Some(masked), Some(plain)) = (validatable_text(masked), validatable_text(plain)) else {
                continue;
            };
            let from_masked = validate(kind, &masked).unwrap();
            let from_plain = validate(kind, &plain).unwrap();
            prop_assert_eq!(&from_masked, &from_plain);
            prop_assert_eq!(&from_masked.formatted, &masked);
            if kind != Kind::BankAccount {
                prop_assert_eq!(&from_plain.value, &plain);
            }
        }
    }

    #[test]
    fn same_seed_same_output(kind in kind(), seed in any::<u64>(), options in options()) {
        prop_assert_eq!(batch(kind, seed, &options), batch(kind, seed, &options));
    }

    #[test]
    fn options_shape_the_output(seed in any::<u64>(), uf in pick(&Uf::ALL), min in 0u8..=90, span in 0u8..=30) {
        let options = Options {
            uf: Some(uf),
            min_age: Some(min),
            max_age: Some(min + span),
            reference_date: reference(),
            ..Options::default()
        };
        for value in batch(Kind::Person, seed, &options) {
            let Value::Person(person) = value else { unreachable!() };
            prop_assert_eq!(person.address.uf, uf);
            prop_assert!((min..=min + span).contains(&person.age));
            let cpf = validate(Kind::Cpf, &person.cpf).unwrap();
            let in_region = matches!(cpf.details, Some(Details::Cpf { ref states, .. }) if states.contains(&uf));
            prop_assert!(in_region, "{} for {uf}", person.cpf);
            prop_assert!(validate(Kind::Rg, &person.rg).is_ok());
            let cep = validate(Kind::Cep, &person.address.cep).unwrap();
            prop_assert_eq!(cep.details, Some(Details::State { uf }));
            let domain = person.email.rsplit('@').next().unwrap_or_default();
            prop_assert!(["example.com", "example.net", "example.org"].contains(&domain));
            prop_assert!(person.email.is_ascii());
        }
        for value in batch(Kind::Company, seed, &options) {
            let Value::Company(company) = value else { unreachable!() };
            prop_assert!(validate(Kind::Cnpj, &company.cnpj).is_ok());
            prop_assert_eq!(company.state_registration.is_some(), [Uf::Sp, Uf::Rj, Uf::Mg].contains(&uf));
            if let Some(ie) = &company.state_registration {
                let ie = validate(Kind::InscricaoEstadual, ie).unwrap();
                prop_assert_eq!(ie.details, Some(Details::State { uf }));
            }
            prop_assert!(company.opening_date < reference().unwrap());
            prop_assert!(company.email.ends_with(".example.com"));
        }
        for value in batch(Kind::TituloEleitor, seed, &options) {
            let titulo = validate(Kind::TituloEleitor, value.as_text().unwrap()).unwrap();
            let matches_uf = matches!(titulo.details, Some(Details::TituloEleitor { uf: Some(u), .. }) if u == uf);
            prop_assert!(matches_uf);
        }
    }

    #[test]
    fn alphanumeric_cnpj_has_letters(seed in any::<u64>()) {
        let options = Options { alphanumeric_cnpj: true, ..Options::default() };
        for value in batch(Kind::Cnpj, seed, &options) {
            let cnpj = validate(Kind::Cnpj, value.as_text().unwrap()).unwrap();
            let alphanumeric = matches!(cnpj.details, Some(Details::Cnpj { alphanumeric: true, .. }));
            prop_assert!(alphanumeric, "{}", cnpj.value);
        }
    }

    #[test]
    fn validators_never_panic(kind in kind(), input in ".{0,40}") {
        let _ = validate(kind, &input);
        let _ = detect(&input);
    }

    #[test]
    fn validators_never_panic_on_document_like_input(kind in kind(), input in "[0-9A-Za-z .\\-/]{0,40}") {
        let _ = validate(kind, &input);
        let _ = detect(&input);
    }
}

#[test]
fn generated_cards_pass_luhn_and_match_the_prefix_table() {
    let starts_with_any = |number: &str, prefixes: &[std::ops::RangeInclusive<u32>]| {
        prefixes.iter().any(|range| {
            let width = range.start().to_string().len();
            number[..width]
                .parse::<u32>()
                .is_ok_and(|p| range.contains(&p))
        })
    };
    for brand in CardBrand::ALL {
        let options = Options {
            card_brand: Some(brand),
            reference_date: reference(),
            ..Options::default()
        };
        let cards = generate_many(Kind::CreditCard, 500, Some(11), &options).unwrap();
        for value in cards.items {
            let Value::CreditCard(card) = value else {
                unreachable!()
            };
            let number = card.number.as_str();
            assert!(is_luhn_valid(number), "{number}");
            assert_eq!(card.brand, brand);
            assert_eq!(CardBrand::detect(number), Some(brand), "{number}");
            assert_eq!(number.len(), brand.lengths()[0]);
            assert_eq!(card.cvv.len(), if brand == CardBrand::Amex { 4 } else { 3 });
            // An independent copy of each brand's prefix table.
            let ok = match brand {
                CardBrand::Visa => number.starts_with('4'),
                CardBrand::Mastercard => starts_with_any(number, &[51..=55, 2221..=2720]),
                CardBrand::Amex => starts_with_any(number, &[34..=34, 37..=37]),
                CardBrand::Diners => starts_with_any(number, &[300..=305, 36..=36, 38..=38]),
                CardBrand::Hipercard => starts_with_any(
                    number,
                    &[
                        606_282..=606_282,
                        384_100..=384_100,
                        384_140..=384_140,
                        384_160..=384_160,
                    ],
                ),
                CardBrand::Elo => starts_with_any(
                    number,
                    &[
                        401_178..=401_179,
                        431_274..=431_274,
                        438_935..=438_935,
                        451_416..=451_416,
                        457_393..=457_393,
                        457_631..=457_632,
                        504_175..=504_175,
                        506_699..=506_778,
                        509_000..=509_999,
                        627_780..=627_780,
                        636_297..=636_297,
                        636_368..=636_368,
                        650_031..=650_033,
                        650_035..=650_051,
                        650_405..=650_439,
                        650_485..=650_538,
                        650_541..=650_598,
                        650_700..=650_718,
                        650_720..=650_727,
                        650_901..=650_978,
                        651_652..=651_679,
                        655_000..=655_019,
                        655_021..=655_058,
                    ],
                ),
            };
            assert!(ok, "{brand:?} {number}");
            let (month, year) = card.expiry.split_once('/').unwrap();
            assert!((1..=12).contains(&month.parse::<u8>().unwrap()));
            assert!((27..=31).contains(&year.parse::<u8>().unwrap()));
        }
    }
}

#[test]
fn batch_is_capped() {
    let options = Options::default();
    assert!(generate_many(Kind::Cpf, MAX_BATCH, Some(1), &options).is_ok());
    let error = generate_many(Kind::Cpf, MAX_BATCH + 1, Some(1), &options).unwrap_err();
    assert_eq!(
        serde_json::to_value(&error).unwrap(),
        serde_json::json!({"error": "too_many", "requested": MAX_BATCH + 1, "max": MAX_BATCH})
    );
}

#[test]
fn unseeded_batches_report_a_reproducible_seed() {
    let options = Options {
        reference_date: reference(),
        ..Options::default()
    };
    let first = generate_many(Kind::Person, 3, None, &options).unwrap();
    let again = generate_many(Kind::Person, 3, Some(first.seed), &options).unwrap();
    assert_eq!(first, again);
}

#[test]
fn different_seeds_differ() {
    let options = Options::default();
    let a = generate_many(Kind::Cpf, 20, Some(1), &options).unwrap();
    let b = generate_many(Kind::Cpf, 20, Some(2), &options).unwrap();
    assert_ne!(a.items, b.items);
}

#[test]
fn values_serialize_for_the_http_layer() {
    let options = Options {
        masked: true,
        uf: Some(Uf::Mg),
        reference_date: reference(),
        ..Options::default()
    };
    let cpf = generate_many(Kind::Cpf, 1, Some(3), &options).unwrap();
    let json = serde_json::to_value(&cpf).unwrap();
    assert_eq!(json["kind"], "cpf");
    assert!(json["items"][0].is_string());

    let company = generate_many(Kind::Company, 1, Some(3), &options).unwrap();
    let json = serde_json::to_value(&company).unwrap();
    let record = &json["items"][0];
    assert!(record["corporate_name"].is_string());
    assert_eq!(record["address"]["uf"], "MG");
    assert!(record["opening_date"].as_str().unwrap().len() == 10);

    let normalized = validate(Kind::Cpf, "52998224725").unwrap();
    assert_eq!(
        serde_json::to_value(&normalized).unwrap(),
        serde_json::json!({
            "kind": "cpf",
            "value": "52998224725",
            "formatted": "529.982.247-25",
            "details": {"fiscal_region": 7, "states": ["ES", "RJ"]}
        })
    );
    let error = validate(Kind::Cpf, "123").unwrap_err();
    assert_eq!(
        serde_json::to_value(&error).unwrap(),
        serde_json::json!({"error": "wrong_length", "expected": "11", "found": 3})
    );
}

#[test]
fn seeds_are_stable_across_releases() {
    // Pinned output: if this changes, saved seeds stop reproducing data.
    let options = Options {
        masked: true,
        reference_date: reference(),
        ..Options::default()
    };
    let cpfs = generate_many(Kind::Cpf, 3, Some(42), &options).unwrap();
    let texts: Vec<&str> = cpfs.items.iter().filter_map(Value::as_text).collect();
    assert_eq!(
        texts,
        ["948.264.836-60", "433.871.649-55", "646.985.353-60"]
    );
}
