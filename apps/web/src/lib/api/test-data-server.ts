import "server-only";

import { request } from "./http";
import { serverBaseUrl, sessionHeaders } from "./server";
import type { TestDataCatalog } from "./test-data";

/** The generators and their options, for rendering the Test Data page. */
export function fetchTestDataCatalog(sessionToken: string): Promise<TestDataCatalog> {
  return request<TestDataCatalog>(serverBaseUrl(), "/v1/test-data/kinds", { headers: sessionHeaders(sessionToken) });
}
