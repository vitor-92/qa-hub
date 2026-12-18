import { describe, expect, it } from "vitest";

import { resolveAuthRedirect, safeNextPath } from "./route-guard";

describe("resolveAuthRedirect", () => {
  it("lets a signed-in visitor reach app pages", () => {
    expect(resolveAuthRedirect({ pathname: "/tests/cases", search: "", hasSession: true })).toBeNull();
  });

  it("lets a signed-out visitor reach the auth pages", () => {
    expect(resolveAuthRedirect({ pathname: "/login", search: "", hasSession: false })).toBeNull();
    expect(resolveAuthRedirect({ pathname: "/register", search: "", hasSession: false })).toBeNull();
  });

  it("sends a signed-out visitor to sign in and remembers where they were going", () => {
    expect(resolveAuthRedirect({ pathname: "/tests/cases", search: "?folder=7", hasSession: false })).toBe(
      "/login?next=%2Ftests%2Fcases%3Ffolder%3D7",
    );
  });

  it("does not add a `next` parameter for the home page", () => {
    expect(resolveAuthRedirect({ pathname: "/", search: "", hasSession: false })).toBe("/login");
  });

  it("sends a signed-in visitor away from the auth pages", () => {
    expect(resolveAuthRedirect({ pathname: "/login", search: "", hasSession: true })).toBe("/");
    expect(resolveAuthRedirect({ pathname: "/register", search: "", hasSession: true })).toBe("/");
  });
});

describe("safeNextPath", () => {
  it("keeps same-origin paths, including their query string", () => {
    expect(safeNextPath("/tests/cases?folder=7")).toBe("/tests/cases?folder=7");
  });

  it.each([
    ["a missing value", null],
    ["an empty value", ""],
    ["an absolute URL", "https://evil.example/phish"],
    ["a protocol-relative URL", "//evil.example"],
    ["a backslash trick", "/\\evil.example"],
    ["a relative path", "tests/cases"],
    ["an auth page, which would loop", "/login?next=/"],
  ])("falls back to the home page for %s", (_label, next) => {
    expect(safeNextPath(next)).toBe("/");
  });
});
