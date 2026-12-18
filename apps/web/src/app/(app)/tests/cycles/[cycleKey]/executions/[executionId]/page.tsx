import type { Metadata } from "next";
import { notFound, redirect } from "next/navigation";

import { jiraKeysOf } from "@/features/integrations/jira-status";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { ExecutionPlayer } from "@/features/test-cycles/execution-player";
import { projectKeyOfCycle } from "@/features/test-cycles/execution-filters";
import { executionHref } from "@/features/test-cycles/status";
import { ApiError } from "@/lib/api";
import { fetchIntegrationsOrNull, fetchIssueStatusesOrEmpty } from "@/lib/api/integrations-server";
import { fetchExecution } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata({
  params,
}: PageProps<"/tests/cycles/[cycleKey]/executions/[executionId]">): Promise<Metadata> {
  const { cycleKey } = await params;
  return { title: decodeURIComponent(cycleKey).toUpperCase() };
}

export default async function ExecutionPage({ params }: PageProps<"/tests/cycles/[cycleKey]/executions/[executionId]">) {
  const active = await loadActiveProject();
  if (active.status === "none" || active.status === "unavailable") {
    return <WorkspaceUnavailable status={active.status} />;
  }

  const { cycleKey: rawKey, executionId } = await params;
  const cycleKey = decodeURIComponent(rawKey).trim().toUpperCase();
  const project = active.projects.find((candidate) => candidate.key === projectKeyOfCycle(cycleKey));
  if (!project) {
    notFound();
  }

  const { workspace } = active;
  const workspaceId = workspace.detail.workspace.id;
  let execution;
  try {
    execution = await fetchExecution(workspace.sessionToken, workspaceId, project.id, decodeURIComponent(executionId));
  } catch (error) {
    if (error instanceof ApiError && (error.status === 404 || error.status === 400)) {
      notFound();
    }
    throw error;
  }
  // An old link with the wrong cycle in it goes to the right address.
  if (execution.cycle.key !== cycleKey) {
    redirect(executionHref(execution.cycle.key, execution.id));
  }

  const permissions = workspace.detail.permissions;
  const writable = project.archived_at == null;
  const integrations = await fetchIntegrationsOrNull(workspace.sessionToken, workspaceId);
  const settings = integrations?.projects.find((candidate) => candidate.project_id === project.id);
  const connected = Boolean(integrations?.atlassian);
  const statuses = connected
    ? await fetchIssueStatusesOrEmpty(workspace.sessionToken, workspaceId, jiraKeysOf(execution.defects))
    : [];
  return (
    <ExecutionPlayer
      key={execution.id}
      workspaceId={workspaceId}
      projectId={project.id}
      execution={execution}
      currentUserId={workspace.me.user.id}
      canExecute={permissions.includes("execute_tests") && writable}
      canManage={permissions.includes("manage_cycles") && writable}
      jira={
        integrations
          ? {
              connected,
              bugsReady: connected && Boolean(settings?.jira_bugs_ready),
              jiraProjectKey: settings?.jira_project_key ?? null,
              statuses,
            }
          : null
      }
    />
  );
}
