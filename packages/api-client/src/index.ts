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
export type ErrorBody = Schemas["ErrorBody"];
export type FieldError = Schemas["FieldError"];

/** Every path the API serves, for building typed route helpers. */
export type ApiPath = keyof paths;
