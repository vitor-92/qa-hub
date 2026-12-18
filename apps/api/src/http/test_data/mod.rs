//! Test data: Brazilian documents, cards, accounts, addresses, people and
//! companies, generated and validated by `qa-hub-datagen`.
//!
//! Every route is stateless: nothing is stored, so any signed-in user may
//! call them and no workspace permission applies.

mod catalog;
mod export;

use axum::{
    Json,
    extract::{DefaultBodyLimit, Query, Request, rejection::QueryRejection},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use qa_hub_datagen::{
    Batch, Date, Details, GenerateError, Kind, Options, ValidationError, detect, generate_many,
    validate as validate_value,
};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use validator::Validate;

// utoipa reads a type named `Value` as "any JSON"; the alias keeps the
// generated schema.
use qa_hub_datagen::Value as GeneratedItem;

pub use catalog::TestDataCatalog;
pub use export::ExportFormat;

use super::validation::ValidatedJson;
use crate::{
    auth::CurrentUser,
    error::{ApiError, ApiResult, ErrorBody, ErrorDetail, FieldError},
    state::AppState,
};

const TAG: &str = "test-data";

/// Most values one validate-batch call accepts.
pub const MAX_VALIDATE_BATCH: usize = 1000;

/// Longest value accepted for validation. The longest document, a
/// certidão matrícula with its mask, has 40 characters.
const MAX_VALUE_CHARS: u64 = 256;

/// Largest request body. A full validate-batch (1000 values of up to 256
/// characters) fits; generation requests are a few hundred bytes.
const BODY_LIMIT_BYTES: usize = 512 * 1024;

/// Batches larger than this are generated on the blocking thread pool.
const BLOCKING_THRESHOLD: usize = 500;

/// Largest accepted seed: JavaScript's `Number.MAX_SAFE_INTEGER`, so a seed
/// survives a round trip through a browser without losing digits.
pub const MAX_SEED: u64 = (1 << 53) - 1;

#[derive(OpenApi)]
#[openapi(tags((
    name = TAG,
    description = "Generate and validate Brazilian test data: documents, cards, bank accounts, addresses, people and companies"
)))]
struct TestDataDoc;

/// The test-data routes, with their own tag and body size limit. Merged into
/// the API router as one block.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(TestDataDoc::openapi())
        .routes(routes!(kinds))
        .routes(routes!(generate))
        .routes(routes!(export))
        .routes(routes!(validate))
        .routes(routes!(validate_batch))
        .layer(middleware::from_fn(reject_large_bodies))
        .layer(DefaultBodyLimit::max(BODY_LIMIT_BYTES))
}

/// Refuses a body whose declared length is over the limit with `413` in the
/// standard envelope, before it is read. `DefaultBodyLimit` stays as the
/// backstop for a body sent without a length, which the JSON extractor then
/// reports as a `400`.
async fn reject_large_bodies(request: Request, next: Next) -> Response {
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok());
    if declared.is_some_and(|length| length > BODY_LIMIT_BYTES) {
        let body = ErrorBody {
            error: ErrorDetail {
                code: "payload_too_large",
                message: format!("the request body is larger than {BODY_LIMIT_BYTES} bytes"),
                fields: Vec::new(),
            },
        };
        return (StatusCode::PAYLOAD_TOO_LARGE, Json(body)).into_response();
    }
    next.run(request).await
}

