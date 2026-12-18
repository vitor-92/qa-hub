import { describe, expect, it } from "vitest";

import { normalizeProjectKey, validateNewProject, validateProjectKey, validateProjectName } from "./validation";

describe("validateProjectKey", () => {
  it.each(["CHK", "API2", "AB", "ABCDEFGHIJ", " web ", "mob"])("accepts %j", (key) => {
    expect(validateProjectKey(key)).toBeUndefined();
  });

  it("requires a key", () => {
    expect(validateProjectKey("   ")).toBe("keyRequired");
  });

  it("rejects one character under and one over the length limits", () => {
    expect(validateProjectKey("A")).toBe("keyLength");
    expect(validateProjectKey("ABCDEFGHIJK")).toBe("keyLength");
  });

  it("rejects a key that starts with a digit", () => {
    expect(validateProjectKey("2FA")).toBe("keyStart");
  });

  it.each(["QA-1", "QA 1", "AÇÃO", "WEB_2"])("rejects the characters in %j", (key) => {
    expect(validateProjectKey(key)).toBe("keyCharacters");
  });
});

describe("normalizeProjectKey", () => {
  it("trims and uppercases, like the API", () => {
    expect(normalizeProjectKey("  chk ")).toBe("CHK");
  });
});

describe("validateProjectName", () => {
  it("counts the name without surrounding spaces", () => {
    expect(validateProjectName(" x ")).toBe("nameLength");
    expect(validateProjectName("QA")).toBeUndefined();
    expect(validateProjectName("x".repeat(81))).toBe("nameLength");
  });
});

describe("validateNewProject", () => {
  it("returns no errors for a valid project", () => {
    expect(validateNewProject({ key: "CHK", name: "Checkout", description: "" })).toEqual({});
  });

  it("reports every invalid field at once", () => {
    expect(validateNewProject({ key: "1", name: "", description: "x".repeat(2001) })).toEqual({
      key: "keyLength",
      name: "nameLength",
      description: "descriptionTooLong",
    });
  });
});
