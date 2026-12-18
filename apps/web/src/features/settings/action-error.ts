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

/** Error codes with their own copy, whatever the action. */
const CODE_KEYS: Partial<Record<string, ActionErrorKey>> = {
  last_owner: "lastOwner",
  version_conflict: "versionConflict",
  folder_not_empty: "folderNotEmpty",
  project_archived: "projectArchived",
  payload_too_large: "fileTooLarge",
  unsupported_media_type: "unsupportedFile",
  execution_has_results: "executionHasResults",
  integrations_disabled: "integrationsDisabled",
  integration_not_connected: "integrationNotConnected",
  integration_not_configured: "integrationNotConfigured",
  integration_secret_unreadable: "integrationSecretUnreadable",
  integration_base_url_refused: "integrationBaseUrlRefused",
  jira_unauthorized: "atlassianUnauthorized",
  confluence_unauthorized: "atlassianUnauthorized",
  jira_forbidden: "atlassianForbidden",
  confluence_forbidden: "atlassianForbidden",
  jira_rate_limited: "atlassianRateLimited",
  confluence_rate_limited: "atlassianRateLimited",
  jira_unreachable: "atlassianUnreachable",
  confluence_unreachable: "atlassianUnreachable",
  jira_not_found: "jiraNotFound",
  confluence_not_found: "confluenceNotFound",
};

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

  const byCode = CODE_KEYS[error.code];
  if (byCode) {
    return { kind: "translated", key: byCode };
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
