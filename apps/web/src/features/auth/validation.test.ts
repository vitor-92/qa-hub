import { describe, expect, it } from "vitest";

import { validateLogin, validateRegister } from "./validation";

describe("validateLogin", () => {
  it("accepts an email and any non-empty password", () => {
    expect(validateLogin({ email: "ana@example.com", password: "x" })).toEqual({});
  });

  it("requires both fields", () => {
    expect(validateLogin({ email: "  ", password: "" })).toEqual({
      email: "emailRequired",
      password: "passwordRequired",
    });
  });

  it.each(["ana", "ana@", "@example.com", "ana@example", "ana maria@example.com", "ana@@example.com"])(
    "rejects the malformed email %j",
    (email) => {
      expect(validateLogin({ email, password: "secret" })).toEqual({ email: "emailInvalid" });
    },
  );

  it("ignores whitespace around the email", () => {
    expect(validateLogin({ email: " ana@example.com ", password: "secret" })).toEqual({});
  });
});

describe("validateRegister", () => {
  const valid = { name: "Ana Souza", email: "ana@example.com", password: "12345678" };

  it("accepts a complete form", () => {
    expect(validateRegister(valid)).toEqual({});
  });

  it("requires a name that is not just whitespace", () => {
    expect(validateRegister({ ...valid, name: "   " })).toEqual({ name: "nameRequired" });
  });

  it("requires a password", () => {
    expect(validateRegister({ ...valid, password: "" })).toEqual({ password: "passwordRequired" });
  });

  it("rejects a password one character under the minimum and accepts the minimum", () => {
    expect(validateRegister({ ...valid, password: "1234567" })).toEqual({ password: "passwordTooShort" });
    expect(validateRegister({ ...valid, password: "12345678" })).toEqual({});
  });

  it("reports every invalid field at once", () => {
    expect(validateRegister({ name: "", email: "nope", password: "short" })).toEqual({
      name: "nameRequired",
      email: "emailInvalid",
      password: "passwordTooShort",
    });
  });
});
