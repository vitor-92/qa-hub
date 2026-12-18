import { ApiUnreachableError, toApiError } from "./errors";

export interface RequestOptions {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  /** Serialized as JSON. */
  body?: unknown;
  /** Sent as is instead of `body`, such as a CSV file. */
  rawBody?: { contentType: string; content: string };
  /** Sent as multipart/form-data; the browser sets the boundary. */
  formData?: FormData;
  headers?: Record<string, string>;
  signal?: AbortSignal;
}

function parseJson(text: string): unknown {
  if (text === "") {
    return undefined;
  }

  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

/**
 * Sends one request to the API and returns the decoded JSON body.
 *
 * @throws {ApiError} when the API answers with a non-2xx status.
 * @throws {ApiUnreachableError} when no response arrives.
 */
export async function request<T>(baseUrl: string, path: string, options: RequestOptions = {}): Promise<T> {
  const { method = "GET", body, rawBody, formData, headers, signal } = options;
  const contentType =
    formData === undefined ? (rawBody?.contentType ?? (body === undefined ? undefined : "application/json")) : undefined;

  let response: Response;
  try {
    response = await fetch(`${baseUrl}${path}`, {
      method,
      signal,
      cache: "no-store",
      credentials: "same-origin",
      headers: {
        Accept: "application/json",
        ...(contentType === undefined ? {} : { "Content-Type": contentType }),
        ...headers,
      },
      body: formData ?? rawBody?.content ?? (body === undefined ? undefined : JSON.stringify(body)),
    });
  } catch (cause) {
    throw new ApiUnreachableError(cause);
  }

  const payload = parseJson(await response.text());

  if (!response.ok) {
    throw toApiError(response.status, payload);
  }

  // Endpoints that answer 204 are typed as `request<void>` by their callers.
  return payload as T;
}
