import "server-only";

import { SESSION_COOKIE } from "@/lib/auth/session-cookie";

import { request } from "./http";
import type { Me } from "./types";

function serverBaseUrl(): string {
  return process.env.API_URL ?? "http://localhost:4000";
}

/** The API authenticates server-to-server calls with the same cookie the browser holds. */
function sessionHeaders(sessionToken: string): Record<string, string> {
  return { Cookie: `${SESSION_COOKIE}=${encodeURIComponent(sessionToken)}` };
}

/** Loads the signed-in user. */
export function fetchMe(sessionToken: string): Promise<Me> {
  return request<Me>(serverBaseUrl(), "/v1/me", { headers: sessionHeaders(sessionToken) });
}

/** Revokes the session on the API. */
export function revokeSession(sessionToken: string): Promise<void> {
  return request<void>(serverBaseUrl(), "/v1/auth/logout", { method: "POST", headers: sessionHeaders(sessionToken) });
}
