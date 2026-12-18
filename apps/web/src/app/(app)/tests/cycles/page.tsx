import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { NoProject } from "@/features/test-cases/no-project";
import { TestsHeader } from "@/features/test-cases/tests-header";
import { CycleList } from "@/features/test-cycles/cycle-list";
import { fetchCycles, fetchMembers } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("testCycles");
  return { title: t("title") };
}

export default async function TestCyclesPage({ searchParams }: PageProps<"/tests/cycles">) {
  const t = await getTranslations("testCycles");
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
  const workspaceId = workspace.detail.workspace.id;
  const showArchived = (await searchParams).archived === "1";
  const [cycles, members] = await Promise.all([
    fetchCycles(workspace.sessionToken, workspaceId, project.id, showArchived ? "archived=true" : ""),
    fetchMembers(workspace.sessionToken, workspaceId),
  ]);

  return (
    <>
      <TestsHeader title={t("title")} description={t("description")} projects={projects} activeProjectId={project.id} />
      <CycleList
        workspaceId={workspaceId}
        projectId={project.id}
        cycles={cycles}
        members={members.map((member) => ({ id: member.user_id, name: member.name }))}
        showArchived={showArchived}
        canManage={permissions.includes("manage_cycles") && project.archived_at == null}
      />
    </>
  );
}
