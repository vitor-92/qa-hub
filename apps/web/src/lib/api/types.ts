/**
 * Shapes exchanged with the QA Hub API.
 *
 * These are aliases of the types generated from the API's OpenAPI document
 * (`@qa-hub/api-client`), so a change to an endpoint in the Rust API that is
 * not reflected here fails the typecheck instead of failing at runtime.
 */
import type {
  AddCasesRequest,
  AddMemberRequest,
  BulkExecutionsRequest,
  CreateCycleRequest,
  RecordResultRequest,
  RecordStepRequest,
  SetDefectsRequest,
  UpdateCycleRequest,
  UpdateExecutionRequest,
  BulkUpdateRequest,
  CreateFolderRequest,
  CreateProjectRequest,
  CreateTestCaseRequest,
  CreateWorkspaceRequest,
  LoginRequest,
  MeResponse,
  MoveFolderRequest,
  RegisterRequest,
  StartAgentRunRequest as GeneratedStartAgentRunRequest,
  UpdateMemberRequest,
  UpdateProjectRequest,
  UpdateTestCaseRequest,
} from "@qa-hub/api-client";

export type {
  AgentProvider,
  AgentRun,
  AgentRunEvent,
  AgentRunPage,
  AgentRunStatus,
  AgentRunSummary,
  AgentTask,
  AuditRepositoryInput,
  CaseEdits,
  DesignTestsFromRepositoryInput,
  GenerateTestCasesInput,
  PlanTestGapsInput,
  SaveGeneratedCasesRequest,
  SaveGeneratedCasesResult,
  SavedCase,
  WriteTestDocumentationInput,
  Activity,
  AddCasesResult,
  AssigneeCounts,
  BugReport,
  BugReportResponse,
  BulkExecutionsResult,
  CaseSelection,
  CoverageReport,
  CoverageStatus,
  CycleReport,
  CyclePoint,
  CycleStatus,
  Dashboard,
  DayCounts,
  Evidence,
  ExecutionStatus,
  FlakyCase,
  FlakyReport,
  PriorityCounts,
  Requirement,
  StatusCounts,
  StepResult,
  StepStatus,
  TestCycle,
  TestExecution,
  TestExecutionSummary,
  TestRun,
  TrendReport,
  AuthResponse,
  Automation,
  BulkUpdateResult,
  CaseContent,
  CaseType,
  ChangeKind,
  ImportError,
  ImportReport,
  ImportRow,
  Link,
  LinkKind,
  Member,
  Membership,
  Permission,
  Priority,
  Project,
  Role,
  Status,
  Step,
  TestCase,
  TestCasePage,
  TestCaseSummary,
  TestCaseVersion,
  TestCaseVersionSummary,
  TestFolder,
  User,
  UserRef,
  Workspace,
  WorkspaceDetail,
} from "@qa-hub/api-client";

export type Me = MeResponse;
export type LoginInput = LoginRequest;
export type RegisterInput = RegisterRequest;
export type CreateWorkspaceInput = CreateWorkspaceRequest;
export type AddMemberInput = AddMemberRequest;
export type UpdateMemberInput = UpdateMemberRequest;
export type CreateProjectInput = CreateProjectRequest;
export type UpdateProjectInput = UpdateProjectRequest;

export type CreateFolderInput = CreateFolderRequest;
export type MoveFolderInput = MoveFolderRequest;
export type CreateTestCaseInput = CreateTestCaseRequest;
export type UpdateTestCaseInput = UpdateTestCaseRequest;
export type BulkUpdateInput = BulkUpdateRequest;

export type CreateCycleInput = CreateCycleRequest;
export type UpdateCycleInput = UpdateCycleRequest;
export type AddCasesInput = AddCasesRequest;
export type BulkExecutionsInput = BulkExecutionsRequest;
export type UpdateExecutionInput = UpdateExecutionRequest;
export type RecordStepInput = RecordStepRequest;
export type RecordResultInput = RecordResultRequest;
export type SetDefectsInput = SetDefectsRequest;

/** Formats of `GET .../cycles/{cycle}/report/export`. */
export type ReportExportFormat = "csv" | "markdown" | "html";

/** Which projects to list: the `status` filter of `GET /projects`. */
export type ProjectStatusFilter = "active" | "archived" | "all";

/**
 * The API documents `input` as a free-form object (its shape depends on the
 * task; the per-task schemas are `GenerateTestCasesInput` and the like), which
 * the generator types as an object with no keys.
 */
export type StartAgentRunRequest = Omit<GeneratedStartAgentRunRequest, "input"> & { input: Record<string, unknown> };
