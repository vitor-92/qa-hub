import { describe, expect, it } from "vitest";

import type { TestCase } from "@/lib/api";

import {
  createKeyFactory,
  draftFromCase,
  draftProblems,
  draftToFields,
  emptyDraft,
  isDirty,
  parseEstimate,
  parseLabels,
  requestIndexes,
} from "./draft";

const testCase: TestCase = {
  id: "c1",
  key: "CHK-T7",
  project_id: "p1",
  title: "Pay with Pix",
  objective: "Check Pix",
  preconditions: "",
  priority: "high",
  status: "ready",
  type: "functional",
  automation: "manual",
  labels: ["pix", "payment"],
  estimated_minutes: 15,
  owner: { id: "u1", name: "Ana" },
  folder_id: null,
  source: "manual",
  steps: [{ action: "Open the cart", test_data: "", expected_result: "Cart shows one item" }],
  links: [{ kind: "jira_issue", ref: "CHK-42", title: "" }],
  version: 3,
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-02T00:00:00Z",
};

describe("parseLabels", () => {
  it("splits on commas, semicolons and spaces and drops repeats", () => {
    expect(parseLabels(" pix, Payment;smoke  PIX ,, ")).toEqual(["pix", "Payment", "smoke"]);
  });
});

describe("parseEstimate", () => {
  it.each([
    ["", null],
    ["  ", null],
    ["15", 15],
    [" 30 ", 30],
  ])("reads %j", (text, expected) => {
    expect(parseEstimate(text)).toBe(expected);
  });

  it.each(["1.5", "-3", "ten"])("rejects %j", (text) => {
    expect(parseEstimate(text)).toBeNaN();
  });
});

describe("drafts", () => {
  it("turn a case back into the same fields", () => {
    const fields = draftToFields(draftFromCase(testCase, createKeyFactory()));
    expect(fields).toEqual({
      title: "Pay with Pix",
      objective: "Check Pix",
      preconditions: "",
      priority: "high",
      status: "ready",
      type: "functional",
      automation: "manual",
      labels: ["pix", "payment"],
      estimated_minutes: 15,
      owner_id: "u1",
      folder_id: null,
      steps: testCase.steps,
      links: testCase.links,
    });
  });

  it("drop empty steps and links and trim text", () => {
    const draft = emptyDraft(createKeyFactory(), "f1");
    draft.title = "  New case ";
    draft.links.push({ key: "l", kind: "url", ref: " ", title: "nothing" });
    expect(draftToFields(draft)).toMatchObject({ title: "New case", steps: [], links: [], folder_id: "f1" });
  });

  it("are dirty only when a save would change something", () => {
    const saved = draftFromCase(testCase, createKeyFactory());
    const sameButSpaced = { ...saved, title: "Pay with Pix  ", labels: "pix payment" };
    expect(isDirty(sameButSpaced, saved)).toBe(false);
    expect(isDirty({ ...saved, priority: "low" }, saved)).toBe(true);
  });
});

describe("draftProblems", () => {
  it("is empty for a valid draft", () => {
    expect(draftProblems(draftFromCase(testCase, createKeyFactory()))).toEqual({});
  });

  it("uses the API's field names", () => {
    const draft = emptyDraft(createKeyFactory());
    draft.estimate = "0";
    draft.steps = [
      { key: "a", action: "", test_data: "", expected_result: "" },
      { key: "b", action: "", test_data: "", expected_result: "Something" },
    ];
    expect(draftProblems(draft)).toEqual({
      title: "titleRequired",
      estimated_minutes: "estimateInvalid",
      // The blank first row is dropped, so this is the API's step 0.
      "steps[0].action": "stepActionRequired",
    });
  });
});

describe("requestIndexes", () => {
  it("skips blank rows", () => {
    expect(requestIndexes(["a", "", "b", ""], (item) => item === "")).toEqual([0, null, 1, null]);
  });
});
