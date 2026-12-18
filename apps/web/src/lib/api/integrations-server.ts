import "server-only";

import type { Document, DocumentKind, DocumentSummary } from "./documents";
import { ApiError } from "./errors";
import { request } from "./http";
import type { IntegrationsOverview, JiraIssueStatus } from "./integrations";
import { ISSUE_STATUS_BATCH } from "./integrations";
import { serverBaseUrl, sessionHeaders } from "./server";

function workspacePath(workspaceId: string): string {
  return `/v1/workspaces/${encodeURIComponent(workspaceId)}`;
}

/** Integrations are off when the API has no encryption key: it answers 503 `integrations_disabled`. */
export function isIntegrationsDisabled(error: unknown): boolean {
  return error instanceof ApiError && error.code === "integrations_disabled";
}

/** The Atlassian connection and per-project settings of a workspace. */
export function fetchIntegrations(sessionToken: string, workspaceId: string): Promise<IntegrationsOverview> {
  return request<IntegrationsOverview>(serverBaseUrl(), `${workspacePath(workspaceId)}/integrations`, {
    headers: sessionHeaders(sessionToken),
  });
}

/** The overview, or null when integrations are disabled or the call fails: callers then hide Jira actions. */
export async function fetchIntegrationsOrNull(
  sessionToken: string,
  workspaceId: string,
): Promise<IntegrationsOverview | null> {
  try {
    return await fetchIntegrations(sessionToken, workspaceId);
  } catch {
    return null;
  }
}

/**
 * Live Jira status of the given issue keys, or an empty list when Jira can't
 * be reached: the page then shows plain links instead of status chips.
 */
export async function fetchIssueStatusesOrEmpty(
  sessionToken: string,
  workspaceId: string,
  keys: readonly string[],
): Promise<JiraIssueStatus[]> {
  const unique = [...new Set(keys)].slice(0, ISSUE_STATUS_BATCH);
  if (unique.length === 0) {
    return [];
  }
  try {
    const query = new URLSearchParams({ keys: unique.join(",") });
    return await request<JiraIssueStatus[]>(
      serverBaseUrl(),
      `${workspacePath(workspaceId)}/integrations/jira/issues?${query}`,
      { headers: sessionHeaders(sessionToken) },
    );
  } catch {
    return [];
  }
}

export function fetchDocuments(
  sessionToken: string,
  workspaceId: string,
  filter: { kinds?: readonly DocumentKind[]; projectId?: string } = {},
): Promise<DocumentSummary[]> {
  const query = new URLSearchParams();
  if (filter.kinds && filter.kinds.length > 0) {
    query.set("kind", filter.kinds.join(","));
  }
  if (filter.projectId) {
    query.set("project_id", filter.projectId);
  }
  const suffix = query.size > 0 ? `?${query}` : "";
  return request<DocumentSummary[]>(serverBaseUrl(), `${workspacePath(workspaceId)}/documents${suffix}`, {
    headers: sessionHeaders(sessionToken),
  });
}

export function fetchDocument(sessionToken: string, workspaceId: string, documentId: string): Promise<Document> {
  return request<Document>(
    serverBaseUrl(),
    `${workspacePath(workspaceId)}/documents/${encodeURIComponent(documentId)}`,
    { headers: sessionHeaders(sessionToken) },
  );
}
