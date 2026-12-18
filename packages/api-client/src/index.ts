/**
 * Types for the QA Hub API.
 *
 * `schema.d.ts` is generated from `openapi.json`, which the Rust API exports
 * from its route definitions. Do not edit either by hand; run `pnpm api:client`
 * from the repository root after changing an endpoint. CI fails when the
 * committed copies are stale.
 */
import type { components, paths } from "./schema";

export type { components, operations, paths } from "./schema";

/** Every named schema in the API, e.g. `Schemas["Project"]`. */
export type Schemas = components["schemas"];

export type User = Schemas["User"];
export type Workspace = Schemas["Workspace"];
export type Membership = Schemas["Membership"];
export type Member = Schemas["Member"];
export type Project = Schemas["Project"];
export type Role = Schemas["Role"];
export type Permission = Schemas["Permission"];
export type WorkspaceDetail = Schemas["WorkspaceDetail"];
export type MeResponse = Schemas["MeResponse"];
export type AuthResponse = Schemas["AuthResponse"];
export type LoginRequest = Schemas["LoginRequest"];
export type RegisterRequest = Schemas["RegisterRequest"];
export type CreateWorkspaceRequest = Schemas["CreateWorkspaceRequest"];
export type CreateProjectRequest = Schemas["CreateProjectRequest"];
export type AddMemberRequest = Schemas["AddMemberRequest"];
export type UpdateMemberRequest = Schemas["UpdateMemberRequest"];
export type UpdateProjectRequest = Schemas["UpdateProjectRequest"];
export type TestFolder = Schemas["TestFolder"];
export type TestCase = Schemas["TestCase"];
export type TestCaseSummary = Schemas["TestCaseSummary"];
export type TestCasePage = Schemas["TestCasePage"];
export type TestCaseVersion = Schemas["TestCaseVersion"];
export type TestCaseVersionSummary = Schemas["TestCaseVersionSummary"];
export type CaseContent = Schemas["CaseContent"];
export type Step = Schemas["Step"];
export type Link = Schemas["Link"];
export type LinkKind = Schemas["LinkKind"];
export type Priority = Schemas["Priority"];
export type Status = Schemas["Status"];
export type CaseType = Schemas["CaseType"];
export type Automation = Schemas["Automation"];
export type ChangeKind = Schemas["ChangeKind"];
export type UserRef = Schemas["UserRef"];
export type CreateFolderRequest = Schemas["CreateFolderRequest"];
export type RenameFolderRequest = Schemas["RenameFolderRequest"];
export type MoveFolderRequest = Schemas["MoveFolderRequest"];
export type CreateTestCaseRequest = Schemas["CreateTestCaseRequest"];
export type UpdateTestCaseRequest = Schemas["UpdateTestCaseRequest"];
export type BulkUpdateRequest = Schemas["BulkUpdateRequest"];
export type BulkUpdateResult = Schemas["BulkUpdateResult"];
export type RestoreVersionRequest = Schemas["RestoreVersionRequest"];
export type ImportReport = Schemas["ImportReport"];
export type ImportRow = Schemas["ImportRow"];
export type ImportError = Schemas["ImportError"];
export type ErrorBody = Schemas["ErrorBody"];
export type FieldError = Schemas["FieldError"];

// Test cycles, executions, evidence and reports
export type TestCycle = Schemas["TestCycle"];
export type CycleStatus = Schemas["CycleStatus"];
export type CycleRef = Schemas["CycleRef"];
export type CreateCycleRequest = Schemas["CreateCycleRequest"];
export type UpdateCycleRequest = Schemas["UpdateCycleRequest"];
export type TestExecution = Schemas["TestExecution"];
export type TestExecutionSummary = Schemas["TestExecutionSummary"];
export type ExecutionStatus = Schemas["ExecutionStatus"];
export type StepStatus = Schemas["StepStatus"];
export type StepResult = Schemas["StepResult"];
export type TestRun = Schemas["TestRun"];
export type PinnedCase = Schemas["PinnedCase"];
export type AddCasesRequest = Schemas["AddCasesRequest"];
export type AddCasesResult = Schemas["AddCasesResult"];
export type CaseSelection = Schemas["CaseSelection"];
export type BulkExecutionsRequest = Schemas["BulkExecutionsRequest"];
export type BulkExecutionsResult = Schemas["BulkExecutionsResult"];
export type UpdateExecutionRequest = Schemas["UpdateExecutionRequest"];
export type RecordStepRequest = Schemas["RecordStepRequest"];
export type RecordResultRequest = Schemas["RecordResultRequest"];
export type SetDefectsRequest = Schemas["SetDefectsRequest"];
export type BugReport = Schemas["BugReport"];
export type BugReportResponse = Schemas["BugReportResponse"];
export type Evidence = Schemas["Evidence"];
export type StatusCounts = Schemas["StatusCounts"];
export type CycleReport = Schemas["CycleReport"];
export type AssigneeCounts = Schemas["AssigneeCounts"];
export type PriorityCounts = Schemas["PriorityCounts"];
export type GroupCounts = Schemas["GroupCounts"];
export type DayCounts = Schemas["DayCounts"];
export type TrendReport = Schemas["TrendReport"];
export type CyclePoint = Schemas["CyclePoint"];
export type CoverageReport = Schemas["CoverageReport"];
export type CoverageStatus = Schemas["CoverageStatus"];
export type CoverageTotals = Schemas["CoverageTotals"];
export type CoveringCase = Schemas["CoveringCase"];
export type Requirement = Schemas["Requirement"];
export type FlakyReport = Schemas["FlakyReport"];
export type FlakyCase = Schemas["FlakyCase"];
export type FlakyScore = Schemas["FlakyScore"];
export type FlakyAttempt = Schemas["FlakyAttempt"];
export type Dashboard = Schemas["Dashboard"];
export type LatestCycle = Schemas["LatestCycle"];
export type Activity = Schemas["Activity"];

// AI agent runs
export type AgentTask = Schemas["AgentTask"];
export type AgentRunStatus = Schemas["AgentRunStatus"];
export type AgentProvider = Schemas["AgentProvider"];
export type AgentRun = Schemas["AgentRun"];
export type AgentRunSummary = Schemas["AgentRunSummary"];
export type AgentRunPage = Schemas["AgentRunPage"];
export type AgentRunEvent = Schemas["AgentRunEvent"];
export type AgentRunError = Schemas["AgentRunError"];
export type StartAgentRunRequest = Schemas["StartAgentRunRequest"];
export type GenerateTestCasesInput = Schemas["GenerateTestCasesInput"];
export type DesignTestsFromRepositoryInput = Schemas["DesignTestsFromRepositoryInput"];
export type AuditRepositoryInput = Schemas["AuditRepositoryInput"];
export type PlanTestGapsInput = Schemas["PlanTestGapsInput"];
export type WriteTestDocumentationInput = Schemas["WriteTestDocumentationInput"];
export type CaseEdits = Schemas["CaseEdits"];
export type SaveGeneratedCasesRequest = Schemas["SaveGeneratedCasesRequest"];
export type SaveGeneratedCasesResult = Schemas["SaveGeneratedCasesResult"];
export type SavedCase = Schemas["SavedCase"];

/** Every path the API serves, for building typed route helpers. */
export type ApiPath = keyof paths;
