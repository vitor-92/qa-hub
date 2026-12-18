import { describe, expect, it } from "vitest";

import { getInitials } from "./initials";

describe("getInitials", () => {
  it.each([
    ["Vitor Silva", "VS"],
    ["Ana Maria de Souza", "AS"],
    ["Cher", "C"],
    ["  joão   pereira ", "JP"],
    ["Élodie Ørsted", "ÉØ"],
    ["", "?"],
    ["   ", "?"],
  ])("turns %j into %j", (name, expected) => {
    expect(getInitials(name)).toBe(expected);
  });
});
