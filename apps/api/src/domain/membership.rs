//! Rules for changing who belongs to a workspace and with which role.
//!
//! The handlers for adding a member, changing a role and removing a member
//! (or leaving) all go through [`check`], so the rules below hold no matter
//! which endpoint is used.

use super::{Permission, Role};

/// What is about to happen to the target member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipChange {
    /// Give the target this role, adding them if they are not a member yet.
    SetRole(Role),
    /// Take the target out of the workspace.
    Remove,
}

/// Who is acting, relative to the member being changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub role: Role,
    /// The actor is changing their own membership.
    pub is_target: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MembershipRuleError {
    #[error("you do not have permission to perform this action")]
    Forbidden,
    #[error("a workspace must keep at least one owner")]
    LastOwner,
}

/// Decides whether `actor` may apply `change` to a member whose current role
/// is `target_role` (`None` when they are not a member yet). `owner_count` is
/// the number of owners before the change.
///
/// - Any member may leave, which needs no permission.
/// - Everything else needs [`Permission::ManageMembers`].
/// - Nobody grants a role they could not hold themselves ([`Role::can_grant`]).
/// - Only owners change or remove owners.
/// - The last owner can be neither demoted nor removed, not even by themselves.
pub fn check(
    actor: Actor,
    target_role: Option<Role>,
    change: MembershipChange,
    owner_count: i64,
) -> Result<(), MembershipRuleError> {
    let leaving = actor.is_target && change == MembershipChange::Remove;

    if !leaving {
        if !actor.role.allows(Permission::ManageMembers) {
            return Err(MembershipRuleError::Forbidden);
        }
        if target_role == Some(Role::Owner) && actor.role != Role::Owner {
            return Err(MembershipRuleError::Forbidden);
        }
        if let MembershipChange::SetRole(role) = change
            && !actor.role.can_grant(role)
        {
            return Err(MembershipRuleError::Forbidden);
        }
    }

    let loses_an_owner = target_role == Some(Role::Owner)
        && match change {
            MembershipChange::Remove => true,
            MembershipChange::SetRole(role) => role != Role::Owner,
        };
    if loses_an_owner && owner_count <= 1 {
        return Err(MembershipRuleError::LastOwner);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Actor, MembershipChange::*, MembershipRuleError::*, check};
    use crate::domain::Role::{self, *};

    const fn other(role: Role) -> Actor {
        Actor {
            role,
            is_target: false,
        }
    }

    const fn me(role: Role) -> Actor {
        Actor {
            role,
            is_target: true,
        }
    }

    #[test]
    fn owners_and_admins_manage_regular_members() {
        for actor in [Owner, Admin] {
            assert_eq!(check(other(actor), Some(Tester), SetRole(Lead), 1), Ok(()));
            assert_eq!(check(other(actor), Some(Viewer), Remove, 1), Ok(()));
            assert_eq!(check(other(actor), None, SetRole(Viewer), 1), Ok(()));
        }
    }

    #[test]
    fn roles_without_manage_members_are_refused() {
        for actor in [Lead, Tester, Viewer] {
            assert_eq!(
                check(other(actor), Some(Viewer), SetRole(Tester), 1),
                Err(Forbidden)
            );
            assert_eq!(check(other(actor), Some(Viewer), Remove, 1), Err(Forbidden));
            assert_eq!(
                check(me(actor), Some(actor), SetRole(Admin), 1),
                Err(Forbidden)
            );
        }
    }

    #[test]
    fn an_admin_cannot_touch_owners_or_create_them() {
        assert_eq!(
            check(other(Admin), Some(Owner), SetRole(Viewer), 2),
            Err(Forbidden)
        );
        assert_eq!(check(other(Admin), Some(Owner), Remove, 2), Err(Forbidden));
        assert_eq!(
            check(other(Admin), Some(Tester), SetRole(Owner), 1),
            Err(Forbidden)
        );
        assert_eq!(
            check(me(Admin), Some(Admin), SetRole(Owner), 1),
            Err(Forbidden)
        );
    }

    #[test]
    fn the_last_owner_can_be_neither_demoted_nor_removed() {
        assert_eq!(
            check(me(Owner), Some(Owner), SetRole(Admin), 1),
            Err(LastOwner)
        );
        assert_eq!(check(me(Owner), Some(Owner), Remove, 1), Err(LastOwner));
    }

    #[test]
    fn an_owner_can_step_down_once_there_is_another_owner() {
        assert_eq!(check(me(Owner), Some(Owner), SetRole(Admin), 2), Ok(()));
        assert_eq!(check(me(Owner), Some(Owner), Remove, 2), Ok(()));
        assert_eq!(check(other(Owner), Some(Owner), Remove, 2), Ok(()));
    }

    #[test]
    fn keeping_an_owner_an_owner_is_not_a_demotion() {
        assert_eq!(check(me(Owner), Some(Owner), SetRole(Owner), 1), Ok(()));
    }

    #[test]
    fn any_member_may_leave() {
        for role in [Admin, Lead, Tester, Viewer] {
            assert_eq!(check(me(role), Some(role), Remove, 1), Ok(()));
        }
    }

    #[test]
    fn an_admin_may_demote_themselves() {
        assert_eq!(check(me(Admin), Some(Admin), SetRole(Viewer), 1), Ok(()));
    }
}
