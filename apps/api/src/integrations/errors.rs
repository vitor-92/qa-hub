//! Turns `qa_hub_atlassian::Error` into the API's error envelope, with codes a
//! client can branch on: `jira_unauthorized`, `jira_forbidden`,
//! `jira_validation` (with field messages), `jira_rate_limited`,
//! `jira_unreachable`, and the same with a `confluence_` prefix.

use axum::http::StatusCode;
use qa_hub_atlassian::Error;

use crate::error::{ApiError, FieldError};

/// Which product a call went to, which prefixes the error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    Jira,
    Confluence,
}

impl Product {
    const fn name(self) -> &'static str {
        match self {
            Self::Jira => "Jira",
            Self::Confluence => "Confluence",
        }
    }

    const fn code(self, kind: Kind) -> &'static str {
        match (self, kind) {
            (Self::Jira, Kind::Unauthorized) => "jira_unauthorized",
            (Self::Jira, Kind::Forbidden) => "jira_forbidden",
            (Self::Jira, Kind::NotFound) => "jira_not_found",
            (Self::Jira, Kind::Conflict) => "jira_conflict",
            (Self::Jira, Kind::RateLimited) => "jira_rate_limited",
            (Self::Jira, Kind::Validation) => "jira_validation",
            (Self::Jira, Kind::Unreachable) => "jira_unreachable",
            (Self::Confluence, Kind::Unauthorized) => "confluence_unauthorized",
            (Self::Confluence, Kind::Forbidden) => "confluence_forbidden",
            (Self::Confluence, Kind::NotFound) => "confluence_not_found",
            (Self::Confluence, Kind::Conflict) => "confluence_conflict",
            (Self::Confluence, Kind::RateLimited) => "confluence_rate_limited",
            (Self::Confluence, Kind::Validation) => "confluence_validation",
            (Self::Confluence, Kind::Unreachable) => "confluence_unreachable",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    RateLimited,
    Validation,
    Unreachable,
}

fn joined(messages: &[String]) -> String {
    if messages.is_empty() {
        String::new()
    } else {
        format!(": {}", messages.join("; "))
    }
}

fn coded(status: StatusCode, code: &'static str, message: String) -> ApiError {
    ApiError::Coded {
        status,
        code,
        message,
        fields: Vec::new(),
    }
}

/// Maps a failed Atlassian call. Upstream bodies contribute their messages,
/// which describe the request, never the credentials.
pub fn upstream(product: Product, error: Error) -> ApiError {
    let name = product.name();
    tracing::warn!(product = name, %error, "atlassian call failed");
    match error {
        Error::Unauthorized => coded(
            StatusCode::BAD_GATEWAY,
            product.code(Kind::Unauthorized),
            format!(
                "{name} rejected the stored credentials (401). Check the account e-mail and API token in Integrations."
            ),
        ),
        Error::Forbidden { messages } => coded(
            StatusCode::BAD_GATEWAY,
            product.code(Kind::Forbidden),
            format!(
                "The connected Atlassian account may not do this in {name} (403){}",
                joined(&messages)
            ),
        ),
        Error::NotFound { messages } => coded(
            StatusCode::NOT_FOUND,
            product.code(Kind::NotFound),
            format!("{name} could not find it (404){}", joined(&messages)),
        ),
        Error::Conflict { messages } => coded(
            StatusCode::CONFLICT,
            product.code(Kind::Conflict),
            format!("{name} reported a conflict (409){}", joined(&messages)),
        ),
        Error::RateLimited { retry_after } => coded(
            StatusCode::TOO_MANY_REQUESTS,
            product.code(Kind::RateLimited),
            match retry_after {
                Some(wait) => format!(
                    "{name} is rate limiting requests; try again in {} s",
                    wait.as_secs().max(1)
                ),
                None => format!("{name} is rate limiting requests; try again shortly"),
            },
        ),
        Error::Validation {
            messages,
            field_errors,
        } => ApiError::Coded {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: product.code(Kind::Validation),
            message: format!("{name} rejected the request{}", joined(&messages)),
            fields: field_errors
                .into_iter()
                .map(|(field, message)| FieldError::new(field, message))
                .collect(),
        },
        Error::InvalidInput(message) => ApiError::Coded {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: product.code(Kind::Validation),
            message,
            fields: Vec::new(),
        },
        Error::Timeout => coded(
            StatusCode::BAD_GATEWAY,
            product.code(Kind::Unreachable),
            format!("{name} did not answer in time"),
        ),
        Error::Http { status, .. } => coded(
            StatusCode::BAD_GATEWAY,
            product.code(Kind::Unreachable),
            match status {
                Some(status) => format!("{name} answered with an unexpected status ({status})"),
                None => format!("{name} could not be reached"),
            },
        ),
        Error::Decode(_) => coded(
            StatusCode::BAD_GATEWAY,
            product.code(Kind::Unreachable),
            format!("{name} answered with an unexpected response"),
        ),
        _ => coded(
            StatusCode::BAD_GATEWAY,
            product.code(Kind::Unreachable),
            format!("{name} could not be reached"),
        ),
    }
}

