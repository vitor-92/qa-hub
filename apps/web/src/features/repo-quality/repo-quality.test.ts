import { describe, expect, it } from "vitest";

import type { AgentRunSummary } from "@/lib/api";

import { isGitRef, isGithubUrl } from "./audit-form";
import { bySeverity, groupByCategory, severityTone } from "./labels";
import { scoreTone } from "./score-gauge";
import { trendPoints } from "./score-trend";

describe("audit form checks", () => {
  it.each([
    ["https://github.com/owner/repo", true],
    ["https://github.com/owner/repo.git", true],
    ["https://github.com/owner/repo/", true],
    ["http://github.com/owner/repo", false],
    ["https://gitlab.com/owner/repo", false],
    ["https://github.com/owner", false],
    ["https://github.com/owner/repo/tree/main", false],
    ["file:///etc", false],
  ])("%s is a GitHub repository: %s", (url, expected) => {
    expect(isGithubUrl(url)).toBe(expected);
  });

  it("accepts branch, tag and commit names only", () => {
    expect(["main", "release/1.2", "v1.0.0", "a1b2c3d"].every(isGitRef)).toBe(true);
    expect(["--upload-pack=x", "main..dev", "has space", ""].some(isGitRef)).toBe(false);
  });
});

describe("findings", () => {
  it("groups by category in a fixed order, unknown categories last", () => {
    const groups = groupByCategory([
      { category: "pipeline", title: "a" },
      { category: "new_kind", title: "b" },
      { category: "untested_code", title: "c" },
      { category: "pipeline", title: "d" },
    ]);
    expect(groups.map((group) => [group.category, group.items.length])).toEqual([
      ["untested_code", 1],
      ["pipeline", 2],
      ["new_kind", 1],
    ]);
  });

  it("orders by severity and picks tones", () => {
    const items = [{ s: "low" }, { s: "critical" }, { s: "medium" }, { s: "high" }];
    expect([...items].sort(bySeverity((item) => item.s)).map((item) => item.s)).toEqual(["critical", "high", "medium", "low"]);
    expect(["high", "medium", "low"].map(severityTone)).toEqual(["danger", "warning", "muted"]);
    expect([10, 49, 50, 74, 75, 100].map(scoreTone)).toEqual(["danger", "danger", "warning", "warning", "success", "success"]);
  });
});

describe("trendPoints", () => {
  it("keeps scored, succeeded audits, oldest first", () => {
    const run = (id: string, at: string, status: string, score: number | null) =>
      ({ id, created_at: at, status, reliability_score: score }) as AgentRunSummary;
    expect(
      trendPoints([
        run("c", "2026-12-03T00:00:00Z", "succeeded", 70),
        run("a", "2026-12-01T00:00:00Z", "succeeded", 40),
        run("b", "2026-12-02T00:00:00Z", "failed", null),
      ]),
    ).toEqual([
      { id: "a", at: "2026-12-01T00:00:00Z", score: 40 },
      { id: "c", at: "2026-12-03T00:00:00Z", score: 70 },
    ]);
  });
});
