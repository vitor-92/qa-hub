//! The error type shared by every client method.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

/// Result alias for this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything a call to Jira or Confluence can fail with.
///
/// Atlassian error bodies are parsed into `messages` (Jira's `errorMessages`,
/// Confluence's `errors[].title`/`detail`, or a top-level `message`) and, for
/// Jira validation failures, `field_errors` (Jira's `errors` object, keyed by
/// field id).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The site, credentials or an argument were rejected before any request
    /// was sent.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// 401: the e-mail or API token is wrong, or the token was revoked.
    #[error("Atlassian rejected the credentials (401)")]
    Unauthorized,

    /// 403: authenticated, but the account lacks a permission.
    #[error("Atlassian denied access (403){}", join_messages(.messages))]
    Forbidden { messages: Vec<String> },

    /// 404: the resource does not exist, or the account cannot see it.
    #[error("not found (404){}", join_messages(.messages))]
    NotFound { messages: Vec<String> },

    /// 409: for Confluence page updates, someone else saved a newer version
    /// first. Read the page again and retry with its version number.
    #[error("conflict (409){}", join_messages(.messages))]
    Conflict { messages: Vec<String> },

    /// 429 (or 503) after the one retry this client makes, or when the
    /// server asked for a longer wait than the configured cap.
    #[error("rate limited by Atlassian{}", retry_hint(.retry_after))]
    RateLimited { retry_after: Option<Duration> },

    /// 400 or 422: the request was understood but rejected.
    #[error("Atlassian rejected the request{}", validation_summary(.messages, .field_errors))]
    Validation {
        messages: Vec<String>,
        field_errors: BTreeMap<String, String>,
    },

    /// The request did not complete within the configured timeout.
    #[error("the request to Atlassian timed out")]
    Timeout,

    /// Any other HTTP status, or a transport failure (`status` is `None`).
    #[error("HTTP error{}: {message}", status.map(|s| format!(" {s}")).unwrap_or_default())]
    Http {
        status: Option<u16>,
        message: String,
    },

    /// The response did not have the documented shape.
    #[error("could not decode the Atlassian response: {0}")]
    Decode(String),
}

impl Error {
    /// The HTTP status behind this error, when there was one.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Unauthorized => Some(401),
            Self::Forbidden { .. } => Some(403),
            Self::NotFound { .. } => Some(404),
            Self::Conflict { .. } => Some(409),
            Self::RateLimited { .. } => Some(429),
            Self::Validation { .. } => Some(400),
            Self::Http { status, .. } => *status,
            Self::InvalidInput(_) | Self::Timeout | Self::Decode(_) => None,
        }
    }

    /// Builds the error for a non-success response.
    pub(crate) fn from_response(status: u16, body: &str, retry_after: Option<Duration>) -> Self {
        let (messages, field_errors) = parse_error_body(body);
        match status {
            400 | 422 => Self::Validation {
                messages,
                field_errors,
            },
            401 => Self::Unauthorized,
            403 => Self::Forbidden { messages },
            404 => Self::NotFound { messages },
            409 => Self::Conflict { messages },
            429 => Self::RateLimited { retry_after },
            _ => {
                let mut all = messages;
                all.extend(field_errors.into_iter().map(|(k, v)| format!("{k}: {v}")));
                let message = if all.is_empty() {
                    snippet(body)
                } else {
                    all.join("; ")
                };
                Self::Http {
                    status: Some(status),
                    message,
                }
            }
        }
    }

    pub(crate) fn transport(error: &reqwest::Error) -> Self {
        if error.is_timeout() {
            return Self::Timeout;
        }
        Self::Http {
            status: error.status().map(|s| s.as_u16()),
            message: describe_transport(error),
        }
    }
}

/// Describes a transport error without its URL, which may carry a JQL query.
fn describe_transport(error: &reqwest::Error) -> String {
    let mut message = String::from(if error.is_connect() {
        "connection failed"
    } else if error.is_body() {
        "request body failed"
    } else if error.is_decode() {
        "response body failed"
    } else {
        "request failed"
    });
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}

