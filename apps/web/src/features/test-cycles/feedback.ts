import { ApiError } from "@/lib/api";

import { describeActionError } from "../settings/action-error";
import type { Feedback } from "../settings/action-feedback";

/** What to show after a failed call: field problems spelled out, the rest as on the settings pages. */
export function failure(error: unknown): Feedback {
  if (error instanceof ApiError && error.code === "validation_failed" && error.fields.length > 0) {
    return {
      tone: "danger",
      error: { kind: "server", message: error.fields.map((field) => `${field.field}: ${field.message}`).join(" ") },
    };
  }
  return { tone: "danger", error: describeActionError(error) };
}
