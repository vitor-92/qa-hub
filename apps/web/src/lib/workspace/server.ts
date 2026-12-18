import "server-only";

import { cache } from "react";

import { ApiError } from "@/lib/api";
import type { Me, Membership, WorkspaceDetail } from "@/lib/api";
import { fetchWorkspace } from "@/lib/api/server";
import { getActiveMembership, getSessionToken, requireMe } from "@/lib/auth/session";

export type ActiveWorkspace =
  | { status: "ready"; me: Me; membership: Membership; detail: WorkspaceDetail; sessionToken: string }
  /** Signed in, but not a member of any workspace. */
  | { status: "none"; me: Me }
  /** The API could not be reached. */
  | { status: "unavailable" };

/**
 * The signed-in user's active workspace with their role and permissions in
 * it. Cached per request, so the layout and the page share one API call.
 */
export const loadActiveWorkspace = cache(async (): Promise<ActiveWorkspace> => {
  const me = await requireMe();
  const sessionToken = await getSessionToken();
  if (!me || !sessionToken) {
    return { status: "unavailable" };
  }

  const membership = await getActiveMembership(me);
  if (!membership) {
    return { status: "none", me };
  }

  try {
    const detail = await fetchWorkspace(sessionToken, membership.workspace.id);
    return { status: "ready", me, membership, detail, sessionToken };
  } catch (error) {
    // Removed from the workspace between loading the user and this call.
    if (error instanceof ApiError && error.status === 404) {
      return { status: "none", me };
    }
    return { status: "unavailable" };
  }
});
