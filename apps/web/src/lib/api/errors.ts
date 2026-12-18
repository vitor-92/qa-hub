/** One problem with one field of a request, from a `validation_failed` error. */
export interface ApiFieldError {
  field: string;
  message: string;
}

/** The API answered with an error status. */
export class ApiError extends Error {
  override readonly name = "ApiError";

  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    /** Per-field problems; empty unless the code is `validation_failed`. */
    readonly fields: readonly ApiFieldError[] = [],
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

function toFieldErrors(value: unknown): ApiFieldError[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.flatMap((item: unknown) =>
    isRecord(item) && typeof item.field === "string" && typeof item.message === "string"
      ? [{ field: item.field, message: item.message }]
      : [],
  );
}

/**
 * Builds an `ApiError` from an error response. The API sends
 * `{ "error": { "code", "message" } }`; anything else (a proxy's HTML page, an
 * empty body) still becomes a usable error with a code derived from the status.
 */
export function toApiError(status: number, body: unknown): ApiError {
  const error = isRecord(body) ? body.error : undefined;

  if (isRecord(error) && typeof error.code === "string" && typeof error.message === "string") {
    return new ApiError(status, error.code, error.message, toFieldErrors(error.fields));
  }

  return new ApiError(status, `http_${status}`, `Request failed with status ${status}.`);
}