// ---------------------------------------------------------------- generate

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct GenerateRequest {
    #[schema(value_type = qa_hub_datagen::Kind, example = "cpf")]
    pub kind: String,
    /// How many items, from 1 to 10000.
    #[schema(minimum = 1, maximum = 10000, example = 10)]
    pub count: u64,
    /// Reproduces an earlier batch. Omit it for a random one; the response
    /// carries the seed used either way.
    #[schema(minimum = 0, maximum = 9_007_199_254_740_991_u64, example = 42)]
    pub seed: Option<u64>,
    /// Options for the kind; see `GET /v1/test-data/kinds` for which apply.
    #[serde(default)]
    #[schema(value_type = Option<qa_hub_datagen::Options>)]
    pub options: Map<String, serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GenerateResponse {
    pub kind: Kind,
    /// Seed that reproduces this batch, given the same options and
    /// `reference_date`.
    #[schema(example = 42)]
    pub seed: u64,
    /// "Today" for ages, expiry dates and years. Send it back in `options`
    /// to reproduce the batch on another day.
    #[schema(value_type = String, format = Date, example = "2026-07-01")]
    pub reference_date: Date,
    /// Strings for documents, objects for records.
    pub items: Vec<GeneratedItem>,
}

/// A generation request that passed validation.
#[derive(Debug, Clone)]
struct GenerateSpec {
    kind: Kind,
    count: usize,
    seed: u64,
    options: Options,
    reference_date: Date,
}

impl GenerateRequest {
    /// Checks every field and reports all problems at once.
    fn into_spec(self) -> ApiResult<GenerateSpec> {
        let mut fields = Vec::new();

        let kind = parse_kind(&self.kind, &mut fields);
        let count = usize::try_from(self.count)
            .ok()
            .filter(|count| (1..=qa_hub_datagen::MAX_BATCH).contains(count));
        if count.is_none() {
            fields.push(FieldError::new(
                "count",
                format!("must be between 1 and {}", qa_hub_datagen::MAX_BATCH),
            ));
        }
        if self.seed.is_some_and(|seed| seed > MAX_SEED) {
            fields.push(FieldError::new(
                "seed",
                format!("must be between 0 and {MAX_SEED}"),
            ));
        }
        let options = parse_options(self.options, &mut fields);

        if let (Some(kind), Some(options)) = (kind, &options)
            && let Err(error) = options.check(kind)
        {
            fields.extend(option_errors(&error));
        }

        match (kind, count, options) {
            (Some(kind), Some(count), Some(mut options)) if fields.is_empty() => {
                let reference_date = *options.reference_date.get_or_insert_with(Date::today);
                Ok(GenerateSpec {
                    kind,
                    count,
                    // Masked to 53 bits so the seed stays exact in JavaScript.
                    seed: self
                        .seed
                        .unwrap_or_else(|| rand::random::<u64>() & MAX_SEED),
                    options,
                    reference_date,
                })
            }
            _ => Err(ApiError::Validation(fields)),
        }
    }
}

impl GenerateSpec {
    /// Generates the batch.
    ///
    /// Generation is pure CPU work. A large batch (10,000 people with
    /// addresses) keeps a core busy for long enough to stall the async worker
    /// thread it runs on, and every request queued behind it, so batches over
    /// [`BLOCKING_THRESHOLD`] move to Tokio's blocking pool. Small ones run
    /// inline, where they cost less than the hand-off.
    async fn run(self) -> ApiResult<Batch> {
        if self.count > BLOCKING_THRESHOLD {
            tokio::task::spawn_blocking(move || self.generate())
                .await
                .map_err(|error| ApiError::Internal(error.into()))?
        } else {
            self.generate()
        }
    }

    fn generate(&self) -> ApiResult<Batch> {
        // The options were checked in `into_spec`, so this cannot fail on input.
        generate_many(self.kind, self.count, Some(self.seed), &self.options)
            .map_err(|error| ApiError::Internal(error.into()))
    }
}

fn parse_kind(raw: &str, fields: &mut Vec<FieldError>) -> Option<Kind> {
    let kind = raw.trim().parse::<Kind>().ok();
    if kind.is_none() {
        fields.push(FieldError::new("kind", "is not a known kind"));
    }
    kind
}

/// Parses `options` one key at a time, so each bad option gets its own
/// field error instead of one opaque message for the whole object.
fn parse_options(
    raw: Map<String, serde_json::Value>,
    fields: &mut Vec<FieldError>,
) -> Option<Options> {
    let before = fields.len();
    for (key, value) in &raw {
        let single = Map::from_iter([(key.clone(), value.clone())]);
        if let Err(error) = serde_json::from_value::<Options>(single.into()) {
            let message = error.to_string();
            let message = if message.starts_with("unknown field") {
                "is not a known option".to_owned()
            } else {
                format!("has an invalid value: {message}")
            };
            fields.push(FieldError::new(format!("options.{key}"), message));
        }
    }
    if fields.len() > before {
        return None;
    }
    // Every key parsed on its own, so the whole object parses too.
    serde_json::from_value(raw.into()).ok()
}

fn option_errors(error: &GenerateError) -> Vec<FieldError> {
    match error {
        GenerateError::InvalidAgeRange { min, max } => {
            if max > &qa_hub_datagen::MAX_AGE {
                vec![FieldError::new(
                    "options.max_age",
                    format!("must be at most {}", qa_hub_datagen::MAX_AGE),
                )]
            } else {
                vec![FieldError::new(
                    "options.min_age",
                    format!("must not be greater than the maximum age ({max}); got {min}"),
                )]
            }
        }
        GenerateError::UnsupportedUf { kind, uf } => vec![FieldError::new(
            "options.uf",
            format!("{kind} cannot be generated for {uf}; use SP, RJ or MG"),
        )],
        GenerateError::TooMany { max, .. } => vec![FieldError::new(
            "count",
            format!("must be between 1 and {max}"),
        )],
    }
}

/// List the generators with the options each one reads.
#[utoipa::path(
    get,
    path = "/v1/test-data/kinds",
    tag = TAG,
    security(("session" = [])),
    responses(
        (status = 200, description = "Generators in display order", body = TestDataCatalog),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub async fn kinds(_user: CurrentUser) -> Json<TestDataCatalog> {
    Json(catalog::catalog())
}

/// Generate a batch of test data. The same seed, options and reference date
/// always give the same items.
#[utoipa::path(
    post,
    path = "/v1/test-data/generate",
    tag = TAG,
    security(("session" = [])),
    request_body = GenerateRequest,
    responses(
        (status = 200, description = "The generated batch", body = GenerateResponse),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 413, description = "Request body over 512 KiB", body = ErrorBody),
        (status = 422, description = "Unknown kind, count out of range or invalid options", body = ErrorBody),
    )
)]
pub async fn generate(
    _user: CurrentUser,
    ValidatedJson(body): ValidatedJson<GenerateRequest>,
) -> ApiResult<Json<GenerateResponse>> {
    let spec = body.into_spec()?;
    let reference_date = spec.reference_date;
    let batch = spec.run().await?;
    Ok(Json(GenerateResponse {
        kind: batch.kind,
        seed: batch.seed,
        reference_date,
        items: batch.items,
    }))
}

