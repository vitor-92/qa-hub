import { describe, expect, it } from "vitest";

import type { DocumentSync } from "@/lib/api/documents";

import { documentHref, parseDocsFilter, publishBlocker, summarizeSync } from "./docs";

const PROJECT = "0b9c6a8e-4a5f-4f0e-9d7e-2f1c3b4a5d6e";

describe("parseDocsFilter", () => {
  it("reads known kinds and a project id", () => {
    expect(parseDocsFilter({ kind: "test_plan,bogus,test_strategy,test_plan", project: PROJECT })).toEqual({
      kinds: ["test_plan", "test_strategy"],
      projectId: PROJECT,
    });
  });

  it("accepts repeated kind parameters and ignores a malformed project", () => {
    expect(parseDocsFilter({ kind: ["other", "release_test_report"], project: "nope" })).toEqual({
      kinds: ["other", "release_test_report"],
      projectId: null,
    });
    expect(parseDocsFilter({})).toEqual({ kinds: [], projectId: null });
  });
});

describe("documentHref", () => {
  it("points at the editor", () => {
    expect(documentHref("abc")).toBe("/docs/abc");
  });
});

describe("summarizeSync", () => {
  it("says nothing more for a document never published", () => {
    expect(summarizeSync({ state: "not_published" })).toEqual({ kind: "not_published" });
  });

  it("carries the version, date and page of a published document", () => {
    const sync: DocumentSync = {
      state: "outdated",
      page_id: "123",
      page_url: "https://acme.atlassian.net/wiki/spaces/QA/pages/123",
      published_version: 3,
      remote_version: 4,
      published_at: "2026-12-18T10:00:00Z",
    };
    expect(summarizeSync(sync)).toEqual({
      kind: "outdated",
      version: 3,
      at: "2026-12-18T10:00:00Z",
      url: "https://acme.atlassian.net/wiki/spaces/QA/pages/123",
    });
  });
});

describe("publishBlocker", () => {
  const ready = new Set([PROJECT]);

  it("needs a connection, then a project, then a space for it", () => {
    expect(publishBlocker({ connected: false, projectId: PROJECT, confluenceReadyProjects: ready })).toBe(
      "notConnected",
    );
    expect(publishBlocker({ connected: true, projectId: null, confluenceReadyProjects: ready })).toBe("needsProject");
    expect(publishBlocker({ connected: true, projectId: "other", confluenceReadyProjects: ready })).toBe(
      "notConfigured",
    );
    expect(publishBlocker({ connected: true, projectId: PROJECT, confluenceReadyProjects: ready })).toBeNull();
  });
});
