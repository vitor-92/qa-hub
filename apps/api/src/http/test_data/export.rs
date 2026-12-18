//! Generated batches as files: CSV with records flattened to columns, a JSON
//! array, or SQL `INSERT` statements.

use std::fmt::Write as _;

use qa_hub_datagen::{
    Kind, Value,
    finance::{BankAccount, CreditCard},
    records::{Address, Company, Person},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// File format of `POST /v1/test-data/export`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    #[default]
    Csv,
    Json,
    Sql,
}

impl ExportFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Sql => "sql",
        }
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Json => "application/json",
            Self::Sql => "application/sql; charset=utf-8",
        }
    }
}

/// Rows per `INSERT` statement: large enough to load fast, small enough for
/// any database's statement size limit.
const SQL_ROWS_PER_INSERT: usize = 500;

/// Longest accepted table name, Postgres's identifier limit.
const MAX_IDENTIFIER_LEN: usize = 63;

const ADDRESS_COLUMNS: [&str; 7] = [
    "street",
    "number",
    "complement",
    "neighborhood",
    "city",
    "uf",
    "cep",
];

const ADDRESS_PREFIXED: [&str; 7] = [
    "address_street",
    "address_number",
    "address_complement",
    "address_neighborhood",
    "address_city",
    "address_uf",
    "address_cep",
];

/// Column names of `kind`, in order. A document kind has one column named
/// after it; a record's nested address is flattened with an `address_` prefix.
pub fn columns(kind: Kind) -> Vec<&'static str> {
    match kind {
        Kind::CreditCard => vec!["brand", "number", "holder", "expiry", "cvv"],
        Kind::BankAccount => vec![
            "bank",
            "bank_code",
            "bank_name",
            "agency",
            "agency_check_digit",
            "account",
            "account_check_digit",
            "formatted",
            "check_digits_verified",
        ],
        Kind::Address => ADDRESS_COLUMNS.to_vec(),
        Kind::Person => [
            "name",
            "sex",
            "birth_date",
            "age",
            "cpf",
            "rg",
            "email",
            "mobile_phone",
        ]
        .into_iter()
        .chain(ADDRESS_PREFIXED)
        .collect(),
        Kind::Company => [
            "corporate_name",
            "trade_name",
            "cnpj",
            "state_registration",
            "opening_date",
            "email",
            "phone",
        ]
        .into_iter()
        .chain(ADDRESS_PREFIXED)
        .collect(),
        document => vec![document.as_str()],
    }
}

/// One field of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Text(String),
    Int(u32),
    Bool(bool),
    Null,
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<Option<String>> for Cell {
    fn from(text: Option<String>) -> Self {
        text.map_or(Self::Null, Self::Text)
    }
}

/// The serde name of an enum value (`"SP"`, `"visa"`), the same string the
/// JSON output uses.
fn name_of<T: Serialize>(value: T) -> Cell {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => Cell::Text(name),
        _ => Cell::Null,
    }
}

/// The cells of one item, matching [`columns`]. Records are destructured in
/// full so a new field in the crate fails to compile here until it has a
/// column.
pub fn row(item: Value) -> Vec<Cell> {
    match item {
        Value::Text(text) => vec![Cell::Text(text)],
        Value::CreditCard(CreditCard {
            brand,
            number,
            holder,
            expiry,
            cvv,
        }) => vec![
            name_of(brand),
            number.into(),
            holder.into(),
            expiry.into(),
            cvv.into(),
        ],
        Value::BankAccount(BankAccount {
            bank,
            bank_code,
            bank_name,
            agency,
            agency_check_digit,
            account,
            account_check_digit,
            formatted,
            check_digits_verified,
        }) => vec![
            name_of(bank),
            bank_code.into(),
            bank_name.into(),
            agency.into(),
            agency_check_digit.into(),
            account.into(),
            account_check_digit.into(),
            formatted.into(),
            Cell::Bool(check_digits_verified),
        ],
        Value::Address(address) => address_cells(address),
        Value::Person(Person {
            name,
            sex,
            birth_date,
            age,
            cpf,
            rg,
            email,
            mobile_phone,
            address,
        }) => {
            let mut cells = vec![
                name.into(),
                name_of(sex),
                Cell::Text(birth_date.to_string()),
                Cell::Int(age.into()),
                cpf.into(),
                rg.into(),
                email.into(),
                mobile_phone.into(),
            ];
            cells.extend(address_cells(address));
            cells
        }
        Value::Company(Company {
            corporate_name,
            trade_name,
            cnpj,
            state_registration,
            opening_date,
            email,
            phone,
            address,
        }) => {
            let mut cells = vec![
                corporate_name.into(),
                trade_name.into(),
                cnpj.into(),
                state_registration.into(),
                Cell::Text(opening_date.to_string()),
                email.into(),
                phone.into(),
            ];
            cells.extend(address_cells(address));
            cells
        }
    }
}

fn address_cells(
    Address {
        street,
        number,
        complement,
        neighborhood,
        city,
        uf,
        cep,
    }: Address,
) -> Vec<Cell> {
    vec![
        street.into(),
        number.into(),
        complement.into(),
        neighborhood.into(),
        city.into(),
        name_of(uf),
        cep.into(),
    ]
}

/// RFC 4180 CSV: a header row, CRLF line endings, fields quoted only when
/// they contain a comma, a quote or a line break. `NULL` is an empty field.
pub fn to_csv(kind: Kind, items: Vec<Value>) -> String {
    let mut out = String::new();
    push_csv_line(&mut out, columns(kind).into_iter().map(str::to_owned));
    for item in items {
        push_csv_line(
            &mut out,
            row(item).into_iter().map(|cell| match cell {
                Cell::Text(text) => text,
                Cell::Int(number) => number.to_string(),
                Cell::Bool(flag) => flag.to_string(),
                Cell::Null => String::new(),
            }),
        );
    }
    out
}