// ------------------------------------------------------------------ export

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// `csv` (default), `json` or `sql`.
    #[serde(default)]
    #[param(inline)]
    pub format: ExportFormat,
    /// Table of the SQL `INSERT` statements: letters, digits and
    /// underscores, optionally `schema.table`. Defaults to the kind's name.
    #[param(example = "customers")]
    pub table: Option<String>,
}

/// Generate a batch and download it as a CSV, JSON or SQL file. Takes the
/// same body as generate; records become one column per field, with the
/// address flattened into `address_*` columns.
#[utoipa::path(
    post,
    path = "/v1/test-data/export",
    tag = TAG,
    security(("session" = [])),
    params(ExportQuery),
    request_body = GenerateRequest,
    responses(
        (status = 200, description = "The file, sent as an attachment named after the kind, count and seed",
            headers(("content-disposition" = String, description = "`attachment; filename=\"test-data-cpf-10-seed-42.csv\"`")),
            content(
                (String = "text/csv"),
                (Vec<GeneratedItem> = "application/json"),
                (String = "application/sql"),
            )
        ),
        (status = 400, description = "Malformed request body or unknown format", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 413, description = "Request body over 512 KiB", body = ErrorBody),
        (status = 422, description = "Invalid generation request or table name", body = ErrorBody),
    )
)]
pub async fn export(
    _user: CurrentUser,
    query: Result<Query<ExportQuery>, QueryRejection>,
    ValidatedJson(body): ValidatedJson<GenerateRequest>,
) -> ApiResult<Response> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;

    // Report problems with the body and the table name together.
    let table = query
        .table
        .as_deref()
        .map(export::parse_table_name)
        .transpose();
    let (spec, table) = match (body.into_spec(), table) {
        (Ok(spec), Ok(table)) => (spec, table),
        (spec, table) => {
            let mut fields = match spec {
                Ok(_) => Vec::new(),
                Err(ApiError::Validation(fields)) => fields,
                Err(other) => return Err(other),
            };
            if let Err(message) = table {
                fields.push(FieldError::new("table", message));
            }
            return Err(ApiError::Validation(fields));
        }
    };

    let kind = spec.kind;
    let count = spec.count;
    let batch = spec.run().await?;
    let file_name = export::file_name(kind, count, batch.seed, query.format);
    let seed = batch.seed;

    // Formatting 10,000 rows is quick next to generating them; it runs on
    // the same thread as the response.
    let body = match query.format {
        ExportFormat::Csv => export::to_csv(kind, batch.items),
        ExportFormat::Json => serde_json::to_string_pretty(&batch.items)
            .map_err(|error| ApiError::Internal(error.into()))?,
        ExportFormat::Sql => {
            let table = table.unwrap_or_else(|| kind.as_str().to_owned());
            export::to_sql(kind, &table, batch.items)
        }
    };

    Ok((
        [
            (header::CONTENT_TYPE, query.format.content_type().to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{file_name}\""),
            ),
            (
                header::HeaderName::from_static("x-test-data-seed"),
                seed.to_string(),
            ),
        ],
        body,
    )
        .into_response())
}

