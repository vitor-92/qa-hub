import { describe, expect, it } from "vitest";

import { ApiError, toApiError } from "./errors";

describe("toApiError", () => {
  it("uses the code and message sent by the API", () => {
    const error = toApiError(401, { error: { code: "invalid_credentials", message: "Wrong email or password." } });

    expect(error).toBeInstanceOf(ApiError);
    expect(error.status).toBe(401);
    expect(error.code).toBe("invalid_credentials");
    expect(error.message).toBe("Wrong email or password.");
    expect(error.fields).toEqual([]);
  });

  it("keeps the well-formed field errors of a validation failure", () => {
    const error = toApiError(422, {
      error: {
        code: "validation_failed",
        message: "The request has invalid fields.",
        fields: [{ field: "title", message: "is required" }, { field: 3 }, "steps"],
      },
    });

    expect(error.fields).toEqual([{ field: "title", message: "is required" }]);
  });

  it.each([
    ["an empty body", undefined],
    ["a non-JSON body decoded as text", "<html>Bad Gateway</html>"],
    ["a JSON body with another shape", { message: "nope" }],
    ["an error object missing its message", { error: { code: "oops" } }],
    ["an error object with non-string fields", { error: { code: 42, message: null } }],
    ["null", null],
  ])("falls back to a status-derived code for %s", (_label, body) => {
    const error = toApiError(502, body);

    expect(error.status).toBe(502);
    expect(error.code).toBe("http_502");
    expect(error.message).toBe("Request failed with status 502.");
  });
});
