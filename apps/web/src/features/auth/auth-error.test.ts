import { describe, expect, it } from "vitest";

import { ApiError, ApiUnreachableError } from "@/lib/api";

import { describeAuthError } from "./auth-error";

describe("describeAuthError", () => {
  it("reports a network problem when the API is unreachable", () => {
    expect(describeAuthError(new ApiUnreachableError())).toEqual({ kind: "translated", key: "network" });
  });

  it("reports wrong credentials for a 401", () => {
    expect(describeAuthError(new ApiError(401, "invalid_credentials", "nope"))).toEqual({
      kind: "translated",
      key: "invalidCredentials",
    });
  });

  it("reports a taken email for a 409", () => {
    expect(describeAuthError(new ApiError(409, "email_taken", "exists"))).toEqual({
      kind: "translated",
      key: "emailTaken",
    });
  });

  it("passes through the API's message for other request errors", () => {
    expect(describeAuthError(new ApiError(422, "validation_error", "Password is too common."))).toEqual({
      kind: "server",
      message: "Password is too common.",
    });
  });

  it("hides server faults and unparseable responses behind a generic message", () => {
    const generic = { kind: "translated", key: "unknown" };

    expect(describeAuthError(new ApiError(500, "internal_error", "stack trace"))).toEqual(generic);
    expect(describeAuthError(new ApiError(400, "http_400", "Request failed with status 400."))).toEqual(generic);
    expect(describeAuthError(new Error("boom"))).toEqual(generic);
  });
});
