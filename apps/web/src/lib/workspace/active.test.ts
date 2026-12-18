import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/api";

import { pickActiveMembership } from "./active";

function membership(id: string, role: Membership["role"] = "owner"): Membership {
  return { role, workspace: { id, name: `Workspace ${id}`, slug: id, created_at: "2026-01-01T00:00:00Z" } };
}

describe("pickActiveMembership", () => {
  const memberships = [membership("a"), membership("b", "viewer")];

  it("uses the workspace remembered in the cookie", () => {
    expect(pickActiveMembership(memberships, "b")?.workspace.id).toBe("b");
  });

  it.each([
    ["no cookie", undefined],
    ["an empty cookie", ""],
    ["a workspace the user no longer belongs to", "gone"],
  ])("falls back to the first workspace for %s", (_label, cookie) => {
    expect(pickActiveMembership(memberships, cookie)?.workspace.id).toBe("a");
  });

  it("returns null for a user without workspaces", () => {
    expect(pickActiveMembership([], "a")).toBeNull();
  });
});
