import type { Project } from "@/lib/api";

/** Cookie that remembers which project the Tests pages show. */
export const PROJECT_COOKIE = "qa_project";

/**
 * The project to show: the one named by the cookie when it is an active
 * project of the active workspace, otherwise the first active one. Like the
 * workspace cookie, the value is only a preference and never trusted alone.
 */
export function pickActiveProject(
  projects: readonly Project[],
  selectedProjectId: string | null | undefined,
): Project | null {
  const active = projects.filter((project) => project.archived_at == null);
  const selected = active.find((project) => project.id === selectedProjectId);
  return selected ?? active[0] ?? null;
}
