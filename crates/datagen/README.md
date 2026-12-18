# qa-hub-datagen

Generators and validators for Brazilian test data, in the spirit of the
4Devs tool set. It is a pure library: no I/O, no async, no database. The
QA Hub API uses it for bulk generation and validation.

```rust
use qa_hub_datagen::{Kind, Options, generate_many, validate, detect};

let batch = generate_many(Kind::Cpf, 100, Some(42), &Options::default())?;
let ok = validate(Kind::Cnpj, "12.ABC.345/01DE-35")?;
let guesses = detect("529.982.247-25"); // best guess first: Kind::Cpf
```

## What it generates

| Kind | Output | Options used |
|---|---|---|
| `cpf` | `529.982.247-25` | `masked`, `uf` (sets the fiscal region digit) |
| `cnpj` | `11.222.333/0001-81` or `12.ABC.345/01DE-35` | `masked`, `alphanumeric_cnpj` |
| `rg` | `03.021.415-4` (SP rule) | `masked` |
| `cnh` | `65821310502` | |
| `titulo_eleitor` | `1000 0000 0124` | `masked`, `uf` |
| `pis` | `239.92734.77-0` | `masked` |
| `renavam` | `13824652268` | |
| `certidao` | `104539 01 55 2013 1 00012 021 0000123 21` | `masked`, `certificate` (birth, marriage, death) |
| `inscricao_estadual` | SP `110.042.490.114`, RJ `99.999.99-3`, MG `062.307.904/0081` | `masked`, `uf` |
| `plate` | `ABC-1234` or `BRA2E19` | `masked`, `plate_format` |
| `credit_card` | brand, number, holder, expiry, CVV | `masked`, `card_brand` |
| `bank_account` | bank, agency, account, check digits | `bank` |
| `cep` | `01310-100` | `masked`, `uf` |
| `address` | street, number, complement, neighbourhood, city, UF, CEP | `masked`, `uf` |
| `person` | name, sex, birth date, age, CPF, RG, e-mail, mobile, address | `masked`, `uf`, `sex`, `min_age`, `max_age` |
| `company` | corporate and trade name, CNPJ, Inscrição Estadual, opening date, e-mail, phone, address | `masked`, `uf`, `alphanumeric_cnpj` |

Every kind except `address`, `person` and `company` has a validator. A
validator accepts the masked and the unmasked form and returns the
canonical value, the masked value and any facts the document encodes (CPF
fiscal region, Título state, card brand, CEP state). Failures are typed:
empty input, invalid character, wrong length, repeated sequence, bad check
digit, invalid format, unknown code.

`generate_many` is deterministic: the same seed, options and
`reference_date` give the same items on every platform, because it uses
Xoshiro256++, a generator `rand` keeps stable. Without a seed it draws
one and returns it, so any batch can be reproduced. Batches are capped at
`MAX_BATCH` (10,000).

## Check-digit rules and sources

- **CPF**: two mod-11 digits with weights 10..2 and 11..2; remainder 0 or
  1 gives 0. The 9th digit is the Receita Federal fiscal region (8 is SP,
  7 is RJ and ES, and so on). Receita Federal rule.
- **CNPJ**: two mod-11 digits with weights 5..2,9..2 and 6..2,9..2. For the
  alphanumeric CNPJ (issued from July 2026, Receita Federal Normative
  Instruction 2.229/2024) each of the first 12 positions counts as its ASCII
  code minus 48, so `A` is 17. Tested against the example in Serpro's
  check-digit guide, `12.ABC.345/01DE-35`.
- **RG**: the São Paulo (SSP-SP) rule: 8 digits weighted 2..9, check digit
  `11 - sum mod 11`, where 10 is `X` and 11 is `0`. Other states have no
  published rule, so an RG from another state may not pass.
- **CNH**: DENATRAN rule as implemented by the validate-docbr project,
  including the "discount of 2" when the first digit overflows.
- **Título de Eleitor**: TSE rule: sequence weighted 2..9, then state code
  and first digit weighted 7, 8, 9; SP and MG turn a remainder of 0 into 1.
- **PIS/PASEP/NIS**: Caixa rule, weights 3,2,9,8,7,6,5,4,3,2.
- **RENAVAM**: DENATRAN rule, weights 3,2,9,8,7,6,5,4,3,2 and
  `sum * 10 mod 11`.
- **Certidão matrícula**: CNJ Provimentos 2 and 3 of 2009: two mod-11
  digits whose weights cycle 2..10, 0, 1, ...; 10 becomes 1.
- **Inscrição Estadual**: SINTEGRA specifications for SP (two digits,
  weights 1,3,4,5,6,7,8,10 and 3,2,10..2), RJ (weights 2,7,6,5,4,3,2) and
  MG (a mod-10 digit with a `0` inserted after the municipality, then mod
  11). Each is tested against the example in its SINTEGRA page.
- **Credit cards**: ISO/IEC 7812 Luhn digit and the brands' published
  prefix ranges: Visa 4; Mastercard 51-55 and 2221-2720; Amex 34, 37
  (15 digits, 4-digit CVV); Diners 300-305, 36, 38 (14 digits);
  Hipercard 606282 and 3841x0; Elo's BIN list. Elo is checked before
  Visa because some Elo BINs start with 4.
- **Bank accounts**: Banco do Brasil (agency and account mod 11, 10 is
  `X`), Itaú (mod-10 DAC over agency and account) and Bradesco (mod 11, 10
  is `P`) follow the rules widely documented for those banks' CNAB
  interchange layouts.

Known-valid examples in the unit tests come from Receita Federal, Serpro,
SINTEGRA and the validate-docbr test suite; each test names its source.

## Limitations

- RG follows the São Paulo rule only.
- Inscrição Estadual covers SP (industry and commerce, not rural
  producers), RJ and MG. A company outside those states has no
  `state_registration`.
- Títulos with a 9-digit sequence (13 digits, some SP and MG voters) are
  not supported.
- Caixa, Santander, Inter and Nubank accounts are plausible numbers with a
  random check digit (`check_digits_verified: false`). Their validator only
  checks the structure.
- The BB and Bradesco rules were checked by hand against their published
  descriptions, not against a real account. The Itaú rule matches the
  commonly quoted example agency 2545, account 02366-1.
- CEPs are drawn from the state's Correios range. They match the state but
  not necessarily the city, and may not exist.
- Street and neighbourhood names are generic on purpose. Names are random
  combinations of common names. E-mails use the reserved `example.com`,
  `example.net` and `example.org` domains (RFC 2606).
- Generated card numbers pass Luhn and brand checks but belong to no
  account; payment sandboxes may still reject them.
- Without `reference_date`, ages and expiry dates are computed from the
  system date, so a seed only reproduces a batch on the same day.
