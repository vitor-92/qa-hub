/**
 * Shapes exchanged with the QA Hub API.
 *
 * These are aliases of the types generated from the API's OpenAPI document
 * (`@qa-hub/api-client`), so a change to an endpoint in the Rust API that is
 * not reflected here fails the typecheck instead of failing at runtime.
 */
import type { LoginRequest, MeResponse, RegisterRequest } from "@qa-hub/api-client";

export type { AuthResponse, Membership, Role, User, Workspace } from "@qa-hub/api-client";

export type Me = MeResponse;
export type LoginInput = LoginRequest;
export type RegisterInput = RegisterRequest;
