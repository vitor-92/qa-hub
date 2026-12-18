//! Bank accounts: bank code (COMPE), agency and account with check digits.
//!
//! Real check-digit rules are implemented for Banco do Brasil, Itaú and
//! Bradesco. For the other banks the agency and account are plausible
//! random numbers and the check digit is random: such accounts must never
//! be used against a system that validates them for real.

use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};

use crate::digits::{digits_of, digits_to_string, random_digits, weighted_sum};
use crate::{Details, Kind, Normalized, ValidationError};

/// Supported banks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Bank {
    /// Banco do Brasil, 001. Real rule.
    BancoDoBrasil,
    /// Itaú Unibanco, 341. Real rule.
    Itau,
    /// Bradesco, 237. Real rule.
    Bradesco,
    /// Caixa Econômica Federal, 104. Plausible numbers only.
    Caixa,
    /// Santander, 033. Plausible numbers only.
    Santander,
    /// Banco Inter, 077. Plausible numbers only.
    Inter,
    /// Nu Pagamentos (Nubank), 260. Plausible numbers only.
    Nubank,
}

/// How the parts of an account are shaped for one bank.
struct Layout {
    agency_dv: bool,
    account_len: usize,
}

impl Bank {
    /// Every bank.
    pub const ALL: [Bank; 7] = [
        Self::BancoDoBrasil,
        Self::Itau,
        Self::Bradesco,
        Self::Caixa,
        Self::Santander,
        Self::Inter,
        Self::Nubank,
    ];

    /// Three-digit COMPE code.
    pub fn code(self) -> &'static str {
        match self {
            Self::BancoDoBrasil => "001",
            Self::Itau => "341",
            Self::Bradesco => "237",
            Self::Caixa => "104",
            Self::Santander => "033",
            Self::Inter => "077",
            Self::Nubank => "260",
        }
    }

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::BancoDoBrasil => "Banco do Brasil",
            Self::Itau => "Itaú Unibanco",
            Self::Bradesco => "Bradesco",
            Self::Caixa => "Caixa Econômica Federal",
            Self::Santander => "Santander",
            Self::Inter => "Banco Inter",
            Self::Nubank => "Nu Pagamentos",
        }
    }

    /// Whether the bank's real check-digit rule is implemented.
    pub fn has_check_digit_rule(self) -> bool {
        matches!(self, Self::BancoDoBrasil | Self::Itau | Self::Bradesco)
    }

    /// The bank with a COMPE code.
    pub fn from_code(code: &str) -> Option<Bank> {
        Self::ALL.into_iter().find(|b| b.code() == code)
    }

    fn layout(self) -> Layout {
        let (agency_dv, account_len) = match self {
            Self::BancoDoBrasil => (true, 8),
            Self::Itau => (false, 5),
            Self::Bradesco => (true, 7),
            Self::Caixa | Self::Santander | Self::Inter => (false, 8),
            Self::Nubank => (false, 7),
        };
        Layout {
            agency_dv,
            account_len,
        }
    }

    /// Agency check digit, for banks that have one.
    fn agency_dv(self, agency: &[u8]) -> Option<char> {
        match self {
            // Mod 11, weights 5-2; 10 is X (BB) or P (Bradesco), 11 is 0.
            Self::BancoDoBrasil => Some(mod11_letter(weighted_sum(agency, &[5, 4, 3, 2]), 'X')),
            Self::Bradesco => Some(mod11_letter(weighted_sum(agency, &[5, 4, 3, 2]), 'P')),
            _ => None,
        }
    }

    /// Account check digit when the rule is known.
    fn account_dv(self, agency: &[u8], account: &[u8]) -> Option<char> {
        match self {
            Self::BancoDoBrasil => Some(mod11_letter(
                weighted_sum(account, &[9, 8, 7, 6, 5, 4, 3, 2]),
                'X',
            )),
            Self::Bradesco => Some(mod11_letter(
                weighted_sum(account, &[2, 7, 6, 5, 4, 3, 2]),
                'P',
            )),
            Self::Itau => Some(itau_dac(agency, account)),
            _ => None,
        }
    }
}

/// `11 - (sum mod 11)`, with 10 written as `ten` and 11 as `0`.
fn mod11_letter(sum: u32, ten: char) -> char {
    match 11 - sum % 11 {
        10 => ten,
        11 => '0',
        dv => char::from(b'0' + dv as u8),
    }
}

