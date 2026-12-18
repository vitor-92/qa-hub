import "server-only";

import { SESSION_COOKIE } from "@/lib/auth/session-cookie";

import { request } from "./http";
import type {
  Me,
  Member,
  Project,
  ProjectStatusFilter,
  TestCase,
  TestCasePage,
  TestCaseVersionSummary,
  TestFolder,
  WorkspaceDetail,
} from "./types";

export function serverBaseUrl(): string {
  // 127.0.0.1, not localhost: on Windows localhost tries IPv6 first and every
  // connection pays a fallback delay.
  return process.env.API_URL ?? "http://127.0.0.1:4000";
}

/** The API authenticates server-to-server calls with the same cookie the browser holds. */
export function sessionHeaders(sessionToken: string): Record<string, string> {
  return { Cookie: `${SESSION_COOKIE}=${encodeURIComponent(sessionToken)}` };
}

function workspacePath(workspaceId: string): string {
  return `/v1/workspaces/${encodeURIComponent(workspaceId)}`;
}

/** Loads the signed-in user. */
export function fetchMe(sessionToken: string): Promise<Me> {
  return request<Me>(serverBaseUrl(), "/v1/me", { headers: sessionHeaders(sessionToken) });
}

/** Revokes the session on the API. */
export function revokeSession(sessionToken: string): Promise<void> {
  return request<void>(serverBaseUrl(), "/v1/auth/logout", { method: "POST", headers: sessionHeaders(sessionToken) });
}

/** A workspace with the caller's role, permissions and counts. */
export function fetchWorkspace(sessionToken: string, workspaceId: string): Promise<WorkspaceDetail> {
  return request<WorkspaceDetail>(serverBaseUrl(), workspacePath(workspaceId), {
    headers: sessionHeaders(sessionToken),
  });
}

export function fetchMembers(sessionToken: string, workspaceId: string): Promise<Member[]> {
  return request<Member[]>(serverBaseUrl(), `${workspacePath(workspaceId)}/members`, {
    headers: sessionHeaders(sessionToken),
  });
}

export function fetchProjects(
  sessionToken: string,
  workspaceId: string,
  status: ProjectStatusFilter = "active",
): Promise<Project[]> {
  return request<Project[]>(serverBaseUrl(), `${workspacePath(workspaceId)}/projects?status=${status}`, {
    headers: sessionHeaders(sessionToken),
  });
}

function projectPath(workspaceId: string, projectId: string): string {
  return `${workspacePath(workspaceId)}/projects/${encodeURIComponent(projectId)}`;
}

export function fetchFolders(sessionToken: string, workspaceId: string, projectId: string): Promise<TestFolder[]> {
  return request<TestFolder[]>(serverBaseUrl(), `${projectPath(workspaceId, projectId)}/folders`, {
    headers: sessionHeaders(sessionToken),
  });
}

/** A page of cases. `query` is the list's query string, without the `?`. */
export function fetchCases(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  query: string,
): Promise<TestCasePage> {
  const suffix = query ? `?${query}` : "";
  return request<TestCasePage>(serverBaseUrl(), `${projectPath(workspaceId, projectId)}/cases${suffix}`, {
    headers: sessionHeaders(sessionToken),
  });
}

/** A test case by id or key, such as `CHK-T12`. */
export function fetchCase(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  caseRef: string,
): Promise<TestCase> {
  return request<TestCase>(
    serverBaseUrl(),
    `${projectPath(workspaceId, projectId)}/cases/${encodeURIComponent(caseRef)}`,
    { headers: sessionHeaders(sessionToken) },
  );
}

/** The history of a case, newest version first. */
export function fetchVersions(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  caseRef: string,
): Promise<TestCaseVersionSummary[]> {
  return request<TestCaseVersionSummary[]>(
    serverBaseUrl(),
    `${projectPath(workspaceId, projectId)}/cases/${encodeURIComponent(caseRef)}/versions`,
    { headers: sessionHeaders(sessionToken) },
  );
}
