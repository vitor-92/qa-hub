import type { Messages } from "next-intl";

import type { LoginInput, RegisterInput } from "@/lib/api";

/** Validation results are message keys, so this module stays free of UI text. */
export type ValidationKey = keyof Messages["auth"]["validation"];

export type FieldErrors<TField extends string> = Partial<Record<TField, ValidationKey>>;

export const MIN_PASSWORD_LENGTH = 8;

// Deliberately loose: one "@", no spaces, a dot in the domain. The API is the
// authority on whether an address is acceptable.
const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

function validateEmail(email: string): ValidationKey | undefined {
  if (email.trim() === "") {
    return "emailRequired";
  }
  return EMAIL_PATTERN.test(email.trim()) ? undefined : "emailInvalid";
}

/** Removes entries without an error, so "no errors" is an empty object. */
function compact<TField extends string>(errors: Record<TField, ValidationKey | undefined>): FieldErrors<TField> {
  const entries = Object.entries(errors).filter(([, error]) => error !== undefined);
  return Object.fromEntries(entries) as FieldErrors<TField>;
}

export function validateLogin(values: LoginInput): FieldErrors<keyof LoginInput> {
  return compact({
    email: validateEmail(values.email),
    // Length is not checked on sign-in: password rules may have changed since
    // the account was created.
    password: values.password === "" ? "passwordRequired" : undefined,
  });
}

export function validateRegister(values: RegisterInput): FieldErrors<keyof RegisterInput> {
  let password: ValidationKey | undefined;
  if (values.password === "") {
    password = "passwordRequired";
  } else if (values.password.length < MIN_PASSWORD_LENGTH) {
    password = "passwordTooShort";
  }

  return compact({
    name: values.name.trim() === "" ? "nameRequired" : undefined,
    email: validateEmail(values.email),
    password,
  });
}
