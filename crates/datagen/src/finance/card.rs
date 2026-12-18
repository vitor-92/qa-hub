//! Credit card numbers: brand prefixes (IIN ranges), lengths and the Luhn
//! check digit, plus an expiry date and a CVV.

use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};

use crate::digits::{clean_digits, digits_of, digits_to_string};
use crate::luhn::luhn_check_digit;
use crate::{Date, Details, Kind, Normalized, ValidationError};

/// Card brands with a known prefix table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum CardBrand {
    /// Visa.
    Visa,
    /// Mastercard.
    Mastercard,
    /// American Express.
    Amex,
    /// Elo, a Brazilian brand.
    Elo,
    /// Hipercard, a Brazilian brand.
    Hipercard,
    /// Diners Club.
    Diners,
}

/// An inclusive range of card number prefixes with `digits` digits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Iin {
    pub(crate) low: u32,
    pub(crate) high: u32,
    pub(crate) digits: u32,
}

const fn iin(low: u32, high: u32) -> Iin {
    let mut digits = 1;
    let mut n = low;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    Iin { low, high, digits }
}

const VISA: &[Iin] = &[iin(4, 4)];
const MASTERCARD: &[Iin] = &[iin(51, 55), iin(2221, 2720)];
const AMEX: &[Iin] = &[iin(34, 34), iin(37, 37)];
const DINERS: &[Iin] = &[iin(300, 305), iin(36, 36), iin(38, 38)];
const HIPERCARD: &[Iin] = &[
    iin(606_282, 606_282),
    iin(384_100, 384_100),
    iin(384_140, 384_140),
    iin(384_160, 384_160),
];
/// Elo's published BIN ranges. Several sit inside Visa's `4` range, so
/// detection checks Elo first.
const ELO: &[Iin] = &[
    iin(401_178, 401_179),
    iin(431_274, 431_274),
    iin(438_935, 438_935),
    iin(451_416, 451_416),
    iin(457_393, 457_393),
    iin(457_631, 457_632),
    iin(504_175, 504_175),
    iin(506_699, 506_778),
    iin(509_000, 509_999),
    iin(627_780, 627_780),
    iin(636_297, 636_297),
    iin(636_368, 636_368),
    iin(650_031, 650_033),
    iin(650_035, 650_051),
    iin(650_405, 650_439),
    iin(650_485, 650_538),
    iin(650_541, 650_598),
    iin(650_700, 650_718),
    iin(650_720, 650_727),
    iin(650_901, 650_978),
    iin(651_652, 651_679),
    iin(655_000, 655_019),
    iin(655_021, 655_058),
];

/// Brands in detection order: specific ranges before the broad ones they overlap.
const DETECTION_ORDER: [CardBrand; 6] = [
    CardBrand::Elo,
    CardBrand::Hipercard,
    CardBrand::Amex,
    CardBrand::Diners,
    CardBrand::Mastercard,
    CardBrand::Visa,
];

impl CardBrand {
    /// Every brand.
    pub const ALL: [CardBrand; 6] = [
        Self::Visa,
        Self::Mastercard,
        Self::Amex,
        Self::Elo,
        Self::Hipercard,
        Self::Diners,
    ];

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Visa => "Visa",
            Self::Mastercard => "Mastercard",
            Self::Amex => "American Express",
            Self::Elo => "Elo",
            Self::Hipercard => "Hipercard",
            Self::Diners => "Diners Club",
        }
    }

    pub(crate) fn prefixes(self) -> &'static [Iin] {
        match self {
            Self::Visa => VISA,
            Self::Mastercard => MASTERCARD,
            Self::Amex => AMEX,
            Self::Elo => ELO,
            Self::Hipercard => HIPERCARD,
            Self::Diners => DINERS,
        }
    }

    /// Accepted number lengths. Generated numbers use the first one.
    pub fn lengths(self) -> &'static [usize] {
        match self {
            Self::Visa => &[16, 13, 19],
            Self::Mastercard | Self::Elo => &[16],
            Self::Amex => &[15],
            Self::Hipercard => &[16, 19],
            Self::Diners => &[14, 16],
        }
    }

    /// CVV length: 4 for Amex (the CID), 3 otherwise.
    pub fn cvv_len(self) -> usize {
        if self == Self::Amex { 4 } else { 3 }
    }

    /// The brand whose prefix table matches `digits`, if any.
    pub fn detect(digits: &str) -> Option<CardBrand> {
        DETECTION_ORDER.into_iter().find(|brand| {
            brand.prefixes().iter().any(|range| {
                digits
                    .get(..range.digits as usize)
                    .and_then(|p| p.parse::<u32>().ok())
                    .is_some_and(|p| (range.low..=range.high).contains(&p))
            })
        })
    }
}

/// A generated credit card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GeneratedCreditCard))]
pub struct CreditCard {
    /// Brand.
    pub brand: CardBrand,
    /// Card number, grouped with spaces when masked.
    pub number: String,
    /// Holder name as printed, upper case without accents.
    pub holder: String,
    /// Expiry as `MM/YY`.
    pub expiry: String,
    /// Security code.
    pub cvv: String,
}

