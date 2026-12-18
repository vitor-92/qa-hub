import { mkdirSync, mkdtempSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { checkToolPath, isInside } from "./workspace-guard.ts";

const workspace = mkdtempSync(path.join(tmpdir(), "qa-hub-guard-"));
mkdirSync(path.join(workspace, "src"));
writeFileSync(path.join(workspace, "src", "app.ts"), "export {};");

describe("isInside", () => {
  it("accepts relative and absolute paths inside the workspace", () => {
    expect(isInside(workspace, "src/app.ts")).toBe(true);
    expect(isInside(workspace, path.join(workspace, "src", "app.ts"))).toBe(true);
    expect(isInside(workspace, ".")).toBe(true);
    expect(isInside(workspace, "src/not-created-yet.ts")).toBe(true);
  });

  it("rejects traversal and paths elsewhere on the machine", () => {
    expect(isInside(workspace, "../outside.txt")).toBe(false);
    expect(isInside(workspace, "src/../../outside.txt")).toBe(false);
    expect(isInside(workspace, path.join(tmpdir(), "other"))).toBe(false);
  });

  it("rejects a sibling directory that shares the workspace name as a prefix", () => {
    expect(isInside(workspace, `${workspace}-evil/secret`)).toBe(false);
  });

  it("rejects a symlink inside the workspace that points outside", (context) => {
    const outside = mkdtempSync(path.join(tmpdir(), "qa-hub-outside-"));
    const link = path.join(workspace, "escape");
    try {
      symlinkSync(outside, link, "junction");
    } catch {
      context.skip(); // Creating links can require extra rights on Windows.
    }
    expect(isInside(workspace, "escape/secret.txt")).toBe(false);
  });
});

describe("checkToolPath", () => {
  it("lets Grep and Glob default to the workspace", () => {
    expect(checkToolPath("Grep", { pattern: "TODO" }, workspace)).toEqual({ allowed: true });
    expect(checkToolPath("Glob", { pattern: "**/*.ts" }, workspace)).toEqual({ allowed: true });
  });

  it("denies reading a file outside the workspace and says why", () => {
    const decision = checkToolPath("Read", { file_path: "/etc/passwd" }, workspace);
    expect(decision.allowed).toBe(false);
    if (!decision.allowed) {
      expect(decision.reason).toContain("outside");
    }
  });

  it("ignores tools that do not take a path", () => {
    expect(checkToolPath("Agent", { prompt: "anything" }, workspace)).toEqual({ allowed: true });
  });

  it("denies malformed input instead of letting it through", () => {
    expect(checkToolPath("Read", null, workspace).allowed).toBe(false);
    expect(checkToolPath("Read", { file_path: 42 }, workspace).allowed).toBe(false);
  });
});
