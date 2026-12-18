import { describe, expect, it } from "vitest";

import { describeEvent, toRepoAudit, toStaticAnalysis, toTestCaseSet, toTestDocument, toTestPlan } from "./outputs";

describe("toTestCaseSet", () => {
  it("reads a set and fills what a case leaves out", () => {
    const set = toTestCaseSet({
      summary: "Coupons",
      testCases: [{ title: "Expired coupon", priority: "urgent", steps: [{ action: "Apply", expected: "Rejected" }, "junk"] }, 7],
      openQuestions: [{ question: "Stacking?", whyItMatters: "Totals" }],
    });
    expect(set?.testCases).toHaveLength(1);
    expect(set?.testCases[0]).toMatchObject({
      title: "Expired coupon",
      priority: "medium",
      preconditions: [],
      steps: [{ action: "Apply", expected: "Rejected" }],
      automationLevel: "",
    });
    expect(set?.openQuestions).toEqual([{ question: "Stacking?", whyItMatters: "Totals" }]);
  });

  it("rejects anything that is not a set", () => {
    expect(toTestCaseSet(null)).toBeNull();
    expect(toTestCaseSet({ testCases: "many" })).toBeNull();
  });
});

describe("toRepoAudit", () => {
  it("keeps the score within 0 and 100", () => {
    expect(toRepoAudit({ reliabilityScore: 140 })?.reliabilityScore).toBe(100);
    expect(toRepoAudit({ reliabilityScore: -3 })?.reliabilityScore).toBe(0);
    expect(toRepoAudit({ reliabilityScore: 41.6 })?.reliabilityScore).toBe(42);
  });

  it("drops findings fields of the wrong type", () => {
    const audit = toRepoAudit({
      reliabilityScore: 50,
      findings: [{ title: "Sleep in test", category: "flaky_test", severity: "extreme", evidence: ["a.test.ts:3", 4] }],
    });
    expect(audit?.findings).toEqual([
      {
        title: "Sleep in test",
        category: "flaky_test",
        severity: "medium",
        evidence: ["a.test.ts:3"],
        impact: "",
        recommendation: "",
      },
    ]);
    expect(audit?.stack).toEqual({ languages: [], testFrameworks: [], testCommands: [] });
  });

  it("needs a score", () => {
    expect(toRepoAudit({ verdict: "fine" })).toBeNull();
  });
});

describe("toTestPlan and toTestDocument", () => {
  it("read their outputs", () => {
    const plan = toTestPlan({
      currentRisk: "Refunds",
      milestones: [{ goal: "Refunds fail CI", size: "S", items: [{ target: "refund.ts", level: "unit", priority: "high", cases: ["Full refund"] }] }],
    });
    expect(plan?.milestones[0]?.items[0]?.cases).toEqual(["Full refund"]);
    expect(toTestPlan({})).toBeNull();
    expect(toTestDocument({ title: "Plan", markdown: "# Plan" })).toEqual({ title: "Plan", summary: "", markdown: "# Plan" });
    expect(toTestDocument({ title: "Plan" })).toBeNull();
  });
});

describe("toStaticAnalysis", () => {
  it("reads measured facts", () => {
    const analysis = toStaticAnalysis({
      status: "ok",
      facts: {
        summary: { testFiles: 2, testCases: 9, sourceFiles: 5, smells: 1, untestedModules: 1 },
        testsByLevel: [{ level: "unit", testFiles: 2, testCases: 9 }],
        frameworks: [{ name: "vitest" }, { name: 3 }],
        ci: { providers: ["github-actions"], runsTests: true },
        smells: { total: 1, shown: [{ kind: "sleep", severity: "high", path: "a.test.ts", line: 4, message: "Sleeps" }] },
        untestedModules: { total: 1, shown: [{ path: "src/refund.ts", codeLines: 40 }] },
        coverage: [{ format: "lcov", totals: { linePercent: 61.5, linesFound: 200, linesHit: 123 } }],
        analyzer: { version: "0.1.0" },
      },
    });
    expect(analysis?.status).toBe("ok");
    if (analysis?.status !== "ok") {
      return;
    }
    expect(analysis.facts.frameworks).toEqual(["vitest"]);
    expect(analysis.facts.ci).toEqual({ providers: ["github-actions"], runsTests: true });
    expect(analysis.facts.coverage[0]).toEqual({
      format: "lcov",
      linePercent: 61.5,
      linesFound: 200,
      linesHit: 123,
      branchPercent: null,
    });
    expect(analysis.facts.untested.shown).toEqual([{ path: "src/refund.ts", codeLines: 40 }]);
    expect(analysis.facts.analyzerVersion).toBe("0.1.0");
  });

  it("passes on why analysis did not run", () => {
    expect(toStaticAnalysis({ status: "failed", reason: "timeout" })).toEqual({ status: "failed", reason: "timeout" });
    expect(toStaticAnalysis({ status: "skipped" })).toEqual({ status: "unavailable", reason: "" });
    expect(toStaticAnalysis(null)).toBeNull();
  });
});

describe("describeEvent", () => {
  it.each([
    [{ type: "status", message: "Cloning" }, { kind: "status", text: "Cloning" }],
    [{ type: "tool", tool: "Read", summary: "src/a.ts" }, { kind: "tool", text: "Read: src/a.ts" }],
    [{ type: "subagent", name: "auditor" }, { kind: "subagent", text: "auditor" }],
    [{ type: "denied", tool: "Bash", reason: "not allowed" }, { kind: "denied", text: "Bash: not allowed" }],
    [{ type: "text", text: "Thinking" }, { kind: "text", text: "Thinking" }],
    [{ message: "No type" }, { kind: "status", text: "No type" }],
  ])("describes %o", (payload, expected) => {
    expect(describeEvent(payload)).toEqual(expected);
  });
});
