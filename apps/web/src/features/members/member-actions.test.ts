import { describe, expect, it } from "vitest";

import type { Permission, Role } from "@/lib/api";

import { addableRoles, defaultNewMemberRole, memberActions, type Viewer } from "./member-actions";

const MANAGE: Permission[] = ["read", "manage_members"];

const owner: Viewer = {
  userId: "me",
  permissions: MANAGE,
  grantableRoles: ["owner", "admin", "lead", "tester", "viewer"],
};
const admin: Viewer = { userId: "me", permissions: MANAGE, grantableRoles: ["admin", "lead", "tester", "viewer"] };
const lead: Viewer = { userId: "me", permissions: ["read", "manage_projects"], grantableRoles: [] };

function member(role: Role, userId = "someone") {
  return { user_id: userId, role };
}

describe("memberActions", () => {
  it("lets an owner give any role to anyone, owners included", () => {
    for (const role of ["owner", "admin", "viewer"] as const) {
      const actions = memberActions(owner, member(role));
      expect(actions.canChangeRole).toBe(true);
      expect(actions.roleOptions).toEqual(["owner", "admin", "lead", "tester", "viewer"]);
      expect(actions.canRemove).toBe(true);
    }
  });

  it("lets an admin manage non-owners with the roles they may grant", () => {
    const actions = memberActions(admin, member("tester"));
    expect(actions.roleOptions).toEqual(["admin", "lead", "tester", "viewer"]);
    expect(actions.canChangeRole).toBe(true);
    expect(actions.canRemove).toBe(true);
  });

  it("offers an admin nothing on an owner's row", () => {
    expect(memberActions(admin, member("owner"))).toEqual({
      isSelf: false,
      canChangeRole: false,
      roleOptions: [],
      canRemove: false,
    });
  });

  it("offers no management to roles without manage_members", () => {
    const actions = memberActions(lead, member("viewer"));
    expect(actions.canChangeRole).toBe(false);
    expect(actions.canRemove).toBe(false);
  });

  it("always lets people leave, even without manage_members", () => {
    const actions = memberActions(lead, member("lead", "me"));
    expect(actions).toMatchObject({ isSelf: true, canRemove: true, canChangeRole: false });
  });

  it("still offers an owner their own role picker, so the API can explain the last-owner rule", () => {
    const actions = memberActions(owner, member("owner", "me"));
    expect(actions).toMatchObject({ isSelf: true, canChangeRole: true, canRemove: true });
  });
});

describe("addableRoles", () => {
  it("lists grantable roles in ladder order", () => {
    expect(addableRoles({ ...admin, grantableRoles: ["viewer", "admin", "tester", "lead"] })).toEqual([
      "admin",
      "lead",
      "tester",
      "viewer",
    ]);
  });

  it("is empty without manage_members", () => {
    expect(addableRoles({ ...lead, grantableRoles: ["viewer"] })).toEqual([]);
  });
});

describe("defaultNewMemberRole", () => {
  it("prefers tester and otherwise the least privileged role on offer", () => {
    expect(defaultNewMemberRole(["admin", "lead", "tester", "viewer"])).toBe("tester");
    expect(defaultNewMemberRole(["admin", "lead"])).toBe("lead");
    expect(defaultNewMemberRole([])).toBeUndefined();
  });
});