/// Pulls messages and field errors out of the error shapes Atlassian uses:
///
/// - Jira: `{"errorMessages": ["..."], "errors": {"summary": "..."}}`
/// - Confluence v2: `{"errors": [{"status": 400, "code": "...", "title": "...", "detail": "..."}]}`
/// - Confluence v1 and gateways: `{"message": "..."}`
pub(crate) fn parse_error_body(body: &str) -> (Vec<String>, BTreeMap<String, String>) {
    let mut messages = Vec::new();
    let mut fields = BTreeMap::new();
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return (messages, fields);
    };
    if let Some(list) = value.get("errorMessages").and_then(Value::as_array) {
        messages.extend(list.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    match value.get("errors") {
        Some(Value::Object(map)) => {
            for (field, message) in map {
                let text = match message {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                fields.insert(field.clone(), text);
            }
        }
        Some(Value::Array(list)) => {
            for item in list {
                let title = item.get("title").and_then(Value::as_str);
                let detail = item.get("detail").and_then(Value::as_str);
                let text = match (title, detail) {
                    (Some(t), Some(d)) if !d.is_empty() && d != t => format!("{t}: {d}"),
                    (Some(t), _) => t.to_owned(),
                    (None, Some(d)) => d.to_owned(),
                    (None, None) => match item.get("message").and_then(Value::as_str) {
                        Some(m) => m.to_owned(),
                        None => continue,
                    },
                };
                messages.push(text);
            }
        }
        _ => {}
    }
    if messages.is_empty()
        && let Some(message) = value.get("message").and_then(Value::as_str)
    {
        messages.push(message.to_owned());
    }
    (messages, fields)
}

fn snippet(body: &str) -> String {
    const MAX: usize = 300;
    let trimmed = body.trim();
    if trimmed.chars().count() <= MAX {
        return trimmed.to_owned();
    }
    let cut: String = trimmed.chars().take(MAX).collect();
    format!("{cut}...")
}

fn join_messages(messages: &[String]) -> String {
    if messages.is_empty() {
        String::new()
    } else {
        format!(": {}", messages.join("; "))
    }
}

fn retry_hint(retry_after: &Option<Duration>) -> String {
    retry_after
        .map(|d| format!("; retry after {} s", d.as_secs()))
        .unwrap_or_default()
}

fn validation_summary(messages: &[String], fields: &BTreeMap<String, String>) -> String {
    let mut parts: Vec<String> = messages.to_vec();
    parts.extend(fields.iter().map(|(k, v)| format!("{k}: {v}")));
    join_messages(&parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jira_error_body() {
        let (messages, fields) = parse_error_body(
            r#"{"errorMessages":["Issue does not exist"],"errors":{"summary":"Summary is required."}}"#,
        );
        assert_eq!(messages, vec!["Issue does not exist"]);
        assert_eq!(
            fields.get("summary").map(String::as_str),
            Some("Summary is required.")
        );
    }

    #[test]
    fn parses_confluence_v2_error_body() {
        let (messages, fields) = parse_error_body(
            r#"{"errors":[{"status":409,"code":"CONFLICT","title":"Version must be incremented","detail":null}]}"#,
        );
        assert_eq!(messages, vec!["Version must be incremented"]);
        assert!(fields.is_empty());
    }

    #[test]
    fn parses_plain_message_and_tolerates_garbage() {
        let (messages, _) = parse_error_body(r#"{"statusCode":403,"message":"No access"}"#);
        assert_eq!(messages, vec!["No access"]);
        let (messages, fields) = parse_error_body("<html>Bad gateway</html>");
        assert!(messages.is_empty() && fields.is_empty());
    }

    #[test]
    fn maps_statuses() {
        assert!(matches!(
            Error::from_response(401, "", None),
            Error::Unauthorized
        ));
        assert!(matches!(
            Error::from_response(502, "<html>Bad gateway</html>", None),
            Error::Http { status: Some(502), ref message } if message == "<html>Bad gateway</html>"
        ));
        let error = Error::from_response(400, r#"{"errors":{"priority":"bad"}}"#, None);
        assert_eq!(
            error.to_string(),
            "Atlassian rejected the request: priority: bad"
        );
        assert_eq!(error.status(), Some(400));
    }
}
