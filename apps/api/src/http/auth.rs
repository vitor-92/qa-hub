use axum::{Json, extract::State, http::StatusCode};
use axum_extra::{
    TypedHeader,
    extract::{
        CookieJar,
        cookie::{Cookie, SameSite},
    },
    headers::UserAgent,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use super::{
    dto::{Membership, User},
    tags,
    validation::{ValidatedJson, trimmed},
};
use crate::{
    auth::{CurrentUser, SESSION_COOKIE, password, session},
    db,
    domain::{Role, slug::slugify},
    error::{ApiError, ApiResult, ErrorBody, is_unique_violation},
    state::AppState,
};

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct RegisterRequest {
    #[validate(email(message = "must be a valid email address"))]
    #[schema(example = "ana@example.com")]
    #[serde(deserialize_with = "trimmed")]
    pub email: String,
    #[validate(length(min = 1, max = 120, message = "must have between 1 and 120 characters"))]
    #[schema(example = "Ana Souza")]
    #[serde(deserialize_with = "trimmed")]
    pub name: String,
    #[validate(length(
        min = password::MIN_LENGTH,
        max = password::MAX_LENGTH,
        message = "must have between 10 and 128 characters"
    ))]
    #[schema(example = "a long passphrase")]
    pub password: String,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct LoginRequest {
    #[validate(email(message = "must be a valid email address"))]
    #[schema(example = "ana@example.com")]
    #[serde(deserialize_with = "trimmed")]
    pub email: String,
    #[validate(length(min = 1, max = password::MAX_LENGTH, message = "is required"))]
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthResponse {
    pub user: User,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MeResponse {
    pub user: User,
    pub memberships: Vec<Membership>,
}

/// Create an account.
///
/// Also creates a personal workspace owned by the new user and signs them in.
#[utoipa::path(
    post,
    path = "/v1/auth/register",
    tag = tags::AUTH,
    request_body = RegisterRequest,
    responses(
        (status = 201, description = "Account created; session cookie set", body = AuthResponse),
        (status = 409, description = "Email already registered", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn register(
    State(state): State<AppState>,
    user_agent: Option<TypedHeader<UserAgent>>,
    jar: CookieJar,
    ValidatedJson(body): ValidatedJson<RegisterRequest>,
) -> ApiResult<(StatusCode, CookieJar, Json<AuthResponse>)> {
    let email = normalize_email(&body.email);
    let name = body.name;
    let password_hash = password::hash(body.password).await?;

    let mut tx = state.db.begin().await?;

    let user = db::users::insert(&mut *tx, &email, &name, &password_hash)
        .await
        .map_err(|e| {
            if is_unique_violation(&e, db::users::EMAIL_UNIQUE) {
                ApiError::Conflict("an account with this email already exists".into())
            } else {
                e.into()
            }
        })?;

    let workspace_name = format!("{name}'s workspace");
    let slug = personal_workspace_slug(&name, user.id);
    let workspace = db::workspaces::insert(&mut *tx, &workspace_name, &slug).await?;
    db::workspaces::upsert_member(&mut *tx, workspace.id, user.id, Role::Owner).await?;

    let jar = start_session(&mut tx, &state, jar, user.id, user_agent).await?;
    tx.commit().await?;

    tracing::info!(user_id = %user.id, "account registered");
    Ok((
        StatusCode::CREATED,
        jar,
        Json(AuthResponse { user: user.into() }),
    ))
}

/// Sign in with email and password.
#[utoipa::path(
    post,
    path = "/v1/auth/login",
    tag = tags::AUTH,
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in; session cookie set", body = AuthResponse),
        (status = 401, description = "Wrong email or password", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    user_agent: Option<TypedHeader<UserAgent>>,
    jar: CookieJar,
    ValidatedJson(body): ValidatedJson<LoginRequest>,
) -> ApiResult<(CookieJar, Json<AuthResponse>)> {
    let email = normalize_email(&body.email);

    let Some(user) = db::users::find_by_email(&state.db, &email).await? else {
        // Spend the same time as a real check so timing does not reveal
        // whether the account exists.
        password::verify_dummy(body.password).await;
        return Err(ApiError::InvalidCredentials);
    };

    if !password::verify(body.password, user.password_hash.clone()).await? {
        return Err(ApiError::InvalidCredentials);
    }

    let mut tx = state.db.begin().await?;
    let jar = start_session(&mut tx, &state, jar, user.id, user_agent).await?;
    tx.commit().await?;

    Ok((jar, Json(AuthResponse { user: user.into() })))
}

/// Sign out and revoke the current session.
#[utoipa::path(
    post,
    path = "/v1/auth/logout",
    tag = tags::AUTH,
    security(("session" = [])),
    responses(
        (status = 204, description = "Session revoked; cookie cleared"),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    user: CurrentUser,
    jar: CookieJar,
) -> ApiResult<(StatusCode, CookieJar)> {
    db::sessions::delete(&state.db, user.session_id).await?;
    let jar = jar.remove(Cookie::build(SESSION_COOKIE).path("/"));
    Ok((StatusCode::NO_CONTENT, jar))
}

/// The signed-in user and the workspaces they belong to.
#[utoipa::path(
    get,
    path = "/v1/me",
    tag = tags::AUTH,
    security(("session" = [])),
    responses(
        (status = 200, description = "Current user", body = MeResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub async fn me(State(state): State<AppState>, user: CurrentUser) -> ApiResult<Json<MeResponse>> {
    let memberships = db::workspaces::list_for_user(&state.db, user.id)
        .await?
        .into_iter()
        .map(Membership::from)
        .collect();

    Ok(Json(MeResponse {
        user: user.into(),
        memberships,
    }))
}

/// Inserts a session row and returns the jar with the session cookie set.
async fn start_session(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    state: &AppState,
    jar: CookieJar,
    user_id: Uuid,
    user_agent: Option<TypedHeader<UserAgent>>,
) -> ApiResult<CookieJar> {
    let token = session::generate();
    let ttl = time::Duration::try_from(state.config.session_ttl)
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("invalid session TTL: {e}")))?;
    let user_agent = user_agent.map(|TypedHeader(agent)| agent.to_string());

    db::sessions::insert(
        &mut **tx,
        user_id,
        &token.hash,
        user_agent.as_deref(),
        OffsetDateTime::now_utc() + ttl,
    )
    .await?;

    // httpOnly keeps the token away from page scripts. SameSite=Lax, together
    // with the API only accepting JSON bodies, covers cross-site request forgery.
    let cookie = Cookie::build((SESSION_COOKIE, token.plaintext))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(state.config.cookie_secure)
        .max_age(ttl);

    Ok(jar.add(cookie))
}

/// Emails are compared case-insensitively, so they are stored in lowercase.
fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Personal workspaces get the user's id as a suffix, so two people with the
/// same name never collide on the unique slug.
fn personal_workspace_slug(name: &str, user_id: Uuid) -> String {
    let base = slugify(name).unwrap_or_else(|| "workspace".to_owned());
    let suffix = &user_id.simple().to_string()[24..];
    format!("{base}-{suffix}")
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::{normalize_email, personal_workspace_slug};

    #[test]
    fn emails_are_trimmed_and_lowercased() {
        assert_eq!(normalize_email("  Ana@Example.COM "), "ana@example.com");
    }

    #[test]
    fn personal_slug_ends_with_part_of_the_user_id() {
        let id = Uuid::now_v7();
        let slug = personal_workspace_slug("Ana Souza", id);
        assert!(slug.starts_with("ana-souza-"));
        assert!(
            id.simple()
                .to_string()
                .ends_with(&slug["ana-souza-".len()..])
        );
    }

    #[test]
    fn personal_slug_falls_back_when_the_name_has_no_letters() {
        assert!(personal_workspace_slug("???", Uuid::now_v7()).starts_with("workspace-"));
    }
}
