/**
 * Shapes exchanged with the QA Hub API.
 *
 * These are aliases of the types generated from the API's OpenAPI document
 * (`@qa-hub/api-client`), so a change to an endpoint in the Rust API that is
 * not reflected here fails the typecheck instead of failing at runtime.
 */
import type {
  AddMemberRequest,
  BulkUpdateRequest,
  CreateFolderRequest,
  CreateProjectRequest,
  CreateTestCaseRequest,
  CreateWorkspaceRequest,
  LoginRequest,
  MeResponse,
  MoveFolderRequest,
  RegisterRequest,
  UpdateMemberRequest,
  UpdateProjectRequest,
  UpdateTestCaseRequest,
} from "@qa-hub/api-client";

export type {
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

/** Which projects to list: the `status` filter of `GET /projects`. */
export type ProjectStatusFilter = "active" | "archived" | "all";