/// Groups a card number the way it is embossed: 4-6-5 for 15 digits,
/// 4-6-4 for 14, groups of four otherwise.
fn group(number: &str) -> String {
    let sizes: &[usize] = match number.len() {
        15 => &[4, 6, 5],
        14 => &[4, 6, 4],
        _ => &[4, 4, 4, 4, 4],
    };
    let mut out = String::with_capacity(number.len() + 4);
    let mut rest = number;
    for &size in sizes {
        if rest.is_empty() {
            break;
        }
        let (head, tail) = rest.split_at(size.min(rest.len()));
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(head);
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// A random card number of `brand`: a prefix from the brand's table,
/// random digits, and the Luhn check digit.
pub fn generate_number<R: Rng + ?Sized>(rng: &mut R, brand: CardBrand) -> String {
    let prefixes = brand.prefixes();
    let range = prefixes[rng.random_range(0..prefixes.len())];
    let prefix = rng.random_range(range.low..=range.high);
    let len = brand.lengths()[0];
    let mut digits = digits_of(&prefix.to_string());
    while digits.len() < len - 1 {
        digits.push(rng.random_range(0..10));
    }
    digits.push(luhn_check_digit(&digits));
    digits_to_string(&digits)
}

/// A random card with an expiry 1 to 5 years after `today`.
pub fn generate<R: Rng + ?Sized>(
    rng: &mut R,
    brand: Option<CardBrand>,
    holder: String,
    today: Date,
    masked: bool,
) -> CreditCard {
    let brand = brand.unwrap_or_else(|| CardBrand::ALL[rng.random_range(0..CardBrand::ALL.len())]);
    let number = generate_number(rng, brand);
    let month = rng.random_range(1..=12);
    let year = (today.year() + rng.random_range(1..=5)) % 100;
    let cvv = digits_to_string(
        &(0..brand.cvv_len())
            .map(|_| rng.random_range(0..10))
            .collect::<Vec<u8>>(),
    );
    CreditCard {
        brand,
        number: if masked { group(&number) } else { number },
        holder,
        expiry: format!("{month:02}/{year:02}"),
        cvv,
    }
}

/// Validates a card number: 12 to 19 digits passing Luhn. A number whose
/// prefix belongs to a supported brand must also have one of its lengths.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let value = clean_digits(input)?;
    if !(12..=19).contains(&value.len()) {
        return Err(ValidationError::WrongLength {
            expected: "12 to 19",
            found: value.len(),
        });
    }
    crate::digits::reject_repeated(&value)?;
    let brand = CardBrand::detect(&value);
    if let Some(brand) = brand
        && !brand.lengths().contains(&value.len())
    {
        return Err(ValidationError::InvalidFormat {
            reason: "the length does not match the card brand",
        });
    }
    if !crate::luhn::is_luhn_valid(&value) {
        return Err(ValidationError::BadCheckDigit);
    }
    let formatted = group(&value);
    Ok(Normalized::new(Kind::CreditCard, value, formatted).with(Details::CreditCard { brand }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid_test_numbers() {
        // Public test numbers from payment processors' sandbox docs.
        let cases = [
            ("4111 1111 1111 1111", Some(CardBrand::Visa)),
            ("5555 5555 5555 4444", Some(CardBrand::Mastercard)),
            ("2223 0031 2200 3222", Some(CardBrand::Mastercard)),
            ("3782 822463 10005", Some(CardBrand::Amex)),
            ("3056 930902 5904", Some(CardBrand::Diners)),
            ("6062 8256 2425 4001", Some(CardBrand::Hipercard)),
            ("6011 1111 1111 1117", None),
        ];
        for (number, brand) in cases {
            let ok = validate(number).unwrap_or_else(|e| panic!("{number}: {e}"));
            assert_eq!(ok.details, Some(Details::CreditCard { brand }), "{number}");
            assert_eq!(ok.formatted, number);
        }
    }

    #[test]
    fn elo_wins_over_visa() {
        assert_eq!(CardBrand::detect("4011780000000000"), Some(CardBrand::Elo));
        assert_eq!(CardBrand::detect("6363680000000000"), Some(CardBrand::Elo));
        assert_eq!(CardBrand::detect("4011770000000000"), Some(CardBrand::Visa));
        assert_eq!(
            CardBrand::detect("3841400000000000"),
            Some(CardBrand::Hipercard)
        );
        assert_eq!(
            CardBrand::detect("3800000000000000"),
            Some(CardBrand::Diners)
        );
    }

    #[test]
    fn known_invalid() {
        assert_eq!(
            validate("4111 1111 1111 1112"),
            Err(ValidationError::BadCheckDigit)
        );
        assert!(matches!(
            validate("378282246310005 0"),
            Err(ValidationError::InvalidFormat { .. })
        ));
        assert!(matches!(
            validate("4111"),
            Err(ValidationError::WrongLength { .. })
        ));
    }

    #[test]
    fn amex_has_four_digit_cvv() {
        let mut rng = crate::test_rng(9);
        let today = Date::new(2026, 1, 1).unwrap();
        let card = generate(&mut rng, Some(CardBrand::Amex), "ANA".into(), today, true);
        assert_eq!(card.cvv.len(), 4);
        assert_eq!(card.number.len(), 17);
        let year: i32 = card.expiry[3..].parse().unwrap();
        assert!((27..=31).contains(&year));
    }
}