/// Itaú's DAC: mod 10 over agency (4) and account (5), weights 2, 1, 2, ...
/// from the left, adding the digits of each product.
fn itau_dac(agency: &[u8], account: &[u8]) -> char {
    let sum: u32 = agency
        .iter()
        .chain(account)
        .enumerate()
        .map(|(i, &d)| {
            let product = u32::from(d) * if i % 2 == 0 { 2 } else { 1 };
            product / 10 + product % 10
        })
        .sum();
    char::from(b'0' + ((10 - sum % 10) % 10) as u8)
}

/// A generated bank account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = GeneratedBankAccount))]
pub struct BankAccount {
    /// The bank.
    pub bank: Bank,
    /// COMPE code.
    pub bank_code: String,
    /// Bank name.
    pub bank_name: String,
    /// Agency number, 4 digits.
    pub agency: String,
    /// Agency check digit, for banks that print one.
    pub agency_check_digit: Option<String>,
    /// Account number without its check digit.
    pub account: String,
    /// Account check digit.
    pub account_check_digit: String,
    /// `"BBB AAAA[-D] CCCCCCCC-D"`, the form [`validate`] reads.
    pub formatted: String,
    /// Whether the check digits follow the bank's real rule.
    pub check_digits_verified: bool,
}

fn format(bank: Bank, agency: &str, agency_dv: Option<char>, account: &str, dv: char) -> String {
    match agency_dv {
        Some(a) => format!("{} {agency}-{a} {account}-{dv}", bank.code()),
        None => format!("{} {agency} {account}-{dv}", bank.code()),
    }
}

/// A random account at `bank`, or at a random bank.
pub fn generate<R: Rng + ?Sized>(rng: &mut R, bank: Option<Bank>) -> BankAccount {
    let bank = bank.unwrap_or_else(|| Bank::ALL[rng.random_range(0..Bank::ALL.len())]);
    let layout = bank.layout();
    let agency = match bank {
        Bank::Inter | Bank::Nubank => vec![0, 0, 0, 1],
        _ => random_digits(rng, 4),
    };
    let account = random_digits(rng, layout.account_len);
    let agency_dv = bank.agency_dv(&agency);
    let account_dv = bank
        .account_dv(&agency, &account)
        .unwrap_or_else(|| char::from(b'0' + rng.random_range(0..10u8)));
    let agency = digits_to_string(&agency);
    let account = digits_to_string(&account);
    BankAccount {
        bank,
        bank_code: bank.code().to_owned(),
        bank_name: bank.name().to_owned(),
        formatted: format(bank, &agency, agency_dv, &account, account_dv),
        agency,
        agency_check_digit: agency_dv.map(String::from),
        account,
        account_check_digit: account_dv.to_string(),
        check_digits_verified: bank.has_check_digit_rule(),
    }
}

/// Splits `"1234-5"` into digits and an optional check character.
fn split_dv(token: &str) -> Result<(&str, Option<char>), ValidationError> {
    let (number, dv) = match token.split_once('-') {
        Some((number, dv)) => {
            let mut chars = dv.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => (number, Some(c.to_ascii_uppercase())),
                _ => {
                    return Err(ValidationError::InvalidFormat {
                        reason: "a check digit is a single character",
                    });
                }
            }
        }
        None => (token, None),
    };
    if let Some((position, character)) = number
        .chars()
        .enumerate()
        .find(|(_, c)| !c.is_ascii_digit())
    {
        return Err(ValidationError::InvalidCharacter {
            character,
            position,
        });
    }
    if number.is_empty() {
        return Err(ValidationError::InvalidFormat {
            reason: "an agency or account number is empty",
        });
    }
    Ok((number, dv))
}

