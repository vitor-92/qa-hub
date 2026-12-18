import type { Messages } from "next-intl";

import { ApiError, ApiUnreachableError } from "@/lib/api";

export type RunErrorKey = keyof Messages["agents"]["errors"];

export type RunErrorDescription = { kind: "translated"; key: RunErrorKey } | { kind: "server"; message: string };

/** What to say when starting, cancelling or saving a run failed. */
export function describeRunError(error: unknown): RunErrorDescription {
  if (error instanceof ApiUnreachableError) {
    return { kind: "translated", key: "network" };
  }
  if (!(error instanceof ApiError)) {
    return { kind: "translated", key: "unknown" };
  }
  switch (error.code) {
    case "agents_unavailable":
      return { kind: "translated", key: "agentsUnavailable" };
    case "too_many_runs":
      return { kind: "translated", key: "tooManyRuns" };
    case "project_archived":
      return { kind: "translated", key: "projectArchived" };
    default:
      break;
  }
  if (error.status === 403) {
    return { kind: "translated", key: "forbidden" };
  }
  if (error.code === "validation_failed" && error.fields.length > 0) {
    return { kind: "server", message: error.fields.map((field) => `${field.field}: ${field.message}`).join("; ") };
  }
  if (error.status >= 400 && error.status < 500 && !error.code.startsWith("http_")) {
    return { kind: "server", message: error.message };
  }
  return { kind: "translated", key: "unknown" };
}
