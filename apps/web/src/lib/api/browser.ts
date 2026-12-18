import { request } from "./http";
import type { AuthResponse, LoginInput, RegisterInput } from "./types";

/**
 * Same-origin prefix that Next.js rewrites to the API (see `next.config.ts`).
 * Going through it keeps the session cookie first-party.
 */
const BROWSER_BASE_URL = "/api";

export const authApi = {
  login(input: LoginInput): Promise<AuthResponse> {
    return request<AuthResponse>(BROWSER_BASE_URL, "/v1/auth/login", { method: "POST", body: input });
  },

  register(input: RegisterInput): Promise<AuthResponse> {
    return request<AuthResponse>(BROWSER_BASE_URL, "/v1/auth/register", { method: "POST", body: input });
  },
};
