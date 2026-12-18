import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { AI_STUDIO_TASKS, AiStudio } from "@/features/ai-studio/ai-studio";
import { loadProviders, loadRecentRuns, loadRun } from "@/features/agents/server";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("agents.aiStudio");
  return { title: t("title"), description: t("description") };
}

export default async function AiStudioPage({ searchParams }: PageProps<"/ai-studio">) {
  const t = await getTranslations("agents.aiStudio");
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
  const [providers, recentRuns, initialRun] = await Promise.all([
    loadProviders(sessionToken, workspaceId),
    loadRecentRuns(sessionToken, workspaceId, `task=${AI_STUDIO_TASKS}&per_page=10`),
    loadRun(sessionToken, workspaceId, run),
  ]);
  const shownRun =
    initialRun && (initialRun.task === "generate-test-cases" || initialRun.task === "write-test-documentation")
      ? initialRun
      : null;

  return (
    <>
      {header}
      <AiStudio
        workspaceId={workspaceId}
        providers={providers.providers}
        agentsUnavailable={providers.unavailable}
        projects={projects
          .filter((project) => project.archived_at == null)
          .map(({ id, key, name }) => ({ id, key, name }))}
        defaultProjectId={active.status === "ready" ? active.project.id : null}
        recentRuns={recentRuns}
        initialRun={shownRun}
        canRun={permissions.includes("run_agents")}
        canWrite={permissions.includes("write_tests")}
      />
    </>
  );
}