/// Validates `"BBB AAAA[-D] CCCCCCCC-D"`: bank code, agency and account
/// separated by spaces or `/`. For banks without a known rule only the
/// structure is checked, and the details say so.
pub fn validate(input: &str) -> Result<Normalized, ValidationError> {
    let tokens: Vec<&str> = input
        .split(|c: char| c.is_whitespace() || c == '/')
        .filter(|t| !t.is_empty())
        .collect();
    let [bank_code, agency, account] = tokens[..] else {
        return if tokens.is_empty() {
            Err(ValidationError::Empty)
        } else {
            Err(ValidationError::InvalidFormat {
                reason: "expected bank code, agency and account separated by spaces",
            })
        };
    };
    let bank = Bank::from_code(&format!("{bank_code:0>3}")).ok_or_else(|| {
        ValidationError::UnknownCode {
            what: "bank code",
            code: bank_code.to_owned(),
        }
    })?;
    let layout = bank.layout();
    let (agency, agency_dv) = split_dv(agency)?;
    let (account, account_dv) = split_dv(account)?;
    let Some(account_dv) = account_dv else {
        return Err(ValidationError::InvalidFormat {
            reason: "the account needs a check digit after a hyphen",
        });
    };
    if agency.len() != 4 {
        return Err(ValidationError::WrongLength {
            expected: "4",
            found: agency.len(),
        });
    }
    if agency_dv.is_some() != layout.agency_dv && bank.has_check_digit_rule() {
        return Err(ValidationError::InvalidFormat {
            reason: if layout.agency_dv {
                "this bank's agency has a check digit"
            } else {
                "this bank's agency has no check digit"
            },
        });
    }
    let account = if bank.has_check_digit_rule() {
        if account.len() > layout.account_len {
            return Err(ValidationError::WrongLength {
                expected: match bank {
                    Bank::BancoDoBrasil => "up to 8",
                    Bank::Itau => "up to 5",
                    _ => "up to 7",
                },
                found: account.len(),
            });
        }
        format!("{account:0>width$}", width = layout.account_len)
    } else {
        if account.len() > 12 {
            return Err(ValidationError::WrongLength {
                expected: "up to 12",
                found: account.len(),
            });
        }
        account.to_owned()
    };
    let agency_digits = digits_of(agency);
    let account_digits = digits_of(&account);
    if bank.has_check_digit_rule() {
        let agency_ok = agency_dv == bank.agency_dv(&agency_digits);
        let account_ok = Some(account_dv) == bank.account_dv(&agency_digits, &account_digits);
        if !(agency_ok && account_ok) {
            return Err(ValidationError::BadCheckDigit);
        }
    } else if !account_dv.is_ascii_digit() || agency_dv.is_some_and(|c| !c.is_ascii_digit()) {
        return Err(ValidationError::InvalidFormat {
            reason: "check digits must be digits for this bank",
        });
    }
    let formatted = format(bank, agency, agency_dv, &account, account_dv);
    Ok(
        Normalized::new(Kind::BankAccount, formatted.clone(), formatted).with(
            Details::BankAccount {
                bank,
                check_digits_verified: bank.has_check_digit_rule(),
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn itau_example() {
        // Agency 2545, account 02366-1: the DAC example commonly quoted
        // from Itaú's interchange layout documentation.
        let ok = validate("341 2545 02366-1").unwrap();
        assert_eq!(ok.value, "341 2545 02366-1");
        assert_eq!(
            validate("341 2545 02366-2"),
            Err(ValidationError::BadCheckDigit)
        );
    }

    #[test]
    fn banco_do_brasil_and_bradesco_rules() {
        // Computed by hand. Agency 0001: weights 5..2 -> 2, 11-2=9.
        // Account 00012345: weights 9..2 -> 6+10+12+12+10=50, 11-6=5.
        assert!(validate("001 0001-9 12345-5").is_ok());
        assert_eq!(
            validate("1/0001-9/00012345-5").unwrap().value,
            "001 0001-9 00012345-5"
        );
        assert_eq!(
            validate("001 0001-8 12345-5"),
            Err(ValidationError::BadCheckDigit)
        );
        // Bradesco: agency 1234 -> 5+8+9+8=30, 11-8=3; account 0012345 with
        // weights 2,7,6,5,4,3,2 -> 0+0+6+10+12+12+10=50, 11-6=5.
        assert!(validate("237 1234-3 0012345-5").is_ok());
        assert!(matches!(
            validate("237 1234 0012345-5"),
            Err(ValidationError::InvalidFormat { .. })
        ));
    }

    #[test]
    fn structural_only_for_other_banks() {
        let ok = validate("260 0001 1234567-8").unwrap();
        assert_eq!(
            ok.details,
            Some(Details::BankAccount {
                bank: Bank::Nubank,
                check_digits_verified: false
            })
        );
        assert!(matches!(
            validate("999 0001 1234567-8"),
            Err(ValidationError::UnknownCode { .. })
        ));
        assert!(matches!(
            validate("260 0001"),
            Err(ValidationError::InvalidFormat { .. })
        ));
    }

    #[test]
    fn letter_check_digits() {
        // BB writes 10 as X, Bradesco as P. Find an account that needs it.
        let mut rng = crate::test_rng(5);
        let mut seen_letter = false;
        for _ in 0..500 {
            for bank in [Bank::BancoDoBrasil, Bank::Bradesco] {
                let account = generate(&mut rng, Some(bank));
                seen_letter |= account
                    .account_check_digit
                    .chars()
                    .any(|c| c.is_ascii_uppercase());
                assert!(
                    validate(&account.formatted).is_ok(),
                    "{}",
                    account.formatted
                );
            }
        }
        assert!(seen_letter);
    }
}
