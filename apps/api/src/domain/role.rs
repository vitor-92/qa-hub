use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A member's role inside one workspace, from most to least privileged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "workspace_role", rename_all = "lowercase")]
pub enum Role {
    Owner,
    Admin,
    Lead,
    Tester,
    Viewer,
}

/// What a request is trying to do. Handlers ask for a permission, never for a
/// role, so the role matrix lives in exactly one place: [`Role::allows`].
///
/// Serialized in `snake_case` so clients can show or hide actions from the
/// permission list returned with a workspace, without knowing the matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Read anything in the workspace.
    Read,
    /// Record results while running a test cycle.
    ExecuteTests,
    /// Create and edit test cases and documentation.
    WriteTests,
    /// Plan test cycles: create, edit and archive them, choose their cases,
    /// assign executions and move them to newer case versions.
    ManageCycles,
    /// Start AI agent runs, which spend the workspace's model budget.
    RunAgents,
    /// Create, edit and archive projects.
    ManageProjects,
    /// Connect or disconnect Jira, Confluence, GitHub and AI providers.
    ManageIntegrations,
    /// Add and remove members and change their roles.
    ManageMembers,
    /// Rename or delete the workspace and transfer ownership.
    ManageWorkspace,
}

impl Permission {
    pub const ALL: [Self; 9] = [
        Self::Read,
        Self::ExecuteTests,
        Self::WriteTests,
        Self::ManageCycles,
        Self::RunAgents,
        Self::ManageProjects,
        Self::ManageIntegrations,
        Self::ManageMembers,
        Self::ManageWorkspace,
    ];
}

impl Role {
    pub const ALL: [Self; 5] = [
        Self::Owner,
        Self::Admin,
        Self::Lead,
        Self::Tester,
        Self::Viewer,
    ];

    /// The authorization matrix. Both matches are exhaustive on purpose: adding
    /// a role or a permission fails to compile until it is given a rule here.
    #[must_use]
    pub const fn allows(self, permission: Permission) -> bool {
        match self {
            Self::Owner => true,
            Self::Admin => !matches!(permission, Permission::ManageWorkspace),
            Self::Lead => match permission {
                Permission::Read
                | Permission::ExecuteTests
                | Permission::WriteTests
                | Permission::ManageCycles
                | Permission::RunAgents
                | Permission::ManageProjects => true,
                Permission::ManageIntegrations
                | Permission::ManageMembers
                | Permission::ManageWorkspace => false,
            },
            Self::Tester => match permission {
                Permission::Read
                | Permission::ExecuteTests
                | Permission::WriteTests
                | Permission::RunAgents => true,
                Permission::ManageCycles
                | Permission::ManageProjects
                | Permission::ManageIntegrations
                | Permission::ManageMembers
                | Permission::ManageWorkspace => false,
            },
            Self::Viewer => matches!(permission, Permission::Read),
        }
    }

    /// Whether a member with this role may give `target` to someone else.
    /// Nobody can hand out a role above their own, and only owners make owners.
    #[must_use]
    pub const fn can_grant(self, target: Self) -> bool {
        match self {
            Self::Owner => true,
            Self::Admin => !matches!(target, Self::Owner),
            Self::Lead | Self::Tester | Self::Viewer => false,
        }
    }

    /// Every permission this role has, in declaration order.
    #[must_use]
    pub fn permissions(self) -> Vec<Permission> {
        Permission::ALL
            .into_iter()
            .filter(|permission| self.allows(*permission))
            .collect()
    }

    /// Every role this role may hand out, from most to least privileged.
    /// Empty for roles that cannot manage members at all.
    #[must_use]
    pub fn grantable_roles(self) -> Vec<Self> {
        if !self.allows(Permission::ManageMembers) {
            return Vec::new();
        }
        Self::ALL
            .into_iter()
            .filter(|target| self.can_grant(*target))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_PERMISSIONS: [Permission; 9] = Permission::ALL;

    #[test]
    fn every_role_can_read() {
        for role in Role::ALL {
            assert!(
                role.allows(Permission::Read),
                "{role:?} must be able to read"
            );
        }
    }

    #[test]
    fn owner_has_every_permission() {
        for permission in ALL_PERMISSIONS {
            assert!(Role::Owner.allows(permission));
        }
    }

    #[test]
    fn viewer_is_read_only() {
        for permission in ALL_PERMISSIONS {
            assert_eq!(
                Role::Viewer.allows(permission),
                permission == Permission::Read,
                "unexpected rule for {permission:?}"
            );
        }
    }

    #[test]
    fn only_owner_manages_the_workspace() {
        for role in Role::ALL {
            assert_eq!(
                role.allows(Permission::ManageWorkspace),
                role == Role::Owner
            );
        }
    }

    /// Roles are ordered: each one can do everything the role below it can.
    #[test]
    fn privileges_never_grow_going_down_the_ladder() {
        for pair in Role::ALL.windows(2) {
            let (higher, lower) = (pair[0], pair[1]);
            for permission in ALL_PERMISSIONS {
                if lower.allows(permission) {
                    assert!(
                        higher.allows(permission),
                        "{higher:?} lacks {permission:?} that {lower:?} has"
                    );
                }
            }
        }
    }

    #[test]
    fn tester_writes_tests_but_does_not_manage_projects() {
        assert!(Role::Tester.allows(Permission::WriteTests));
        assert!(Role::Tester.allows(Permission::ExecuteTests));
        assert!(!Role::Tester.allows(Permission::ManageProjects));
    }

    /// Testers record results; planning a cycle is for leads and above.
    #[test]
    fn tester_executes_but_does_not_plan_cycles() {
        assert!(Role::Tester.allows(Permission::ExecuteTests));
        assert!(!Role::Tester.allows(Permission::ManageCycles));
        assert!(Role::Lead.allows(Permission::ManageCycles));
        assert!(!Role::Viewer.allows(Permission::ExecuteTests));
    }

    #[test]
    fn admin_cannot_create_owners() {
        assert!(Role::Admin.can_grant(Role::Admin));
        assert!(!Role::Admin.can_grant(Role::Owner));
        assert!(Role::Owner.can_grant(Role::Owner));
        assert!(!Role::Lead.can_grant(Role::Viewer));
    }

    #[test]
    fn permissions_list_matches_the_matrix() {
        for role in Role::ALL {
            for permission in ALL_PERMISSIONS {
                assert_eq!(
                    role.permissions().contains(&permission),
                    role.allows(permission)
                );
            }
        }
        assert_eq!(Role::Viewer.permissions(), [Permission::Read]);
    }

    #[test]
    fn only_member_managers_have_grantable_roles() {
        assert_eq!(Role::Owner.grantable_roles(), Role::ALL);
        assert_eq!(
            Role::Admin.grantable_roles(),
            [Role::Admin, Role::Lead, Role::Tester, Role::Viewer]
        );
        for role in [Role::Lead, Role::Tester, Role::Viewer] {
            assert!(role.grantable_roles().is_empty(), "{role:?}");
        }
    }

    #[test]
    fn permissions_serialize_in_snake_case() {
        assert_eq!(
            serde_json::to_value(Permission::ManageMembers).ok(),
            Some(serde_json::json!("manage_members"))
        );
    }
}
