use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::domain::membership::MembershipRuleError;

/// Every failure a handler can return. The `IntoResponse` impl below is the
/// single place that decides status codes and what is safe to show a client.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("authentication required")]
    Unauthorized,
    #[error("invalid email or password")]
    InvalidCredentials,
    #[error("you do not have permission to perform this action")]
    Forbidden,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Conflict(String),
    /// The change would leave a workspace without an owner.
    #[error("a workspace must keep at least one owner")]
    LastOwner,
    /// The client edited a test case version that is no longer current.
    #[error("{0}")]
    VersionConflict(String),
    /// The folder, or a folder below it, still holds test cases.
    #[error("only folders without test cases can be deleted; move the cases out first")]
    FolderNotEmpty,
    /// Test cases of an archived project are read-only.
    #[error("the project is archived; restore it to change its test cases")]
    ProjectArchived,
    /// Removing a case from a cycle would discard results already recorded.
    #[error("the execution already has results; confirm with force=true to remove it with them")]
    ExecutionHasResults,
    /// An upload whose content is not one of the accepted kinds.
    #[error(
        "this kind of file is not accepted; upload an image (PNG, JPEG, GIF, WebP), a PDF, a video (MP4, WebM), a ZIP, JSON or plain text"
    )]
    UnsupportedMediaType,
    #[error("request validation failed")]
    Validation(Vec<FieldError>),
    #[error("{0}")]
    PayloadTooLarge(String),
    #[error("{0}")]
    BadRequest(String),
    /// A failure with its own status and code, such as the integrations'
    /// `jira_unauthorized` or `confluence_conflict`. See
    /// [`crate::integrations::errors`].
    #[error("{message}")]
    Coded {
        status: StatusCode,
        code: &'static str,
        message: String,
        fields: Vec<FieldError>,
    },
    /// The agents service is not configured or cannot be reached.
    #[error("{0}")]
    AgentsUnavailable(String),
    /// The workspace already has as many agent runs in progress as allowed.
    #[error("{0}")]
    TooManyRuns(String),
    #[error("internal server error")]
    Internal(#[from] anyhow::Error),
}

pub type ApiResult<T> = Result<T, ApiError>;

/// Error envelope returned by every endpoint.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorDetail {
    /// Stable machine-readable code, safe to branch on.
    #[schema(example = "validation_failed")]
    pub code: &'static str,
    /// Human-readable explanation, in English.
    pub message: String,
    /// Per-field problems, present only for `validation_failed`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct FieldError {
    #[schema(example = "email")]
    pub field: String,
    #[schema(example = "must be a valid email address")]
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl ApiError {
    /// Shorthand for a validation failure on a single field.
    pub fn invalid_field(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Validation(vec![FieldError::new(field, message)])
    }

    const fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized | Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_)
            | Self::LastOwner
            | Self::VersionConflict(_)
            | Self::FolderNotEmpty
            | Self::ProjectArchived
            | Self::ExecutionHasResults => StatusCode::CONFLICT,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::PayloadTooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Coded { status, .. } => *status,
            Self::AgentsUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::TooManyRuns(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    const fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::InvalidCredentials => "invalid_credentials",
            Self::Forbidden => "forbidden",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::LastOwner => "last_owner",
            Self::VersionConflict(_) => "version_conflict",
            Self::FolderNotEmpty => "folder_not_empty",
            Self::ProjectArchived => "project_archived",
            Self::ExecutionHasResults => "execution_has_results",
            Self::UnsupportedMediaType => "unsupported_media_type",
            Self::PayloadTooLarge(_) => "payload_too_large",
            Self::Validation(_) => "validation_failed",
            Self::BadRequest(_) => "bad_request",
            Self::Coded { code, .. } => code,
            Self::AgentsUnavailable(_) => "agents_unavailable",
            Self::TooManyRuns(_) => "too_many_runs",
            Self::Internal(_) => "internal_error",
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // The cause of an internal error goes to the logs, never to the client.
        if let Self::Internal(cause) = &self {
            tracing::error!(error = ?cause, "request failed with an internal error");
        }

        let status = self.status();
        let code = self.code();
        let message = self.to_string();
        let fields = match self {
            Self::Validation(fields) | Self::Coded { fields, .. } => fields,
            _ => Vec::new(),
        };

        let body = ErrorBody {
            error: ErrorDetail {
                code,
                message,
                fields,
            },
        };
        (status, Json(body)).into_response()
    }
}

impl From<MembershipRuleError> for ApiError {
    fn from(error: MembershipRuleError) -> Self {
        match error {
            MembershipRuleError::Forbidden => Self::Forbidden,
            MembershipRuleError::LastOwner => Self::LastOwner,
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(error.into())
    }
}

/// True when `error` is a violation of the named unique constraint. Lets a
/// repository turn a race on insert into a clean `409 Conflict`.
#[must_use]
pub fn is_unique_violation(error: &sqlx::Error, constraint: &str) -> bool {
    error
        .as_database_error()
        .is_some_and(|db| db.is_unique_violation() && db.constraint() == Some(constraint))
}
