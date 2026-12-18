/**
 * Integration endpoints (Atlassian: Jira and Confluence), called from the
 * browser. Server components load the overview through
 * `./integrations-server` instead.
 */
import type { Schemas } from "@qa-hub/api-client";

import { request } from "./http";

export type IntegrationsOverview = Schemas["IntegrationsOverview"];
export type AtlassianConnection = Schemas["AtlassianConnection"];
export type ConnectionStatus = Schemas["ConnectionStatus"];
export type ConnectAtlassianInput = Schemas["ConnectAtlassianRequest"];
export type UpdateAtlassianInput = Schemas["UpdateAtlassianRequest"];
export type ProjectIntegrationSettings = Schemas["ProjectIntegrationSettings"];
export type ProjectSettingsInput = Schemas["ProjectSettingsRequest"];
export type JiraProject = Schemas["JiraProject"];
export type JiraIssueType = Schemas["JiraIssueType"];
export type ConfluenceSpace = Schemas["ConfluenceSpace"];
export type JiraIssueStatus = Schemas["JiraIssueStatus"];
export type JiraIssueRef = Schemas["JiraIssueRef"];
export type StatusCategory = Schemas["StatusCategory"];
export type CreateJiraBugInput = Schemas["CreateJiraBugRequest"];
export type CreatedJiraBug = Schemas["CreatedJiraBug"];
export type PushedCase = Schemas["PushedCase"];

/** Same-origin prefix that Next.js rewrites to the API (see `next.config.ts`). */
const BROWSER_BASE_URL = "/api";

/** The most issue keys one status request may ask for. */
export const ISSUE_STATUS_BATCH = 50;

function base(workspaceId: string): string {
  return `/v1/workspaces/${encodeURIComponent(workspaceId)}`;
}

export function integrationsApi(workspaceId: string) {
  const root = `${base(workspaceId)}/integrations`;
  const atlassian = `${root}/atlassian`;

  return {
    overview(): Promise<IntegrationsOverview> {
      return request<IntegrationsOverview>(BROWSER_BASE_URL, root);
    },

    connect(input: ConnectAtlassianInput): Promise<AtlassianConnection> {
      return request<AtlassianConnection>(BROWSER_BASE_URL, atlassian, { method: "POST", body: input });
    },

    update(input: UpdateAtlassianInput): Promise<AtlassianConnection> {
      return request<AtlassianConnection>(BROWSER_BASE_URL, atlassian, { method: "PATCH", body: input });
    },

    disconnect(): Promise<void> {
      return request<void>(BROWSER_BASE_URL, atlassian, { method: "DELETE" });
    },

    /** Calls Jira with the stored credentials; a failure comes back as `status: "failing"`. */
    test(): Promise<AtlassianConnection> {
      return request<AtlassianConnection>(BROWSER_BASE_URL, `${atlassian}/test`, { method: "POST" });
    },

    jiraProjects(): Promise<JiraProject[]> {
      return request<JiraProject[]>(BROWSER_BASE_URL, `${atlassian}/jira/projects`);
    },

    issueTypes(projectKey: string): Promise<JiraIssueType[]> {
      return request<JiraIssueType[]>(
        BROWSER_BASE_URL,
        `${atlassian}/jira/projects/${encodeURIComponent(projectKey)}/issue-types`,
      );
    },

    confluenceSpaces(): Promise<ConfluenceSpace[]> {
      return request<ConfluenceSpace[]>(BROWSER_BASE_URL, `${atlassian}/confluence/spaces`);
    },

    saveProjectSettings(projectId: string, input: ProjectSettingsInput): Promise<ProjectIntegrationSettings> {
      return request<ProjectIntegrationSettings>(
        BROWSER_BASE_URL,
        `${root}/projects/${encodeURIComponent(projectId)}`,
        { method: "PUT", body: input },
      );
    },

    /** Live status of up to `ISSUE_STATUS_BATCH` issues, cached by the API for a minute. */
    issueStatuses(keys: readonly string[]): Promise<JiraIssueStatus[]> {
      const query = new URLSearchParams({ keys: keys.join(",") });
      return request<JiraIssueStatus[]>(BROWSER_BASE_URL, `${root}/jira/issues?${query}`);
    },

    /** Issues whose summary matches `q`, or the issue with key `q`, in the project's Jira project. */
    searchIssues(q: string, projectId?: string, signal?: AbortSignal): Promise<JiraIssueStatus[]> {
      const query = new URLSearchParams({ q });
      if (projectId) {
        query.set("project_id", projectId);
      }
      return request<JiraIssueStatus[]>(BROWSER_BASE_URL, `${root}/jira/search?${query}`, { signal });
    },

    createBug(projectId: string, executionId: string, input: CreateJiraBugInput): Promise<CreatedJiraBug> {
      return request<CreatedJiraBug>(
        BROWSER_BASE_URL,
        `${base(workspaceId)}/projects/${encodeURIComponent(projectId)}/executions/${encodeURIComponent(executionId)}/jira-bug`,
        { method: "POST", body: input },
      );
    },

    linkCaseIssue(projectId: string, caseId: string, key: string, version?: number): Promise<Schemas["TestCase"]> {
      return request<Schemas["TestCase"]>(
        BROWSER_BASE_URL,
        `${base(workspaceId)}/projects/${encodeURIComponent(projectId)}/cases/${encodeURIComponent(caseId)}/jira-links`,
        { method: "POST", body: { key, version } },
      );
    },

    pushCase(projectId: string, caseId: string, force = false): Promise<PushedCase> {
      return request<PushedCase>(
        BROWSER_BASE_URL,
        `${base(workspaceId)}/projects/${encodeURIComponent(projectId)}/cases/${encodeURIComponent(caseId)}/jira-issue`,
        { method: "POST", body: { force } },
      );
    },
  };
}

export type IntegrationsApi = ReturnType<typeof integrationsApi>;
