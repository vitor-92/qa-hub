import { describe, expect, it } from "vitest";

import type { CaseContent } from "@/lib/api";

import { diffLinks, diffSteps, diffVersions, fullContent } from "./diff";

const step = (action: string, expected = "") => ({ action, test_data: "", expected_result: expected });

describe("diffSteps", () => {
  it("marks identical lists as unchanged", () => {
    const steps = [step("a"), step("b")];
    expect(diffSteps(steps, steps).map((diff) => diff.kind)).toEqual(["same", "same"]);
  });

  it("finds an inserted step", () => {
    const diffs = diffSteps([step("a"), step("c")], [step("a"), step("b"), step("c")]);
    expect(diffs.map((diff) => [diff.kind, diff.beforeNumber, diff.afterNumber])).toEqual([
      ["same", 1, 1],
      ["added", null, 2],
      ["same", 2, 3],
    ]);
  });

  it("finds a removed step", () => {
    const diffs = diffSteps([step("a"), step("b"), step("c")], [step("a"), step("c")]);
    expect(diffs.map((diff) => diff.kind)).toEqual(["same", "removed", "same"]);
    expect(diffs[1]!.before?.action).toBe("b");
  });

  it("pairs a removed and an added step into an edit", () => {
    const diffs = diffSteps([step("a"), step("b", "old")], [step("a"), step("b", "new")]);
    expect(diffs[1]).toEqual({
      kind: "changed",
      before: step("b", "old"),
      after: step("b", "new"),
      beforeNumber: 2,
      afterNumber: 2,
    });
  });

  it("shows a moved step as removed in one place and added in another", () => {
    const diffs = diffSteps([step("a"), step("b"), step("c")], [step("b"), step("c"), step("a")]);
    expect(diffs.map((diff) => diff.kind)).toEqual(["removed", "same", "same", "added"]);
  });

  it("handles empty lists", () => {
    expect(diffSteps([], [step("a")]).map((diff) => diff.kind)).toEqual(["added"]);
    expect(diffSteps([step("a")], []).map((diff) => diff.kind)).toEqual(["removed"]);
    expect(diffSteps([], [])).toEqual([]);
  });
});

describe("diffLinks", () => {
  it("matches links by kind and reference", () => {
    const diffs = diffLinks(
      [
        { kind: "jira_issue", ref: "CHK-1", title: "" },
        { kind: "url", ref: "https://a.example", title: "Spec" },
      ],
      [
        { kind: "url", ref: "https://a.example", title: "Spec v2" },
        { kind: "jira_issue", ref: "CHK-2", title: "" },
      ],
    );
    expect(diffs.map((diff) => diff.kind)).toEqual(["changed", "added", "removed"]);
  });
});

describe("diffVersions", () => {
  const v1: CaseContent = {
    title: "Pay with Pix",
    priority: "high",
    labels: ["pix"],
    steps: [{ action: "Open the cart" }],
  };

  it("fills in fields older snapshots lack", () => {
    expect(fullContent({ title: "Old" })).toMatchObject({
      objective: "",
      status: "draft",
      labels: [],
      steps: [],
      owner_id: null,
    });
  });

  it("reports no change between equal versions", () => {
    expect(diffVersions(v1, { ...v1 }).changed).toBe(false);
  });

  it("lists every field with what changed", () => {
    const diff = diffVersions(v1, { ...v1, priority: "critical", labels: ["pix", "smoke"] });
    expect(diff.changed).toBe(true);
    expect(diff.fields.filter((field) => field.changed).map((field) => field.field)).toEqual(["priority", "labels"]);
    expect(diff.fields.find((field) => field.field === "priority")).toEqual({
      field: "priority",
      before: "high",
      after: "critical",
      changed: true,
    });
  });

  it("counts a step change as a change", () => {
    expect(diffVersions(v1, { ...v1, steps: [{ action: "Open the cart", expected_result: "1 item" }] }).changed).toBe(
      true,
    );
  });
});
