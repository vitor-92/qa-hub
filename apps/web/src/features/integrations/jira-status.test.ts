import { describe, expect, it } from "vitest";

import type { JiraIssueStatus } from "@/lib/api/integrations";

import { categoryTone, indexStatuses, jiraKeysOf, normalizeSiteUrl, parseLabels } from "./jira-status";

function status(key: string): JiraIssueStatus {
  return {
    key,
    found: true,
    summary: "Pix QR code fails",
    status: "In Progress",
    category: "in_progress",
    issue_type: "Bug",
    url: `https://acme.atlassian.net/browse/${key}`,
  };
}

describe("categoryTone", () => {
  it.each([
    ["to_do", "neutral"],
    ["in_progress", "accent"],
    ["done", "success"],
    ["unknown", "muted"],
  ] as const)("colors %s as %s", (category, tone) => {
    expect(categoryTone(category)).toBe(tone);
  });
});

describe("jiraKeysOf", () => {
  it("keeps Jira links only, upper-cased and without repeats", () => {
    expect(
      jiraKeysOf([
        { kind: "jira_issue", ref: "pay-1" },
        { kind: "url", ref: "https://example.com" },
        { kind: "jira_issue", ref: " PAY-1 " },
        { kind: "jira_issue", ref: "PAY-2" },
        { kind: "jira_issue", ref: "  " },
      ]),
    ).toEqual(["PAY-1", "PAY-2"]);
  });
});

describe("indexStatuses", () => {
  it("finds a status by key whatever its case", () => {
    const index = indexStatuses([status("PAY-7")]);
    expect(index.get("PAY-7")?.status).toBe("In Progress");
    expect(index.size).toBe(1);
    expect(indexStatuses(undefined).size).toBe(0);
  });
});

describe("normalizeSiteUrl", () => {
  it.each([
    ["acme.atlassian.net", "https://acme.atlassian.net"],
    ["https://acme.atlassian.net/", "https://acme.atlassian.net"],
    ["https://acme.atlassian.net/jira/software/projects", "https://acme.atlassian.net"],
    ["  https://ACME.atlassian.net  ", "https://acme.atlassian.net"],
    ["http://127.0.0.1:4150", "http://127.0.0.1:4150"],
  ])("turns %s into %s", (input, expected) => {
    expect(normalizeSiteUrl(input)).toBe(expected);
  });

  it("rejects blanks and things that aren't addresses", () => {
    expect(normalizeSiteUrl("   ")).toBeNull();
    expect(normalizeSiteUrl("https://exa mple.com")).toBeNull();
  });
});

describe("parseLabels", () => {
  it("splits on commas and drops blanks and repeats", () => {
    expect(parseLabels(" checkout, pix,,checkout , ")).toEqual(["checkout", "pix"]);
    expect(parseLabels("")).toEqual([]);
  });
});