/// `503 integrations_disabled`: the server has no encryption key.
#[must_use]
pub fn disabled() -> ApiError {
    coded(
        StatusCode::SERVICE_UNAVAILABLE,
        "integrations_disabled",
        "Integrations are turned off on this server: set INTEGRATIONS_ENCRYPTION_KEY (32 random bytes in base64, e.g. `openssl rand -base64 32`) and restart the API.".into(),
    )
}

/// `409 integration_not_connected`: the workspace has no Atlassian connection.
#[must_use]
pub fn not_connected() -> ApiError {
    coded(
        StatusCode::CONFLICT,
        "integration_not_connected",
        "This workspace is not connected to Atlassian yet; connect it in Integrations.".into(),
    )
}

/// `409 integration_not_configured`: the project lacks a setting.
#[must_use]
pub fn not_configured(what: &str) -> ApiError {
    coded(
        StatusCode::CONFLICT,
        "integration_not_configured",
        format!("Choose {what} for this project in Integrations first."),
    )
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, time::Duration};

    use axum::response::IntoResponse;

    use super::*;

    fn parts(error: ApiError) -> (StatusCode, String) {
        let code = match &error {
            ApiError::Coded { code, .. } => (*code).to_owned(),
            other => panic!("unexpected {other:?}"),
        };
        (error.into_response().status(), code)
    }

    #[test]
    fn maps_every_error_kind() {
        let cases = [
            (
                Error::Unauthorized,
                StatusCode::BAD_GATEWAY,
                "jira_unauthorized",
            ),
            (
                Error::Forbidden { messages: vec![] },
                StatusCode::BAD_GATEWAY,
                "jira_forbidden",
            ),
            (
                Error::RateLimited {
                    retry_after: Some(Duration::from_secs(30)),
                },
                StatusCode::TOO_MANY_REQUESTS,
                "jira_rate_limited",
            ),
            (Error::Timeout, StatusCode::BAD_GATEWAY, "jira_unreachable"),
            (
                Error::Http {
                    status: None,
                    message: "connection refused".into(),
                },
                StatusCode::BAD_GATEWAY,
                "jira_unreachable",
            ),
        ];
        for (error, status, code) in cases {
            assert_eq!(
                parts(upstream(Product::Jira, error)),
                (status, code.to_owned())
            );
        }
        assert_eq!(
            parts(upstream(
                Product::Confluence,
                Error::Conflict { messages: vec![] }
            )),
            (StatusCode::CONFLICT, "confluence_conflict".to_owned())
        );
    }

    #[test]
    fn keeps_field_messages() {
        let mut field_errors = BTreeMap::new();
        field_errors.insert(
            "priority".to_owned(),
            "Priority name 'P0' is not valid".to_owned(),
        );
        let error = upstream(
            Product::Jira,
            Error::Validation {
                messages: vec![],
                field_errors,
            },
        );
        let ApiError::Coded { code, fields, .. } = &error else {
            panic!("unexpected {error:?}");
        };
        assert_eq!(*code, "jira_validation");
        assert_eq!(fields[0].field, "priority");
    }
}
