import type { Metadata } from "next";
import { getFormatter, getTranslations } from "next-intl/server";

import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { CaseLibrary } from "@/features/test-cases/case-library";
import { parseFilters, toApiQuery } from "@/features/test-cases/filters";
import { NoProject } from "@/features/test-cases/no-project";
import { PAGE_SIZE } from "@/features/test-cases/options";
import { TestsHeader } from "@/features/test-cases/tests-header";
import { fetchCases, fetchFolders, fetchMembers } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("testCases");
  return { title: t("title") };
}

export default async function TestCasesPage({ searchParams }: PageProps<"/tests/cases">) {
  const t = await getTranslations("testCases");
  const format = await getFormatter();
  const active = await loadActiveProject();

  if (active.status === "none" || active.status === "unavailable") {
    return (
      <>
        <TestsHeader title={t("title")} description={t("description")} projects={[]} activeProjectId={null} />
        <WorkspaceUnavailable status={active.status} />
      </>
    );
  }

  const { workspace, projects } = active;
  const permissions = workspace.detail.permissions;
  if (active.status === "no-project") {
    return (
      <>
        <TestsHeader title={t("title")} description={t("description")} projects={projects} activeProjectId={null} />
        <NoProject canManageProjects={permissions.includes("manage_projects")} />
      </>
    );
  }

  const { project } = active;
  const { sessionToken } = workspace;
  const workspaceId = workspace.detail.workspace.id;
  const [folders, members] = await Promise.all([
    fetchFolders(sessionToken, workspaceId, project.id),
    fetchMembers(sessionToken, workspaceId),
  ]);

  const filters = parseFilters(await searchParams);
  // A folder from an old link that no longer exists shows the whole library.
  if (filters.folder && filters.folder !== "root" && !folders.some((folder) => folder.id === filters.folder)) {
    filters.folder = null;
  }
  const page = await fetchCases(sessionToken, workspaceId, project.id, toApiQuery(filters, PAGE_SIZE));

  return (
    <>
      <TestsHeader title={t("title")} description={t("description")} projects={projects} activeProjectId={project.id} />
      <CaseLibrary
        workspaceId={workspaceId}
        projectId={project.id}
        folders={folders}
        members={members.map((member) => ({ id: member.user_id, name: member.name }))}
        filters={filters}
        rows={page.items.map((item) => ({
          ...item,
          updatedLabel: format.dateTime(new Date(item.updated_at), { dateStyle: "medium" }),
        }))}
        total={page.total}
        perPage={PAGE_SIZE}
        canWrite={permissions.includes("write_tests")}
      />
    </>
  );
}
