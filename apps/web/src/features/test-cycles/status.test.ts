import { describe, expect, it } from "vitest";

import { executionHref, formatDuration, isFinal, segments, shortcutStatus } from "./status";

const empty = { not_run: 0, in_progress: 0, passed: 0, failed: 0, blocked: 0, skipped: 0 };

describe("segments", () => {
  it("is empty for a cycle without executions", () => {
    expect(segments(empty)).toEqual([]);
  });

  it("keeps non-empty statuses in legend order with their share", () => {
    expect(segments({ ...empty, not_run: 1, failed: 1, passed: 2 })).toEqual([
      { status: "passed", count: 2, share: 0.5 },
      { status: "failed", count: 1, share: 0.25 },
      { status: "not_run", count: 1, share: 0.25 },
    ]);
  });
});

describe("shortcutStatus", () => {
  it("maps p, f, b and s, in either case", () => {
    expect(shortcutStatus("p")).toBe("passed");
    expect(shortcutStatus("F")).toBe("failed");
    expect(shortcutStatus("b")).toBe("blocked");
    expect(shortcutStatus("s")).toBe("skipped");
  });

  it("ignores other keys", () => {
    expect(shortcutStatus("x")).toBeNull();
    expect(shortcutStatus("Enter")).toBeNull();
  });
});

describe("formatDuration", () => {
  it("shows minutes and seconds, and hours when there are any", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(75)).toBe("1:15");
    expect(formatDuration(3725)).toBe("1:02:05");
    expect(formatDuration(-3)).toBe("0:00");
  });
});

describe("isFinal", () => {
  it("is true only for results a person records", () => {
    expect(isFinal("passed")).toBe(true);
    expect(isFinal("skipped")).toBe(true);
    expect(isFinal("in_progress")).toBe(false);
    expect(isFinal("not_run")).toBe(false);
  });
});

describe("executionHref", () => {
  it("nests the execution under its cycle", () => {
    expect(executionHref("CHK-C3", "abc")).toBe("/tests/cycles/CHK-C3/executions/abc");
  });
});
