import "server-only";

import { cache } from "react";
import { cookies } from "next/headers";
import { redirect } from "next/navigation";

import { ApiError } from "@/lib/api";
import type { Me, Membership } from "@/lib/api";
import { fetchMe } from "@/lib/api/server";

import { SESSION_COOKIE } from "./session-cookie";

export type Session =
  | { status: "authenticated"; me: Me }
  | { status: "unauthenticated" }
  /** The API did not answer, so the session can be neither confirmed nor denied. */
  | { status: "unavailable" };

/** Resolves the current session. Cached per request, so layouts and pages share one API call. */
export const getSession = cache(async (): Promise<Session> => {
  const cookieStore = await cookies();
  const token = cookieStore.get(SESSION_COOKIE)?.value;

  if (!token) {
    return { status: "unauthenticated" };
  }

  try {
    return { status: "authenticated", me: await fetchMe(token) };
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      return { status: "unauthenticated" };
    }
    return { status: "unavailable" };
  }
});

/**
 * For pages behind sign-in. Returns the signed-in user, or `null` when the API
 * is unreachable so the page can still render in a degraded state. A session
 * the API rejected is cleared, which also sends the visitor to sign in.
 */
export async function requireMe(): Promise<Me | null> {
  const session = await getSession();

  switch (session.status) {
    case "authenticated":
      return session.me;
    case "unavailable":
      return null;
    case "unauthenticated":
      redirect("/auth/clear-session");
  }
}

/** Workspace switching does not exist yet: the first membership is the active one. */
export function getActiveMembership(me: Me): Membership | null {
  return me.memberships[0] ?? null;
}
