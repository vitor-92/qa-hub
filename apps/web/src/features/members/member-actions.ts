import type { Member, Permission, Role } from "@/lib/api";

/** Roles from most to least privileged, the order every role picker uses. */
export const ROLE_ORDER: readonly Role[] = ["owner", "admin", "lead", "tester", "viewer"];

/** The signed-in user, as the API describes them in the active workspace. */
export interface Viewer {
  userId: string;
  permissions: readonly Permission[];
  /** Roles the viewer may give, from `GET /v1/workspaces/{id}`. */
  grantableRoles: readonly Role[];
}

export interface MemberActions {
  isSelf: boolean;
  /** Show a role picker for this member. */
  canChangeRole: boolean;
  /** Roles offered in the picker: the current one plus those the viewer may grant. */
  roleOptions: Role[];
  /** Show "Remove" (or "Leave" for oneself). */
  canRemove: boolean;
}

/**
 * Which actions to offer on a member's row. The role matrix itself stays in
 * the API: this only combines the viewer's permissions and grantable roles
 * that the API returned. Touching an owner requires being able to grant the
 * owner role. The API checks every request again, and refuses the cases that
 * depend on other members (such as demoting the last owner) with an error
 * the page shows.
 */
export function memberActions(viewer: Viewer, member: Pick<Member, "user_id" | "role">): MemberActions {
  const isSelf = member.user_id === viewer.userId;
  const canManage = viewer.permissions.includes("manage_members");
  const canTouch = canManage && (member.role !== "owner" || viewer.grantableRoles.includes("owner"));
  const roleOptions = canTouch
    ? ROLE_ORDER.filter((role) => role === member.role || viewer.grantableRoles.includes(role))
    : [];

  return {
    isSelf,
    canChangeRole: roleOptions.length > 1,
    roleOptions,
    canRemove: isSelf || canTouch,
  };
}

/** Roles offered when adding someone, in ladder order. */
export function addableRoles(viewer: Viewer): Role[] {
  if (!viewer.permissions.includes("manage_members")) {
    return [];
  }
  return ROLE_ORDER.filter((role) => viewer.grantableRoles.includes(role));
}

/** The role preselected when adding someone: the least surprising one on offer. */
export function defaultNewMemberRole(roles: readonly Role[]): Role | undefined {
  return roles.includes("tester") ? "tester" : roles[roles.length - 1];
}
