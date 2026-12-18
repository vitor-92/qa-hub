use axum::{extract::FromRequestParts, http::request::Parts};
use axum_extra::extract::CookieJar;
use uuid::Uuid;

use crate::{
    auth::{SESSION_COOKIE, session},
    db,
    domain::{Permission, Role},
    error::{ApiError, ApiResult},
    state::AppState,
};

/// The authenticated caller. Adding this as a handler argument is what makes
/// an endpoint require a valid session.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    /// Id of the session that authenticated this request, used for sign-out.
    pub session_id: Uuid,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(SESSION_COOKIE)
            .map(|cookie| cookie.value().to_owned())
            .ok_or(ApiError::Unauthorized)?;

        db::sessions::find_user_by_token_hash(&state.db, &session::hash(&token))
            .await?
            .ok_or(ApiError::Unauthorized)
    }
}

impl CurrentUser {
    /// Checks that this user may do `permission` in the workspace and returns
    /// their role.
    ///
    /// A non-member gets `404`, not `403`: whether a workspace exists is itself
    /// information that outsiders should not be able to probe.
    pub async fn authorize(
        &self,
        state: &AppState,
        workspace_id: Uuid,
        permission: Permission,
    ) -> ApiResult<Role> {
        let role = db::workspaces::find_role(&state.db, workspace_id, self.id)
            .await?
            .ok_or(ApiError::NotFound("workspace"))?;

        if role.allows(permission) {
            Ok(role)
        } else {
            Err(ApiError::Forbidden)
        }
    }
}
