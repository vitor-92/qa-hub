import { describe, expect, it } from "vitest";

import type { Project } from "@/lib/api";

import { pickActiveProject } from "./active";

function project(id: string, archived = false): Project {
  return {
    id,
    key: id.toUpperCase(),
    name: `Project ${id}`,
    description: "",
    workspace_id: "w1",
    created_at: "2026-01-01T00:00:00Z",
    archived_at: archived ? "2026-02-01T00:00:00Z" : null,
  };
}

describe("pickActiveProject", () => {
  const projects = [project("old", true), project("chk"), project("mob")];

  it("uses the project remembered in the cookie", () => {
    expect(pickActiveProject(projects, "mob")?.id).toBe("mob");
  });

  it.each([
    ["no cookie", undefined],
    ["a project of another workspace", "elsewhere"],
    ["an archived project", "old"],
  ])("falls back to the first active project for %s", (_label, cookie) => {
    expect(pickActiveProject(projects, cookie)?.id).toBe("chk");
  });

  it("returns null when every project is archived", () => {
    expect(pickActiveProject([project("old", true)], "old")).toBeNull();
  });
});
