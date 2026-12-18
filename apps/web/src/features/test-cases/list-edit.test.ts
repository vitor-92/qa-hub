import { describe, expect, it } from "vitest";

import { insertItem, moveItem, removeItem, updateItem } from "./list-edit";

const steps: readonly string[] = ["open cart", "pay with Pix", "see confirmation"];

describe("moveItem", () => {
  it("moves a step up", () => {
    expect(moveItem(steps, 1, -1)).toEqual(["pay with Pix", "open cart", "see confirmation"]);
  });

  it("moves a step down", () => {
    expect(moveItem(steps, 0, 1)).toEqual(["pay with Pix", "open cart", "see confirmation"]);
  });

  it("moves by more than one place", () => {
    expect(moveItem(steps, 2, -2)).toEqual(["see confirmation", "open cart", "pay with Pix"]);
  });

  it.each([
    ["the first step up", 0, -1],
    ["the last step down", 2, 1],
    ["an index past the end", 5, -1],
    ["a negative index", -1, 1],
  ])("leaves the list alone when moving %s", (_label, index, offset) => {
    expect(moveItem(steps, index, offset)).toEqual([...steps]);
  });

  it("does not change its input", () => {
    const input = [...steps];
    const moved = moveItem(input, 0, 1);
    expect(input).toEqual([...steps]);
    expect(moved).not.toBe(input);
  });
});

describe("insertItem", () => {
  it("inserts below a step", () => {
    expect(insertItem(steps, 1, "apply coupon")).toEqual([
      "open cart",
      "apply coupon",
      "pay with Pix",
      "see confirmation",
    ]);
  });

  it("clamps the index", () => {
    expect(insertItem(steps, 99, "end").at(-1)).toBe("end");
    expect(insertItem(steps, -3, "start")[0]).toBe("start");
  });
});

describe("removeItem and updateItem", () => {
  it("removes one step", () => {
    expect(removeItem(steps, 1)).toEqual(["open cart", "see confirmation"]);
  });

  it("updates one step", () => {
    expect(updateItem(steps, 2, (step) => step.toUpperCase())).toEqual([
      "open cart",
      "pay with Pix",
      "SEE CONFIRMATION",
    ]);
  });
});
