import { describe, expect, it } from "vitest";

import { niceMax, sparseLabels, ticks } from "./scale";

describe("niceMax", () => {
  it("rounds up to 1, 2 or 5 times a power of ten", () => {
    expect(niceMax(0)).toBe(1);
    expect(niceMax(1)).toBe(1);
    expect(niceMax(3)).toBe(5);
    expect(niceMax(7)).toBe(10);
    expect(niceMax(12)).toBe(20);
    expect(niceMax(48)).toBe(50);
    expect(niceMax(120)).toBe(200);
  });
});

describe("ticks", () => {
  it("spaces whole-number ticks up to the maximum", () => {
    expect(ticks(10)).toEqual([0, 5, 10]);
    expect(ticks(50)).toEqual([0, 20, 40]);
    expect(ticks(20)).toEqual([0, 5, 10, 15, 20]);
    expect(ticks(2)).toEqual([0, 1, 2]);
  });
});

describe("sparseLabels", () => {
  it("always labels the last item and thins out the rest", () => {
    expect([...sparseLabels([1, 2, 3], 6)].sort()).toEqual([0, 1, 2]);
    const thirty = Array.from({ length: 30 }, (_, i) => i);
    const shown = sparseLabels(thirty, 6);
    expect(shown.has(29)).toBe(true);
    expect(shown.size).toBeLessThanOrEqual(6);
  });
});
