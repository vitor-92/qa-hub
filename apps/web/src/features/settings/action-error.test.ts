import { describe, expect, it } from "vitest";

import { ApiError, ApiUnreachableError } from "@/lib/api";

import { describeActionError } from "./action-error";

describe("describeActionError", () => {
  it("explains the last-owner rule from its error code", () => {
    const error = new ApiError(409, "last_owner", "a workspace must keep at least one owner");
    expect(describeActionError(error)).toEqual({ kind: "translated", key: "lastOwner" });
  });

  it.each([
    ["version_conflict", 409, "versionConflict"],
    ["folder_not_empty", 409, "folderNotEmpty"],
    ["project_archived", 409, "projectArchived"],
    ["payload_too_large", 413, "fileTooLarge"],
    ["integrations_disabled", 503, "integrationsDisabled"],
    ["jira_unauthorized", 502, "atlassianUnauthorized"],
    ["confluence_unreachable", 502, "atlassianUnreachable"],
    ["jira_rate_limited", 429, "atlassianRateLimited"],
  ] as const)("has copy for the %s code", (code, status, key) => {
    expect(describeActionError(new ApiError(status, code, "from the API"))).toEqual({ kind: "translated", key });
  });

  it("reports a missing permission for a 403", () => {
    expect(describeActionError(new ApiError(403, "forbidden", "nope"))).toEqual({
      kind: "translated",
      key: "forbidden",
    });
  });

  it("lets each action say what a 404 means", () => {
    const error = new ApiError(404, "not_found", "user not found");
    expect(describeActionError(error)).toEqual({ kind: "translated", key: "notFound" });
    expect(describeActionError(error, { notFound: "userNotFound" })).toEqual({
      kind: "translated",
      key: "userNotFound",
    });
  });

  it("uses the action's copy for a conflict, or the API's message without one", () => {
    const error = new ApiError(409, "conflict", "project key WEB is already used in this workspace");
    expect(describeActionError(error, { conflict: "keyTaken" })).toEqual({ kind: "translated", key: "keyTaken" });
    expect(describeActionError(error)).toEqual({
      kind: "server",
      message: "project key WEB is already used in this workspace",
    });
  });

  it("reports a network problem when the API is unreachable", () => {
    expect(describeActionError(new ApiUnreachableError())).toEqual({ kind: "translated", key: "network" });
  });

  it("hides server faults and unparseable responses behind a generic message", () => {
    const generic = { kind: "translated", key: "unknown" };
    expect(describeActionError(new ApiError(500, "internal_error", "stack trace"))).toEqual(generic);
    expect(describeActionError(new ApiError(400, "http_400", "Request failed with status 400."))).toEqual(generic);
    expect(describeActionError(new Error("boom"))).toEqual(generic);
  });
});
