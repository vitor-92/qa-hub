/** The API answered with an error status. */
export class ApiError extends Error {
  override readonly name = "ApiError";

  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

/** The request never produced a response: network failure, DNS, API down. */
export class ApiUnreachableError extends Error {
  override readonly name = "ApiUnreachableError";

  constructor(cause?: unknown) {
    super("The QA Hub API could not be reached.", { cause });
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

/**
 * Builds an `ApiError` from an error response. The API sends
 * `{ "error": { "code", "message" } }`; anything else (a proxy's HTML page, an
 * empty body) still becomes a usable error with a code derived from the status.
 */
export function toApiError(status: number, body: unknown): ApiError {
  const error = isRecord(body) ? body.error : undefined;

  if (isRecord(error) && typeof error.code === "string" && typeof error.message === "string") {
    return new ApiError(status, error.code, error.message);
  }

  return new ApiError(status, `http_${status}`, `Request failed with status ${status}.`);
}
