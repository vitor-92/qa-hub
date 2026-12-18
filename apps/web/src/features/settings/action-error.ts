import type { Messages } from "next-intl";

import { ApiError, ApiUnreachableError } from "@/lib/api";

export type ActionErrorKey = keyof Messages["settings"]["errors"];

/** What to tell the user after a settings action failed. */
export type ActionErrorDescription =
  | { kind: "translated"; key: ActionErrorKey }
  /** A message written by the API, for request errors this app has no copy for. */
  | { kind: "server"; message: string };

interface ActionErrorContext {
  /** What a 404 means for this action, such as "no account with this email". */
  notFound?: ActionErrorKey;
  /** What a generic 409 conflict means for this action. */
  conflict?: ActionErrorKey;
}

/**
 * Maps a failed API call from the settings pages to a message. Codes the API
 * documents get their own copy; other request errors show the API's message;
 * server faults stay generic.
 */
export function describeActionError(error: unknown, context: ActionErrorContext = {}): ActionErrorDescription {
  if (error instanceof ApiUnreachableError) {
    return { kind: "translated", key: "network" };
  }
  if (!(error instanceof ApiError)) {
    return { kind: "translated", key: "unknown" };
  }

  if (error.code === "last_owner") {
    return { kind: "translated", key: "lastOwner" };
  }
  if (error.status === 403) {
    return { kind: "translated", key: "forbidden" };
  }
  if (error.status === 404) {
    return { kind: "translated", key: context.notFound ?? "notFound" };
  }
  if (error.status === 409 && context.conflict) {
    return { kind: "translated", key: context.conflict };
  }

  const isRequestError = error.status >= 400 && error.status < 500;
  const hasApiMessage = !error.code.startsWith("http_");
  if (isRequestError && hasApiMessage) {
    return { kind: "server", message: error.message };
  }
  return { kind: "translated", key: "unknown" };
}
