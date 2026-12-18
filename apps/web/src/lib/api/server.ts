import "server-only";

import { SESSION_COOKIE } from "@/lib/auth/session-cookie";

import { request } from "./http";
import type {
  AgentProvider,
  AgentRun,
  AgentRunPage,
  CoverageReport,
  CycleReport,
  Dashboard,
  FlakyReport,
  TestCycle,
  TestExecution,
  TestExecutionSummary,
  TrendReport,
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

/** GET helper for the project-scoped endpoints below. */
function getProject<T>(sessionToken: string, workspaceId: string, projectId: string, rest: string): Promise<T> {
  return request<T>(serverBaseUrl(), `${projectPath(workspaceId, projectId)}${rest}`, {
    headers: sessionHeaders(sessionToken),
  });
}

/** Cycles of a project, newest first. `query` is a query string without the `?`. */
export function fetchCycles(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  query = "",
): Promise<TestCycle[]> {
  return getProject(sessionToken, workspaceId, projectId, `/cycles${query ? `?${query}` : ""}`);
}

/** A cycle by id or key, such as `CHK-C3`. */
export function fetchCycle(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  cycleRef: string,
): Promise<TestCycle> {
  return getProject(sessionToken, workspaceId, projectId, `/cycles/${encodeURIComponent(cycleRef)}`);
}

export function fetchExecutions(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  cycleRef: string,
  query = "",
): Promise<TestExecutionSummary[]> {
  return getProject(
    sessionToken,
    workspaceId,
    projectId,
    `/cycles/${encodeURIComponent(cycleRef)}/executions${query ? `?${query}` : ""}`,
  );
}

export function fetchExecution(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  executionId: string,
): Promise<TestExecution> {
  return getProject(sessionToken, workspaceId, projectId, `/executions/${encodeURIComponent(executionId)}`);
}

export function fetchCycleReport(
  sessionToken: string,
  workspaceId: string,
  projectId: string,
  cycleRef: string,
): Promise<CycleReport> {
  return getProject(sessionToken, workspaceId, projectId, `/cycles/${encodeURIComponent(cycleRef)}/report`);
}

export function fetchTrend(sessionToken: string, workspaceId: string, projectId: string, days: number): Promise<TrendReport> {
  return getProject(sessionToken, workspaceId, projectId, `/reports/trend?days=${days}`);
}

export function fetchCoverage(sessionToken: string, workspaceId: string, projectId: string): Promise<CoverageReport> {
  return getProject(sessionToken, workspaceId, projectId, "/reports/coverage");
}

export function fetchFlaky(sessionToken: string, workspaceId: string, projectId: string): Promise<FlakyReport> {
  return getProject(sessionToken, workspaceId, projectId, "/reports/flaky");
}

/** The dashboard numbers and recent activity of a workspace. */
export function fetchDashboard(sessionToken: string, workspaceId: string): Promise<Dashboard> {
  return request<Dashboard>(serverBaseUrl(), `${workspacePath(workspaceId)}/dashboard`, {
    headers: sessionHeaders(sessionToken),
  });
}

/** A page of the workspace's agent runs. `query` is the list's query string without the `?`. */
export function fetchAgentRuns(sessionToken: string, workspaceId: string, query = ""): Promise<AgentRunPage> {
  const suffix = query ? `?${query}` : "";
  return request<AgentRunPage>(serverBaseUrl(), `${workspacePath(workspaceId)}/agent-runs${suffix}`, {
    headers: sessionHeaders(sessionToken),
  });
}

/** An agent run with its input and output. */
export function fetchAgentRun(sessionToken: string, workspaceId: string, runId: string): Promise<AgentRun> {
  return request<AgentRun>(
    serverBaseUrl(),
    `${workspacePath(workspaceId)}/agent-runs/${encodeURIComponent(runId)}`,
    { headers: sessionHeaders(sessionToken) },
  );
}

/** The agents service's providers. Fails with `agents_unavailable` when it is down or not configured. */
export function fetchProviders(sessionToken: string, workspaceId: string): Promise<AgentProvider[]> {
  return request<AgentProvider[]>(serverBaseUrl(), `${workspacePath(workspaceId)}/agents/providers`, {
    headers: sessionHeaders(sessionToken),
  });
}
