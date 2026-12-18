"use server";

import { cookies } from "next/headers";

import { fetchProjects } from "@/lib/api/server";
import { loadActiveWorkspace } from "@/lib/workspace/server";

import { PROJECT_COOKIE } from "./active";

const ONE_YEAR_IN_SECONDS = 60 * 60 * 24 * 365;

/**
 * Makes `projectId` the project the Tests pages show. Ignored unless it is an
 * active project of the user's active workspace.
 */
export async function selectProject(projectId: string): Promise<void> {
  const workspace = await loadActiveWorkspace();
  if (workspace.status !== "ready") {
    return;
  }

  const projects = await fetchProjects(workspace.sessionToken, workspace.detail.workspace.id, "active");
  if (!projects.some((project) => project.id === projectId)) {
    return;
  }

  const cookieStore = await cookies();
  cookieStore.set(PROJECT_COOKIE, projectId, {
    path: "/",
    maxAge: ONE_YEAR_IN_SECONDS,
    sameSite: "lax",
    httpOnly: true,
  });
}
