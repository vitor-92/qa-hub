import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { loadProviders, loadRecentRuns, loadRun } from "@/features/agents/server";
import { AUDIT_HISTORY_QUERY, RepoQuality } from "@/features/repo-quality/repo-quality";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("agents.repoQuality");
  return { title: t("title"), description: t("description") };
}

export default async function RepoQualityPage({ searchParams }: PageProps<"/repo-quality">) {
  const t = await getTranslations("agents.repoQuality");
  const active = await loadActiveProject();
  const header = <PageHeader title={t("title")} description={t("description")} />;

  if (active.status === "none" || active.status === "unavailable") {
    return (
      <>
        {header}
        <WorkspaceUnavailable status={active.status} />
      </>
    );
  }

  const { workspace, projects } = active;
  const workspaceId = workspace.detail.workspace.id;
  const { sessionToken } = workspace;
  const permissions = workspace.detail.permissions;
  const { run } = await searchParams;
  const [providers, history, initialRun] = await Promise.all([
    loadProviders(sessionToken, workspaceId),
    loadRecentRuns(sessionToken, workspaceId, AUDIT_HISTORY_QUERY),
    loadRun(sessionToken, workspaceId, run),
  ]);
  const shownRun = initialRun?.task === "audit-repository" ? initialRun : null;

  return (
    <>
      {header}
      <RepoQuality
        workspaceId={workspaceId}
        providers={providers.providers}
        agentsUnavailable={providers.unavailable}
        projects={projects
          .filter((project) => project.archived_at == null)
          .map(({ id, key, name }) => ({ id, key, name }))}
        defaultProjectId={active.status === "ready" ? active.project.id : null}
        history={history}
        initialRun={shownRun}
        canRun={permissions.includes("run_agents")}
        canWrite={permissions.includes("write_tests")}
      />
    </>
  );
}
