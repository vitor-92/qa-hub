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
}