// ---------------------------------------------------------------- validate

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct ValidateRequest {
    /// The kind to validate as. Omit it to detect the kind.
    #[schema(value_type = Option<qa_hub_datagen::Kind>, example = "cpf")]
    pub kind: Option<String>,
    /// Masked or unmasked, e.g. `529.982.247-25` or `52998224725`.
    #[validate(length(max = MAX_VALUE_CHARS, message = "must have at most 256 characters"))]
    #[schema(example = "529.982.247-25", max_length = 256)]
    pub value: String,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct ValidateBatchRequest {
    /// The kind every value should be. Omit it to detect each value's kind.
    #[schema(value_type = Option<qa_hub_datagen::Kind>, example = "cpf")]
    pub kind: Option<String>,
    /// One value per line of the user's input, at most 1000.
    #[validate(length(min = 1, max = 1000, message = "must have between 1 and 1000 values"))]
    #[schema(example = json!(["529.982.247-25", "111.111.111-11"]))]
    pub values: Vec<String>,
}

/// Why a value is not valid. `code` is stable; clients translate it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InvalidCode {
    /// Nothing but whitespace and mask separators.
    Empty,
    /// A character that is neither part of the document nor a separator.
    InvalidCharacter,
    /// Too many or too few significant characters.
    WrongLength,
    /// Every digit is the same, e.g. `111.111.111-11`.
    RepeatedSequence,
    /// The check digits do not match.
    BadCheckDigit,
    /// The characters are allowed but not in this arrangement.
    InvalidFormat,
    /// A code inside the document (state, bank, CEP range) is unknown.
    UnknownCode,
    /// Detection only: no supported kind accepts the value.
    Unrecognized,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvalidValue {
    pub code: InvalidCode,
    /// English explanation, for logs and API users.
    #[schema(example = "the check digit does not match")]
    pub message: String,
    /// `wrong_length`: accepted lengths, e.g. `11` or `13, 16 or 19`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_length: Option<String>,
    /// `wrong_length`: significant characters found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found_length: Option<usize>,
    /// `invalid_character`: the character, as typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    /// `invalid_character`: zero-based position in the trimmed input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
    /// `unknown_code`: the code found in the input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown_code: Option<String>,
}

impl InvalidValue {
    fn new(code: InvalidCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            expected_length: None,
            found_length: None,
            character: None,
            position: None,
            unknown_code: None,
        }
    }
}

impl From<ValidationError> for InvalidValue {
    fn from(error: ValidationError) -> Self {
        let message = error.to_string();
        match error {
            ValidationError::Empty => Self::new(InvalidCode::Empty, message),
            ValidationError::InvalidCharacter {
                character,
                position,
            } => Self {
                character: Some(character.to_string()),
                position: Some(position),
                ..Self::new(InvalidCode::InvalidCharacter, message)
            },
            ValidationError::WrongLength { expected, found } => Self {
                expected_length: Some(expected.to_owned()),
                found_length: Some(found),
                ..Self::new(InvalidCode::WrongLength, message)
            },
            ValidationError::RepeatedSequence => Self::new(InvalidCode::RepeatedSequence, message),
            ValidationError::BadCheckDigit => Self::new(InvalidCode::BadCheckDigit, message),
            ValidationError::InvalidFormat { .. } => Self::new(InvalidCode::InvalidFormat, message),
            ValidationError::UnknownCode { code, .. } => Self {
                unknown_code: Some(code),
                ..Self::new(InvalidCode::UnknownCode, message)
            },
            // Records are refused with a 422 before validation runs, so this
            // only keeps the match exhaustive.
            ValidationError::NotValidatable { .. } => {
                Self::new(InvalidCode::InvalidFormat, message)
            }
        }
    }
}

