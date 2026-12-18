import { describe, expect, it } from "vitest";

import { casePath, projectKeyOf } from "./case-key";

describe("projectKeyOf", () => {
  it.each([
    ["CHK-T12", "CHK"],
    ["api2-t1", "API2"],
    [" MOB-T305 ", "MOB"],
  ])("reads the project key of %s", (key, expected) => {
    expect(projectKeyOf(key)).toBe(expected);
  });

  it.each(["CHK-12", "CHK-T0", "CHK-T", "-T1", "2CHK-T1", "CHK-T1x", "0b6f6c2e-8f0e-4a43"])("rejects %s", (key) => {
    expect(projectKeyOf(key)).toBeNull();
  });
});

describe("casePath", () => {
  it("links to the case page", () => {
    expect(casePath("CHK-T12")).toBe("/tests/cases/CHK-T12");
  });
});
