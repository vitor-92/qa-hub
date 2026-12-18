import "server-only";

import { cache } from "react";
import { cookies } from "next/headers";

import type { Project } from "@/lib/api";
import { fetchProjects } from "@/lib/api/server";
import { loadActiveWorkspace, type ActiveWorkspace } from "@/lib/workspace/server";

import { PROJECT_COOKIE, pickActiveProject } from "./active";

type ReadyWorkspace = Extract<ActiveWorkspace, { status: "ready" }>;

export type ActiveProject =
  | {
      status: "ready";
      workspace: ReadyWorkspace;
      /** Every project of the workspace, archived ones included. */
      projects: Project[];
      project: Project;
    }
  /** The workspace has no active project yet. */
  | { status: "no-project"; workspace: ReadyWorkspace; projects: Project[] }
  | Exclude<ActiveWorkspace, { status: "ready" }>;

/**
 * The project the Tests pages work in, chosen with the `qa_project` cookie
 * and always one of the active workspace's active projects. Cached per request.
 */
export const loadActiveProject = cache(async (): Promise<ActiveProject> => {
  const workspace = await loadActiveWorkspace();
  if (workspace.status !== "ready") {
    return workspace;
  }

  let projects: Project[];
  try {
    projects = await fetchProjects(workspace.sessionToken, workspace.detail.workspace.id, "all");
  } catch {
    return { status: "unavailable" };
  }

  const cookieStore = await cookies();
  const project = pickActiveProject(projects, cookieStore.get(PROJECT_COOKIE)?.value);
  return project ? { status: "ready", workspace, projects, project } : { status: "no-project", workspace, projects };
});