/// The outcome of validating one value. An invalid value is a normal
/// result, not an error response.
#[derive(Debug, Serialize, ToSchema)]
pub struct ValidationResult {
    /// The value as sent.
    pub input: String,
    pub valid: bool,
    /// The kind it was validated as: the requested one, or the best guess
    /// when detecting. For a value detection rejects, the kind whose shape
    /// it has (a CPF with a wrong check digit); `null` when nothing fits.
    pub kind: Option<Kind>,
    /// Canonical unmasked value.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "52998224725")]
    pub value: Option<String>,
    /// The value with its official mask.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "529.982.247-25")]
    pub formatted: Option<String>,
    /// Facts the document encodes, such as a CPF's fiscal region.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Details>,
    /// Detection only: other kinds the value is also valid as. An unmasked
    /// 11-digit number can be both a CPF and a CNH.
    pub also_valid_as: Vec<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<InvalidValue>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ValidateBatchResponse {
    /// One result per value, in the order sent.
    pub results: Vec<ValidationResult>,
    pub valid_count: usize,
    pub invalid_count: usize,
}

/// Parses the optional kind of a validate request and refuses records.
fn validation_kind(raw: Option<&str>) -> ApiResult<Option<Kind>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let mut fields = Vec::new();
    let kind = parse_kind(raw, &mut fields).ok_or(ApiError::Validation(fields))?;
    if !kind.is_validatable() {
        return Err(ApiError::invalid_field(
            "kind",
            format!("{kind} is a generated record and has no validation rule"),
        ));
    }
    Ok(Some(kind))
}

fn check(kind: Option<Kind>, input: String) -> ValidationResult {
    let outcome = match kind {
        Some(kind) => validate_value(kind, &input)
            .map(|found| (found, Vec::new()))
            .map_err(|error| (Some(kind), error)),
        None => {
            let mut guesses = detect(&input).into_iter();
            match guesses.next() {
                Some(best) => Ok((best, guesses.map(|other| other.kind).collect())),
                None if is_blank(&input) => Err((None, ValidationError::Empty)),
                None => match near_miss(&input) {
                    Some((kind, error)) => Err((Some(kind), error)),
                    None => {
                        return ValidationResult {
                            input,
                            valid: false,
                            kind: None,
                            value: None,
                            formatted: None,
                            details: None,
                            also_valid_as: Vec::new(),
                            error: Some(InvalidValue::new(
                                InvalidCode::Unrecognized,
                                "no supported document accepts this value",
                            )),
                        };
                    }
                },
            }
        }
    };

    match outcome {
        Ok((found, also_valid_as)) => ValidationResult {
            input,
            valid: true,
            kind: Some(found.kind),
            value: Some(found.value),
            formatted: Some(found.formatted),
            details: found.details,
            also_valid_as,
            error: None,
        },
        Err((kind, error)) => ValidationResult {
            input,
            valid: false,
            kind,
            value: None,
            formatted: None,
            details: None,
            also_valid_as: Vec::new(),
            error: Some(error.into()),
        },
    }
}

/// When detection finds no valid kind, the kind the value was most likely
/// meant to be: one whose length and characters fit but whose check digits
/// fail. A kind whose official mask has the input's shape wins, so
/// `529.982.247-24` is reported as a CPF with a bad check digit rather than
/// as unrecognized.
fn near_miss(input: &str) -> Option<(Kind, ValidationError)> {
    let input_shape = shape(input.trim());
    let mut first = None;
    for kind in Kind::ALL.into_iter().filter(|kind| kind.is_validatable()) {
        let Err(error) = validate_value(kind, input) else {
            continue;
        };
        if !matches!(
            error,
            ValidationError::BadCheckDigit | ValidationError::RepeatedSequence
        ) {
            continue;
        }
        if masked_shape(kind).is_some_and(|mask| mask == input_shape) {
            return Some((kind, error));
        }
        first.get_or_insert((kind, error));
    }
    first
}

/// The input with every letter and digit replaced by `#`.
fn shape(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_alphanumeric() { '#' } else { c })
        .collect()
}

/// The shape of a masked sample of `kind`, e.g. `###.###.###-##` for a CPF.
fn masked_shape(kind: Kind) -> Option<String> {
    let options = Options {
        masked: true,
        reference_date: Date::new(2026, 1, 1),
        ..Options::default()
    };
    let batch = generate_many(kind, 1, Some(0), &options).ok()?;
    batch.items.first()?.as_text().map(shape)
}

fn is_blank(input: &str) -> bool {
    input
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '.' | '-' | '/'))
}

