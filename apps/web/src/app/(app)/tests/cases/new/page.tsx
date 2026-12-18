import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { CreateCaseForm } from "@/features/test-cases/create-case-form";
import { fetchFolders, fetchMembers } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("testCases.create");
  return { title: t("title") };
}

export default async function NewTestCasePage({ searchParams }: PageProps<"/tests/cases/new">) {
  const t = await getTranslations("testCases.create");
  const active = await loadActiveProject();

  if (active.status === "none" || active.status === "unavailable") {
    return <WorkspaceUnavailable status={active.status} />;
  }
  if (active.status === "no-project" || !active.workspace.detail.permissions.includes("write_tests")) {
    redirect("/tests/cases");
  }

  const { project, workspace } = active;
  const workspaceId = workspace.detail.workspace.id;
  const [folders, members] = await Promise.all([
    fetchFolders(workspace.sessionToken, workspaceId, project.id),
    fetchMembers(workspace.sessionToken, workspaceId),
  ]);
  const { folder } = await searchParams;
  const folderId = typeof folder === "string" && folders.some((item) => item.id === folder) ? folder : null;

  return (
    <>
      <PageHeader title={t("title")} description={t("description", { project: `${project.key} · ${project.name}` })} />
      <CreateCaseForm
        workspaceId={workspaceId}
        projectId={project.id}
        folders={folders}
        members={members.map((member) => ({ id: member.user_id, name: member.name }))}
        folderId={folderId}
      />
    </>
  );
}
