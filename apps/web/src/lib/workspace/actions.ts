"use server";

import { cookies } from "next/headers";

import { getSession } from "@/lib/auth/session";

import { WORKSPACE_COOKIE } from "./active";

const ONE_YEAR_IN_SECONDS = 60 * 60 * 24 * 365;

/**
 * Makes `workspaceId` the active workspace of this browser. Ignored unless the
 * signed-in user belongs to it.
 */
export async function selectWorkspace(workspaceId: string): Promise<void> {
  const session = await getSession();
  if (session.status !== "authenticated") {
    return;
  }

  const isMember = session.me.memberships.some((membership) => membership.workspace.id === workspaceId);
  if (!isMember) {
    return;
  }

  const cookieStore = await cookies();
  cookieStore.set(WORKSPACE_COOKIE, workspaceId, {
    path: "/",
    maxAge: ONE_YEAR_IN_SECONDS,
    sameSite: "lax",
    httpOnly: true,
  });
}
