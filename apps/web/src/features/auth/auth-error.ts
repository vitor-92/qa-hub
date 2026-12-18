import type { Messages } from "next-intl";

import { ApiError, ApiUnreachableError } from "@/lib/api";

export type AuthErrorKey = keyof Messages["auth"]["errors"];

/** What to tell the user after a failed sign-in or sign-up. */
export type AuthErrorDescription =
  /** A message from the app's own catalog. */
  | { kind: "translated"; key: AuthErrorKey }
  /** A message written by the API, for request errors this app has no copy for. */
  | { kind: "server"; message: string };

export function describeAuthError(error: unknown): AuthErrorDescription {
  if (error instanceof ApiUnreachableError) {
    return { kind: "translated", key: "network" };
  }

  if (error instanceof ApiError) {
    if (error.status === 401 || error.code === "invalid_credentials") {
      return { kind: "translated", key: "invalidCredentials" };
    }
    if (error.status === 409 || error.code === "email_taken") {
      return { kind: "translated", key: "emailTaken" };
    }
    // Other 4xx answers describe what was wrong with the request (for example
    // a validation rule this form does not know about), so show them as sent.
    const isRequestError = error.status >= 400 && error.status < 500;
    const hasApiMessage = !error.code.startsWith("http_");
    if (isRequestError && hasApiMessage) {
      return { kind: "server", message: error.message };
    }
  }

  return { kind: "translated", key: "unknown" };
}
