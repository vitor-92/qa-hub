import { request } from "./http";
import type {
  AddMemberInput,
  AuthResponse,
  BulkUpdateInput,
  BulkUpdateResult,
  CreateFolderInput,
  CreateProjectInput,
  CreateTestCaseInput,
  CreateWorkspaceInput,
  ImportReport,
  LoginInput,
  Member,
  MoveFolderInput,
  Project,
  RegisterInput,
  Role,
  TestCase,
  TestCaseVersion,
  TestCaseVersionSummary,
  TestFolder,
  UpdateProjectInput,
  UpdateTestCaseInput,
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

function projectPath(workspaceId: string, projectId: string): string {
  return `${workspacePath(workspaceId)}/projects/${encodeURIComponent(projectId)}`;
}

/** The test case library of one project. */
export function testLibraryApi(workspaceId: string, projectId: string) {
  const base = projectPath(workspaceId, projectId);
  const casePath = (caseRef: string) => `${base}/cases/${encodeURIComponent(caseRef)}`;

  return {
    createFolder(input: CreateFolderInput): Promise<TestFolder> {
      return request<TestFolder>(BROWSER_BASE_URL, `${base}/folders`, { method: "POST", body: input });
    },

    renameFolder(folderId: string, name: string): Promise<TestFolder> {
      return request<TestFolder>(BROWSER_BASE_URL, `${base}/folders/${encodeURIComponent(folderId)}`, {
        method: "PATCH",
        body: { name },
      });
    },

    moveFolder(folderId: string, input: MoveFolderInput): Promise<TestFolder> {
      return request<TestFolder>(BROWSER_BASE_URL, `${base}/folders/${encodeURIComponent(folderId)}/move`, {
        method: "POST",
        body: input,
      });
    },

    deleteFolder(folderId: string): Promise<void> {
      return request<void>(BROWSER_BASE_URL, `${base}/folders/${encodeURIComponent(folderId)}`, { method: "DELETE" });
    },

    createCase(input: CreateTestCaseInput): Promise<TestCase> {
      return request<TestCase>(BROWSER_BASE_URL, `${base}/cases`, { method: "POST", body: input });
    },

    updateCase(caseRef: string, input: UpdateTestCaseInput): Promise<TestCase> {
      return request<TestCase>(BROWSER_BASE_URL, casePath(caseRef), { method: "PATCH", body: input });
    },

    archiveCase(caseRef: string): Promise<TestCase> {
      return request<TestCase>(BROWSER_BASE_URL, `${casePath(caseRef)}/archive`, { method: "POST" });
    },

    restoreCase(caseRef: string): Promise<TestCase> {
      return request<TestCase>(BROWSER_BASE_URL, `${casePath(caseRef)}/restore`, { method: "POST" });
    },

    duplicateCase(caseRef: string): Promise<TestCase> {
      return request<TestCase>(BROWSER_BASE_URL, `${casePath(caseRef)}/duplicate`, { method: "POST" });
    },

    bulkUpdate(input: BulkUpdateInput): Promise<BulkUpdateResult> {
      return request<BulkUpdateResult>(BROWSER_BASE_URL, `${base}/cases/bulk`, { method: "POST", body: input });
    },

    versions(caseRef: string): Promise<TestCaseVersionSummary[]> {
      return request<TestCaseVersionSummary[]>(BROWSER_BASE_URL, `${casePath(caseRef)}/versions`);
    },

    version(caseRef: string, version: number): Promise<TestCaseVersion> {
      return request<TestCaseVersion>(BROWSER_BASE_URL, `${casePath(caseRef)}/versions/${version}`);
    },

    restoreVersion(caseRef: string, version: number, currentVersion: number): Promise<TestCase> {
      return request<TestCase>(BROWSER_BASE_URL, `${casePath(caseRef)}/versions/${version}/restore`, {
        method: "POST",
        body: { version: currentVersion },
      });
    },

    importCsv(csv: string, dryRun: boolean): Promise<ImportReport> {
      return request<ImportReport>(BROWSER_BASE_URL, `${base}/cases/import?dry_run=${dryRun}`, {
        method: "POST",
        rawBody: { contentType: "text/csv", content: csv },
      });
    },

    /** Address that downloads the cases matching `query` as CSV, for a plain link. */
    exportUrl(query: string): string {
      return `${BROWSER_BASE_URL}${base}/cases/export${query ? `?${query}` : ""}`;
    },
  };
}

export type TestLibraryApi = ReturnType<typeof testLibraryApi>;
