/**
 * Test data endpoints, called from the browser. Generation and validation
 * are stateless, so the page talks to the API directly instead of going
 * through server actions.
 */
import type { Schemas, operations } from "@qa-hub/api-client";

import { ApiUnreachableError, toApiError } from "./errors";
import { request } from "./http";

export type TestDataCatalog = Schemas["TestDataCatalog"];
export type DataKind = Schemas["DataKind"];
export type KindInfo = Schemas["KindInfo"];
export type KindCategory = Schemas["KindCategory"];
export type OptionSpec = Schemas["OptionSpec"];
export type OptionName = Schemas["OptionName"];
/**
 * Every option is optional on the wire. The generated type marks options
 * that have a default as present, which is true of responses only.
 */
export type GenerateOptions = Partial<Schemas["GenerateOptions"]>;
export type GenerateInput = Omit<Schemas["GenerateRequest"], "options"> & { options?: GenerateOptions };
export type GenerateResult = Schemas["GenerateResponse"];
export type GeneratedItem = Schemas["GeneratedItem"];
export type ValidateInput = Schemas["ValidateRequest"];
export type ValidateBatchInput = Schemas["ValidateBatchRequest"];
export type ValidationResult = Schemas["ValidationResult"];
export type ValidateBatchResult = Schemas["ValidateBatchResponse"];
export type InvalidCode = Schemas["InvalidCode"];
export type InvalidValue = Schemas["InvalidValue"];
export type DocumentDetails = Schemas["DocumentDetails"];

type ExportQuery = NonNullable<operations["export"]["parameters"]["query"]>;
export type ExportFormat = NonNullable<ExportQuery["format"]>;

/** Same-origin prefix that Next.js rewrites to the API (see `next.config.ts`). */
const BROWSER_BASE_URL = "/api";

export const testDataApi = {
  generate(input: GenerateInput): Promise<GenerateResult> {
    return request<GenerateResult>(BROWSER_BASE_URL, "/v1/test-data/generate", { method: "POST", body: input });
  },

  validate(input: ValidateInput): Promise<ValidationResult> {
    return request<ValidationResult>(BROWSER_BASE_URL, "/v1/test-data/validate", { method: "POST", body: input });
  },

  validateBatch(input: ValidateBatchInput): Promise<ValidateBatchResult> {
    return request<ValidateBatchResult>(BROWSER_BASE_URL, "/v1/test-data/validate-batch", {
      method: "POST",
      body: input,
    });
  },

  /**
   * Generates a batch as a file. The body is the file itself, not JSON, so
   * this reads it as a Blob instead of going through `request`.
   *
   * @throws {ApiError} when the API answers with a non-2xx status.
   * @throws {ApiUnreachableError} when no response arrives.
   */
  async exportFile(input: GenerateInput, format: ExportFormat, table?: string): Promise<Blob> {
    const query = new URLSearchParams({ format });
    if (table) {
      query.set("table", table);
    }

    let response: Response;
    try {
      response = await fetch(`${BROWSER_BASE_URL}/v1/test-data/export?${query.toString()}`, {
        method: "POST",
        cache: "no-store",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(input),
      });
    } catch (cause) {
      throw new ApiUnreachableError(cause);
    }

    if (!response.ok) {
      let payload: unknown;
      try {
        payload = await response.json();
      } catch {
        payload = undefined;
      }
      throw toApiError(response.status, payload);
    }
    return response.blob();
  },
};
