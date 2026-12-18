import { expect, type APIRequestContext } from "@playwright/test";

import { newAccount, type TestUser } from "./users";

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
}
