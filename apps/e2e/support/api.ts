import { expect, type APIRequestContext } from "@playwright/test";

import { newAccount, type TestUser } from "./users";

/** The account the suite connects to the mock Atlassian site with. Not a real token. */
export const ATLASSIAN_EMAIL = "qa-bot@example.com";
export const ATLASSIAN_TOKEN = "e2e-mock-token-not-a-secret-7c1d";

export type Role = "owner" | "admin" | "lead" | "tester" | "viewer";

export interface Workspace {
  id: string;
  name: string;
  slug: string;
}

export interface Project {
  id: string;
  key: string;
  name: string;
}

export interface TestFolder {
  id: string;
  name: string;
}

export interface TestCase {
  id: string;
  key: string;
  title: string;
  version: number;
}

export interface TestCycle {
  id: string;
  key: string;
  name: string;
}

export interface TestExecutionSummary {
  id: string;
  case_key: string;
  case_title: string;
  status: string;
}

/** The fields of a new test case; everything but the title has a default in the API. */
export interface NewTestCase {
  title: string;
  priority?: "critical" | "high" | "medium" | "low";
  status?: "draft" | "ready" | "deprecated";
  folder_id?: string | null;
  labels?: string[];
  steps?: { action: string; test_data?: string; expected_result?: string }[];
}

/**
 * Test-data helpers that call the API through the web app's `/api` rewrite,
 * exactly as the browser does. Bound to one request context, so calls carry
 * that context's session cookie.
 */
export class QaHubApi {
  constructor(private readonly request: APIRequestContext) {}

  /** Registers an account, which also signs this context in as that account. */
  async register(label: string): Promise<TestUser> {
    const account = newAccount(label);
    const response = await this.request.post("/api/v1/auth/register", { data: account });
    expect(response.status(), await response.text()).toBe(201);
    const body = (await response.json()) as { user: { id: string } };
    return { ...account, id: body.user.id };
  }

  async login(email: string, password: string): Promise<void> {
    const response = await this.request.post("/api/v1/auth/login", { data: { email, password } });
    expect(response.status(), await response.text()).toBe(200);
  }

  async createWorkspace(name: string): Promise<Workspace> {
    const response = await this.request.post("/api/v1/workspaces", { data: { name } });
    expect(response.status(), await response.text()).toBe(201);
    return (await response.json()) as Workspace;
  }

  async workspaces(): Promise<{ workspace: Workspace; role: Role }[]> {
    const response = await this.request.get("/api/v1/workspaces");
    expect(response.status()).toBe(200);
    return (await response.json()) as { workspace: Workspace; role: Role }[];
  }

  async addMember(workspaceId: string, email: string, role: Role): Promise<void> {
    const response = await this.request.post(`/api/v1/workspaces/${workspaceId}/members`, { data: { email, role } });
    expect(response.status(), await response.text()).toBe(204);
  }

  async createProject(workspaceId: string, key: string, name: string): Promise<Project> {
    const response = await this.request.post(`/api/v1/workspaces/${workspaceId}/projects`, { data: { key, name } });
    expect(response.status(), await response.text()).toBe(201);
    return (await response.json()) as Project;
  }

  async projects(workspaceId: string): Promise<Project[]> {
    const response = await this.request.get(`/api/v1/workspaces/${workspaceId}/projects`);
    expect(response.status()).toBe(200);
    return (await response.json()) as Project[];
  }

  /** Cases of a project matching `query`, a search by key or title. */
  async searchCases(workspaceId: string, projectId: string, query: string): Promise<TestCase[]> {
    const response = await this.request.get(`/api/v1/workspaces/${workspaceId}/projects/${projectId}/cases`, {
      params: { q: query },
    });
    expect(response.status()).toBe(200);
    return ((await response.json()) as { items: TestCase[] }).items;
  }

  async createFolder(workspaceId: string, projectId: string, name: string, parentId: string | null = null): Promise<TestFolder> {
    const response = await this.request.post(`/api/v1/workspaces/${workspaceId}/projects/${projectId}/folders`, {
      data: { name, parent_id: parentId },
    });
    expect(response.status(), await response.text()).toBe(201);
    return (await response.json()) as TestFolder;
  }

  async createCase(workspaceId: string, projectId: string, testCase: NewTestCase): Promise<TestCase> {
    const response = await this.request.post(`/api/v1/workspaces/${workspaceId}/projects/${projectId}/cases`, {
      data: testCase,
    });
    expect(response.status(), await response.text()).toBe(201);
    return (await response.json()) as TestCase;
  }

  async createCycle(workspaceId: string, projectId: string, name: string): Promise<TestCycle> {
    const response = await this.request.post(`/api/v1/workspaces/${workspaceId}/projects/${projectId}/cycles`, {
      data: { name },
    });
    expect(response.status(), await response.text()).toBe(201);
    return (await response.json()) as TestCycle;
  }

  async cycles(workspaceId: string, projectId: string): Promise<TestCycle[]> {
    const response = await this.request.get(`/api/v1/workspaces/${workspaceId}/projects/${projectId}/cycles`);
    expect(response.status()).toBe(200);
    return (await response.json()) as TestCycle[];
  }

  /** Adds cases to a cycle by id; each is pinned at its current version. */
  async addToCycle(workspaceId: string, projectId: string, cycleKey: string, caseIds: string[]): Promise<void> {
    const response = await this.request.post(
      `/api/v1/workspaces/${workspaceId}/projects/${projectId}/cycles/${cycleKey}/executions`,
      { data: { case_ids: caseIds } },
    );
    expect(response.status(), await response.text()).toBe(200);
  }

  async executions(workspaceId: string, projectId: string, cycleKey: string): Promise<TestExecutionSummary[]> {
    const response = await this.request.get(
      `/api/v1/workspaces/${workspaceId}/projects/${projectId}/cycles/${cycleKey}/executions`,
    );
    expect(response.status()).toBe(200);
    return (await response.json()) as TestExecutionSummary[];
  }

  /** Records the overall result of an execution, as a tester would in the player. */
  async recordResult(
    workspaceId: string,
    projectId: string,
    executionId: string,
    status: "passed" | "failed" | "blocked" | "skipped",
  ): Promise<void> {
    const response = await this.request.patch(
      `/api/v1/workspaces/${workspaceId}/projects/${projectId}/executions/${executionId}/result`,
      { data: { status } },
    );
    expect(response.status(), await response.text()).toBe(200);
  }

  /** Connects the workspace to the mock Atlassian site, as the Integrations page does. */
  async connectAtlassian(workspaceId: string, siteUrl: string): Promise<void> {
    const response = await this.request.post(`/api/v1/workspaces/${workspaceId}/integrations/atlassian`, {
      data: { base_url: siteUrl, email: ATLASSIAN_EMAIL, api_token: ATLASSIAN_TOKEN },
    });
    expect(response.status(), await response.text()).toBe(201);
  }

  /**
   * Points a project at the mock site's PAY project (Bug and Test issue types)
   * and its QA space.
   */
  async configureProject(workspaceId: string, projectId: string): Promise<void> {
    const response = await this.request.put(`/api/v1/workspaces/${workspaceId}/integrations/projects/${projectId}`, {
      data: {
        jira_project_key: "PAY",
        jira_bug_issue_type: { id: "10004", name: "Bug" },
        jira_test_issue_type: { id: "10010", name: "Test" },
        confluence_space: { id: "98304", key: "QA" },
        confluence_parent_page_id: null,
      },
    });
    expect(response.status(), await response.text()).toBe(200);
  }
}
