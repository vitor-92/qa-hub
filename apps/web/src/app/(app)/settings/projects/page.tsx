import type { Metadata } from "next";
import { getFormatter, getTranslations } from "next-intl/server";

import { ProjectsSection } from "@/features/projects/projects-section";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { fetchProjects } from "@/lib/api/server";
import { loadActiveWorkspace } from "@/lib/workspace/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("settings.projects");
  return { title: t("title") };
}

export default async function ProjectsPage() {
  const t = await getTranslations("settings.projects");
  const format = await getFormatter();
  const workspace = await loadActiveWorkspace();

  if (workspace.status !== "ready") {
    return <WorkspaceUnavailable status={workspace.status} />;
  }

  const { detail, sessionToken } = workspace;
  const projects = await fetchProjects(sessionToken, detail.workspace.id, "all");

  return (
    <section aria-labelledby="projects-heading">
      <h2 id="projects-heading" className="text-lg font-semibold text-fg">
        {t("title")}
      </h2>
      <p className="mt-1 mb-6 text-sm text-fg-muted">{t("description")}</p>
      <ProjectsSection
        workspaceId={detail.workspace.id}
        canManage={detail.permissions.includes("manage_projects")}
        projects={projects.map((project) => ({
          ...project,
          createdLabel: format.dateTime(new Date(project.created_at), { dateStyle: "medium" }),
        }))}
      />
    </section>
  );
}
