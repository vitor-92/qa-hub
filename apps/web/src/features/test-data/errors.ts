import { ApiError, ApiUnreachableError } from "@/lib/api";

/** Message keys under `testData.errors`. */
export type TestDataErrorKey = "network" | "rejected" | "unknown";

/**
 * What to tell the user after a test data call failed. The form checks
 * every limit the API enforces, so a refused request is unexpected: the
 * page explains it in general terms rather than echoing the API.
 */
export function describeTestDataError(error: unknown): TestDataErrorKey {
  if (error instanceof ApiUnreachableError) {
    return "network";
  }
  if (error instanceof ApiError && error.status >= 400 && error.status < 500) {
    return "rejected";
  }
  return "unknown";
}
