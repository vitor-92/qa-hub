/**
 * Shapes exchanged with the QA Hub API.
 *
 * These are aliases of the types generated from the API's OpenAPI document
 * (`@qa-hub/api-client`), so a change to an endpoint in the Rust API that is
 * not reflected here fails the typecheck instead of failing at runtime.
 */
import type {
  AddMemberRequest,
  CreateProjectRequest,
  CreateWorkspaceRequest,
  LoginRequest,
  MeResponse,
  RegisterRequest,
  UpdateMemberRequest,
  UpdateProjectRequest,
} from "@qa-hub/api-client";

export type {
  AuthResponse,
  Member,
  Membership,
  Permission,
  Project,
  Role,
  User,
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

/** Which projects to list: the `status` filter of `GET /projects`. */
export type ProjectStatusFilter = "active" | "archived" | "all";
