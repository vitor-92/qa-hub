import { request } from "./http";
import type {
  AgentProvider,
  AgentRun,
  AgentRunPage,
  SaveGeneratedCasesRequest,
  SaveGeneratedCasesResult,
  StartAgentRunRequest,
  AddCasesInput,
  AddCasesResult,
  BulkExecutionsInput,
  BulkExecutionsResult,
  BugReportResponse,
  CreateCycleInput,
  Evidence,
  Link,
  RecordResultInput,
  ReportExportFormat,
  StepStatus,
  TestCasePage,
  TestCycle,
  TestExecution,
  UpdateCycleInput,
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

    listFolders(): Promise<TestFolder[]> {
      return request<TestFolder[]>(BROWSER_BASE_URL, `${base}/folders`);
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

    /** A page of cases. `query` is the list's query string, without the `?`. */
    cases(query: string): Promise<TestCasePage> {
      return request<TestCasePage>(BROWSER_BASE_URL, `${base}/cases${query ? `?${query}` : ""}`);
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

/** Test cycles of one project and their executions. */
export function testCyclesApi(workspaceId: string, projectId: string) {
  const base = projectPath(workspaceId, projectId);
  const cyclePath = (cycleRef: string) => `${base}/cycles/${encodeURIComponent(cycleRef)}`;
  const executionPath = (executionId: string) => `${base}/executions/${encodeURIComponent(executionId)}`;

  return {
    createCycle(input: CreateCycleInput): Promise<TestCycle> {
      return request<TestCycle>(BROWSER_BASE_URL, `${base}/cycles`, { method: "POST", body: input });
    },

    updateCycle(cycleRef: string, input: UpdateCycleInput): Promise<TestCycle> {
      return request<TestCycle>(BROWSER_BASE_URL, cyclePath(cycleRef), { method: "PATCH", body: input });
    },

    archiveCycle(cycleRef: string): Promise<TestCycle> {
      return request<TestCycle>(BROWSER_BASE_URL, `${cyclePath(cycleRef)}/archive`, { method: "POST" });
    },

    restoreCycle(cycleRef: string): Promise<TestCycle> {
      return request<TestCycle>(BROWSER_BASE_URL, `${cyclePath(cycleRef)}/restore`, { method: "POST" });
    },

    addCases(cycleRef: string, input: AddCasesInput): Promise<AddCasesResult> {
      return request<AddCasesResult>(BROWSER_BASE_URL, `${cyclePath(cycleRef)}/executions`, {
        method: "POST",
        body: input,
      });
    },

    bulk(cycleRef: string, input: BulkExecutionsInput): Promise<BulkExecutionsResult> {
      return request<BulkExecutionsResult>(BROWSER_BASE_URL, `${cyclePath(cycleRef)}/executions/bulk`, {
        method: "POST",
        body: input,
      });
    },

    /** Address of the cycle report in `format`, for a plain link. */
    exportUrl(cycleRef: string, format: ReportExportFormat): string {
      return `${BROWSER_BASE_URL}${cyclePath(cycleRef)}/report/export?format=${format}`;
    },

    execution(executionId: string): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, executionPath(executionId));
    },

    assign(executionId: string, assigneeId: string | null): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, executionPath(executionId), {
        method: "PATCH",
        body: { assignee_id: assigneeId },
      });
    },

    /** Removes the case from the cycle; `force` also when it has results. */
    removeExecution(executionId: string, force: boolean): Promise<void> {
      return request<void>(BROWSER_BASE_URL, `${executionPath(executionId)}${force ? "?force=true" : ""}`, {
        method: "DELETE",
      });
    },

    refresh(executionId: string): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, `${executionPath(executionId)}/refresh`, { method: "POST" });
    },

    rerun(executionId: string): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, `${executionPath(executionId)}/runs`, { method: "POST" });
    },

    recordStep(
      executionId: string,
      position: number,
      status: StepStatus,
      actualResult?: string,
    ): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, `${executionPath(executionId)}/steps/${position}`, {
        method: "PUT",
        body: { status, actual_result: actualResult },
      });
    },

    recordResult(executionId: string, input: RecordResultInput): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, `${executionPath(executionId)}/result`, {
        method: "PATCH",
        body: input,
      });
    },

    setDefects(executionId: string, defects: Link[]): Promise<TestExecution> {
      return request<TestExecution>(BROWSER_BASE_URL, `${executionPath(executionId)}/defects`, {
        method: "PUT",
        body: { defects },
      });
    },

    bugReport(executionId: string): Promise<BugReportResponse> {
      return request<BugReportResponse>(BROWSER_BASE_URL, `${executionPath(executionId)}/bug-report`);
    },

    /** Uploads a screenshot or log, attached to a step when `step` is given. */
    uploadEvidence(executionId: string, file: Blob, filename: string, step: number | null): Promise<Evidence> {
      const form = new FormData();
      if (step !== null) {
        form.append("step", String(step));
      }
      form.append("file", file, filename);
      return request<Evidence>(BROWSER_BASE_URL, `${executionPath(executionId)}/evidence`, {
        method: "POST",
        formData: form,
      });
    },

    deleteEvidence(evidence: Pick<Evidence, "url">): Promise<void> {
      return request<void>(BROWSER_BASE_URL, evidence.url, { method: "DELETE" });
    },
  };
}

export type TestCyclesApi = ReturnType<typeof testCyclesApi>;

/** Where the browser loads an evidence file: through the same-origin API prefix. */
export function evidenceHref(evidence: Pick<Evidence, "url">): string {
  return `${BROWSER_BASE_URL}${evidence.url}`;
}

/** AI agent runs of one workspace. Runs execute on the agents service; the browser only ever talks to the API. */
export function agentRunsApi(workspaceId: string) {
  const base = `${workspacePath(workspaceId)}/agent-runs`;
  const runPath = (runId: string) => `${base}/${encodeURIComponent(runId)}`;

  return {
    providers(): Promise<AgentProvider[]> {
      return request<AgentProvider[]>(BROWSER_BASE_URL, `${workspacePath(workspaceId)}/agents/providers`);
    },

    start(input: StartAgentRunRequest): Promise<AgentRun> {
      return request<AgentRun>(BROWSER_BASE_URL, base, { method: "POST", body: input });
    },

    /** `query` is the list's query string without the `?`, e.g. `task=audit-repository`. */
    list(query = ""): Promise<AgentRunPage> {
      return request<AgentRunPage>(BROWSER_BASE_URL, query ? `${base}?${query}` : base);
    },

    get(runId: string): Promise<AgentRun> {
      return request<AgentRun>(BROWSER_BASE_URL, runPath(runId));
    },

    cancel(runId: string): Promise<AgentRun> {
      return request<AgentRun>(BROWSER_BASE_URL, `${runPath(runId)}/cancel`, { method: "POST" });
    },

    saveCases(projectId: string, runId: string, input: SaveGeneratedCasesRequest): Promise<SaveGeneratedCasesResult> {
      return request<SaveGeneratedCasesResult>(
        BROWSER_BASE_URL,
        `${projectPath(workspaceId, projectId)}/agent-runs/${encodeURIComponent(runId)}/save-cases`,
        { method: "POST", body: input },
      );
    },

    /** Same-origin address of the run's server-sent event stream. */
    eventsUrl(runId: string): string {
      return `${BROWSER_BASE_URL}${runPath(runId)}/events`;
    },
  };
}

export type AgentRunsApi = ReturnType<typeof agentRunsApi>;
