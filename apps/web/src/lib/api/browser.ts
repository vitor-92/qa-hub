import { request } from "./http";
import type {
  AddMemberInput,
  AuthResponse,
  CreateProjectInput,
  CreateWorkspaceInput,
  LoginInput,
  Member,
  Project,
  RegisterInput,
  Role,
  UpdateProjectInput,
  Workspace,
} from "./types";

/**
 * Same-origin prefix that Next.js rewrites to the API (see `next.config.ts`).
 * Going through it keeps the session cookie first-party.
 */
const BROWSER_BASE_URL = "/api";

function workspacePath(workspaceId: string): string {
  return `/v1/workspaces/${encodeURIComponent(workspaceId)}`;
}

export const authApi = {
  login(input: LoginInput): Promise<AuthResponse> {
    return request<AuthResponse>(BROWSER_BASE_URL, "/v1/auth/login", { method: "POST", body: input });
  },

  register(input: RegisterInput): Promise<AuthResponse> {
    return request<AuthResponse>(BROWSER_BASE_URL, "/v1/auth/register", { method: "POST", body: input });
  },
};

export const workspacesApi = {
  create(input: CreateWorkspaceInput): Promise<Workspace> {
    return request<Workspace>(BROWSER_BASE_URL, "/v1/workspaces", { method: "POST", body: input });
  },

  addMember(workspaceId: string, input: AddMemberInput): Promise<void> {
    return request<void>(BROWSER_BASE_URL, `${workspacePath(workspaceId)}/members`, { method: "POST", body: input });
  },

  changeRole(workspaceId: string, userId: string, role: Role): Promise<Member> {
    return request<Member>(BROWSER_BASE_URL, `${workspacePath(workspaceId)}/members/${encodeURIComponent(userId)}`, {
      method: "PATCH",
      body: { role },
    });
  },

  removeMember(workspaceId: string, userId: string): Promise<void> {
    return request<void>(BROWSER_BASE_URL, `${workspacePath(workspaceId)}/members/${encodeURIComponent(userId)}`, {
      method: "DELETE",
    });
  },
};

export const projectsApi = {
  create(workspaceId: string, input: CreateProjectInput): Promise<Project> {
    return request<Project>(BROWSER_BASE_URL, `${workspacePath(workspaceId)}/projects`, { method: "POST", body: input });
  },

  update(workspaceId: string, projectId: string, input: UpdateProjectInput): Promise<Project> {
    return request<Project>(BROWSER_BASE_URL, `${workspacePath(workspaceId)}/projects/${encodeURIComponent(projectId)}`, {
      method: "PATCH",
      body: input,
    });
  },
};