/// Validate one value as a given kind, or detect its kind.
#[utoipa::path(
    post,
    path = "/v1/test-data/validate",
    tag = TAG,
    security(("session" = [])),
    request_body = ValidateRequest,
    responses(
        (status = 200, description = "The result, valid or not", body = ValidationResult),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 413, description = "Request body over 512 KiB", body = ErrorBody),
        (status = 422, description = "Unknown or non-validatable kind, or value too long", body = ErrorBody),
    )
)]
pub async fn validate(
    _user: CurrentUser,
    ValidatedJson(body): ValidatedJson<ValidateRequest>,
) -> ApiResult<Json<ValidationResult>> {
    let kind = validation_kind(body.kind.as_deref())?;
    Ok(Json(check(kind, body.value)))
}

/// Validate up to 1000 values at once, one result per value.
#[utoipa::path(
    post,
    path = "/v1/test-data/validate-batch",
    tag = TAG,
    security(("session" = [])),
    request_body = ValidateBatchRequest,
    responses(
        (status = 200, description = "One result per value", body = ValidateBatchResponse),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 413, description = "Request body over 512 KiB", body = ErrorBody),
        (status = 422, description = "Unknown kind, no values, too many values or a value too long", body = ErrorBody),
    )
)]
pub async fn validate_batch(
    _user: CurrentUser,
    ValidatedJson(body): ValidatedJson<ValidateBatchRequest>,
) -> ApiResult<Json<ValidateBatchResponse>> {
    let kind = validation_kind(body.kind.as_deref())?;
    let too_long: Vec<FieldError> = body
        .values
        .iter()
        .enumerate()
        .filter(|(_, value)| value.chars().count() as u64 > MAX_VALUE_CHARS)
        .map(|(i, _)| FieldError::new(format!("values[{i}]"), "must have at most 256 characters"))
        .collect();
    if !too_long.is_empty() {
        return Err(ApiError::Validation(too_long));
    }

    // At most 1000 short values through check-digit rules: microseconds of
    // work, fine to run inline.
    let results: Vec<ValidationResult> = body
        .values
        .into_iter()
        .map(|value| check(kind, value))
        .collect();
    let valid_count = results.iter().filter(|result| result.valid).count();
    Ok(Json(ValidateBatchResponse {
        invalid_count: results.len() - valid_count,
        valid_count,
        results,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    fn request(body: serde_json::Value) -> GenerateRequest {
        serde_json::from_value(body).unwrap()
    }

    fn field_names(error: ApiError) -> Vec<String> {
        match error {
            ApiError::Validation(fields) => fields.into_iter().map(|f| f.field).collect(),
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn reports_every_bad_field_at_once() {
        let error = request(json!({
            "kind": "passport",
            "count": 0,
            "seed": MAX_SEED + 1,
            "options": { "uf": "XX", "colour": "red" }
        }))
        .into_spec()
        .unwrap_err();
        let mut fields = field_names(error);
        fields.sort();
        assert_eq!(
            fields,
            ["count", "kind", "options.colour", "options.uf", "seed"]
        );
    }

    #[test]
    fn checks_options_against_the_kind() {
        let ages = request(json!({
            "kind": "person", "count": 1, "options": { "min_age": 60, "max_age": 30 }
        }));
        assert_eq!(
            field_names(ages.into_spec().unwrap_err()),
            ["options.min_age"]
        );

        let ie = request(json!({
            "kind": "inscricao_estadual", "count": 1, "options": { "uf": "BA" }
        }));
        assert_eq!(field_names(ie.into_spec().unwrap_err()), ["options.uf"]);
    }

    #[test]
    fn fills_in_seed_and_reference_date() {
        let spec = request(json!({ "kind": "cpf", "count": 3 }))
            .into_spec()
            .unwrap();
        assert!(spec.seed <= MAX_SEED);
        assert_eq!(spec.options.reference_date, Some(spec.reference_date));
    }

    #[test]
    fn detection_without_a_match_is_unrecognized() {
        let result = check(None, "hello".into());
        assert!(!result.valid);
        assert_eq!(result.error.unwrap().code, InvalidCode::Unrecognized);

        let near = check(None, "529.982.247-24".into());
        assert_eq!(near.kind, Some(Kind::Cpf));
        assert_eq!(near.error.unwrap().code, InvalidCode::BadCheckDigit);

        let blank = check(None, " ..- ".into());
        assert_eq!(blank.error.unwrap().code, InvalidCode::Empty);
    }
}
