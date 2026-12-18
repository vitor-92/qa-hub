import { describe, expect, it } from "vitest";

import { executionQuery, NO_FILTERS, parseExecutionFilters, projectKeyOfCycle } from "./execution-filters";

describe("projectKeyOfCycle", () => {
  it("reads the project from a cycle key, in any case", () => {
    expect(projectKeyOfCycle("CHK-C3")).toBe("CHK");
    expect(projectKeyOfCycle("mob2-c10")).toBe("MOB2");
  });

  it("rejects case keys and junk", () => {
    expect(projectKeyOfCycle("CHK-T3")).toBeNull();
    expect(projectKeyOfCycle("CHK-C0")).toBeNull();
    expect(projectKeyOfCycle("")).toBeNull();
  });
});

describe("execution filters", () => {
  it("round-trips through the query string", () => {
    const filters = { status: "failed" as const, assignee: "unassigned", q: "pix" };
    const parsed = parseExecutionFilters(Object.fromEntries(new URLSearchParams(executionQuery(filters))));
    expect(parsed).toEqual(filters);
  });

  it("drops unknown statuses and empty values", () => {
    expect(parseExecutionFilters({ status: "exploded", assignee: " ", q: "" })).toEqual(NO_FILTERS);
    expect(executionQuery(NO_FILTERS)).toBe("");
  });
});
