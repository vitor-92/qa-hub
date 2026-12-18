//! Request and response shapes shared by more than one route module.

use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::CurrentUser,
    db::{
        projects::ProjectRow, users::UserRow, workspaces::MembershipRow, workspaces::WorkspaceRow,
    },
    domain::Role,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct User {
    pub id: Uuid,
    #[schema(example = "ana@example.com")]
    pub email: String,
    #[schema(example = "Ana Souza")]
    pub name: String,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            name: row.name,
        }
    }
}

impl From<CurrentUser> for User {
    fn from(user: CurrentUser) -> Self {
        Self {
            id: user.id,
            email: user.email,
            name: user.name,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Workspace {
    pub id: Uuid,
    #[schema(example = "Payments Squad")]
    pub name: String,
    #[schema(example = "payments-squad")]
    pub slug: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl From<WorkspaceRow> for Workspace {
    fn from(row: WorkspaceRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            slug: row.slug,
            created_at: row.created_at,
        }
    }
}

/// A workspace the caller belongs to, with their role in it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Membership {
    pub workspace: Workspace,
    pub role: Role,
}

impl From<MembershipRow> for Membership {
    fn from(row: MembershipRow) -> Self {
        Self {
            workspace: Workspace {
                id: row.id,
                name: row.name,
                slug: row.slug,
                created_at: row.created_at,
            },
            role: row.role,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Project {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Short prefix for the project's test case ids, such as `WEB` in `WEB-T42`.
    #[schema(example = "WEB")]
    pub key: String,
    #[schema(example = "Web Checkout")]
    pub name: String,
    pub description: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the project was archived; `null` while it is active.
    #[serde(with = "time::serde::rfc3339::option")]
    pub archived_at: Option<OffsetDateTime>,
}

impl From<ProjectRow> for Project {
    fn from(row: ProjectRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            key: row.key,
            name: row.name,
            description: row.description,
            created_at: row.created_at,
            archived_at: row.archived_at,
        }
    }
}
