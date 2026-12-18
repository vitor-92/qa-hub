use axum::{
    Json,
    extract::{FromRequest, Request},
};
use serde::de::DeserializeOwned;
use validator::{Validate, ValidationErrors};

use crate::error::{ApiError, FieldError};

/// JSON body extractor that also runs the type's `validator` rules. Handlers
/// that take `ValidatedJson<T>` only ever see input that passed validation.
#[derive(Debug)]
pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;

        value.validate().map_err(to_api_error)?;
        Ok(Self(value))
    }
}

fn to_api_error(errors: ValidationErrors) -> ApiError {
    let mut fields: Vec<FieldError> = errors
        .field_errors()
        .into_iter()
        .flat_map(|(field, problems)| {
            problems.iter().map(move |problem| {
                let message = problem.message.as_ref().map_or_else(
                    || format!("failed rule: {}", problem.code),
                    ToString::to_string,
                );
                FieldError::new(field.to_string(), message)
            })
        })
        .collect();

    // HashMap iteration order is random; sort so responses are stable.
    fields.sort_by(|a, b| a.field.cmp(&b.field));
    ApiError::Validation(fields)
}

/// Serde helper that strips surrounding whitespace before validation runs, so
/// an email pasted with a trailing space is accepted instead of rejected.
/// Use as `#[serde(deserialize_with = "trimmed")]`.
pub fn trimmed<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = <String as serde::Deserialize>::deserialize(deserializer)?;
    Ok(raw.trim().to_owned())
}

/// [`trimmed`] for optional fields: `null` or a missing field stays `None`.
/// Use as `#[serde(default, deserialize_with = "trimmed_option")]`.
pub fn trimmed_option<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = <Option<String> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(raw.map(|value| value.trim().to_owned()))
}

/// For optional fields where `null` means something: a missing field is
/// `None`, `null` is `Some(None)` and a value is `Some(Some(value))`. Use as
/// `#[serde(default, deserialize_with = "double_option")]`.
pub fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    <Option<T> as serde::Deserialize>::deserialize(deserializer).map(Some)
}