fn push_csv_line(out: &mut String, fields: impl Iterator<Item = String>) {
    for (i, field) in fields.enumerate() {
        if i > 0 {
            out.push(',');
        }
        if field.contains([',', '"', '\r', '\n']) {
            out.push('"');
            out.push_str(&field.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(&field);
        }
    }
    out.push_str("\r\n");
}

/// `INSERT` statements for `table`, which must already have passed
/// [`parse_table_name`]. Strings are single-quoted with quotes doubled, the
/// standard SQL escape that Postgres, MySQL and SQLite all accept.
pub fn to_sql(kind: Kind, table: &str, items: Vec<Value>) -> String {
    let header = format!(
        "INSERT INTO {table} ({}) VALUES\n",
        columns(kind).join(", ")
    );
    let mut out = String::new();
    let rows: Vec<Vec<Cell>> = items.into_iter().map(row).collect();
    for chunk in rows.chunks(SQL_ROWS_PER_INSERT) {
        out.push_str(&header);
        for (i, cells) in chunk.iter().enumerate() {
            out.push_str("  (");
            for (j, cell) in cells.iter().enumerate() {
                if j > 0 {
                    out.push_str(", ");
                }
                match cell {
                    Cell::Text(text) => {
                        let _ = write!(out, "'{}'", text.replace('\'', "''"));
                    }
                    Cell::Int(number) => {
                        let _ = write!(out, "{number}");
                    }
                    Cell::Bool(true) => out.push_str("TRUE"),
                    Cell::Bool(false) => out.push_str("FALSE"),
                    Cell::Null => out.push_str("NULL"),
                }
            }
            out.push(')');
            out.push_str(if i + 1 == chunk.len() { ";\n" } else { ",\n" });
        }
    }
    out
}

/// Checks a table name for the SQL export: an identifier of letters, digits
/// and underscores that does not start with a digit, optionally qualified by
/// a schema (`qa.people`). Nothing else is accepted, so the name can be
/// written into the statement as is.
pub fn parse_table_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("must not be empty");
    }
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() > 2 {
        return Err("must be a table name, optionally qualified by one schema");
    }
    for part in parts {
        if part.is_empty() || part.len() > MAX_IDENTIFIER_LEN {
            return Err("each part must have between 1 and 63 characters");
        }
        if part.starts_with(|c: char| c.is_ascii_digit()) {
            return Err("must not start with a digit");
        }
        if !part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err("may contain only letters, digits and underscores");
        }
    }
    Ok(name.to_owned())
}

/// `test-data-cpf-5-seed-42.csv`. The web app builds the same name.
pub fn file_name(kind: Kind, count: usize, seed: u64, format: ExportFormat) -> String {
    format!(
        "test-data-{}-{count}-seed-{seed}.{}",
        kind.as_str().replace('_', "-"),
        format.extension()
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use qa_hub_datagen::{Date, Options, generate_many};

    use super::*;

    fn batch(kind: Kind, count: usize) -> Vec<Value> {
        let options = Options {
            reference_date: Date::new(2026, 7, 1),
            ..Options::default()
        };
        generate_many(kind, count, Some(7), &options).unwrap().items
    }

    #[test]
    fn every_row_matches_its_columns() {
        for kind in Kind::ALL {
            let width = columns(kind).len();
            for item in batch(kind, 5) {
                assert_eq!(row(item).len(), width, "{kind}");
            }
        }
    }

    #[test]
    fn csv_has_a_header_and_one_line_per_item() {
        let csv = to_csv(Kind::Person, batch(Kind::Person, 3));
        let lines: Vec<&str> = csv.split_terminator("\r\n").collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with("name,sex,birth_date,age,cpf,"));
        assert!(lines[0].ends_with("address_uf,address_cep"));
    }

    #[test]
    fn csv_quotes_fields_that_need_it() {
        let mut out = String::new();
        push_csv_line(
            &mut out,
            ["plain", "a,b", "say \"hi\""]
                .into_iter()
                .map(str::to_owned),
        );
        assert_eq!(out, "plain,\"a,b\",\"say \"\"hi\"\"\"\r\n");
    }

    #[test]
    fn sql_escapes_quotes_and_splits_large_batches() {
        let items = vec![Value::Text("D'Ávila".into()); SQL_ROWS_PER_INSERT + 1];
        let sql = to_sql(Kind::Cpf, "people", items);
        assert_eq!(sql.matches("INSERT INTO people (cpf) VALUES").count(), 2);
        assert!(sql.contains("('D''Ávila')"));
        assert_eq!(sql.matches(";\n").count(), 2);
    }

    #[test]
    fn sql_writes_nulls_numbers_and_booleans_unquoted() {
        let sql = to_sql(Kind::BankAccount, "accounts", batch(Kind::BankAccount, 1));
        assert!(sql.contains("TRUE") || sql.contains("FALSE"));
        let sql = to_sql(Kind::Person, "people", batch(Kind::Person, 20));
        assert!(!sql.contains("'NULL'"));
    }

    #[test]
    fn table_names_are_plain_identifiers() {
        for good in ["people", "qa.people", "_tmp1", "  Customers  "] {
            assert!(parse_table_name(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "1people",
            "people; drop table users",
            "a.b.c",
            "\"people\"",
            "peo-ple",
            ".people",
            &"x".repeat(64),
        ] {
            assert!(parse_table_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn file_names_are_reproducible() {
        assert_eq!(
            file_name(Kind::TituloEleitor, 5, 42, ExportFormat::Csv),
            "test-data-titulo-eleitor-5-seed-42.csv"
        );
    }
}
