import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { getFormatter, getTranslations } from "next-intl/server";

import { jiraKeysOf } from "@/features/integrations/jira-status";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { CaseDetail } from "@/features/test-cases/case-detail";
import { projectKeyOf } from "@/features/test-cases/case-key";
import { ApiError } from "@/lib/api";
import { fetchIntegrationsOrNull, fetchIssueStatusesOrEmpty } from "@/lib/api/integrations-server";
import { fetchCase, fetchFolders, fetchMembers, fetchVersions } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata({ params }: PageProps<"/tests/cases/[caseKey]">): Promise<Metadata> {
  const { caseKey } = await params;
  return { title: decodeURIComponent(caseKey).toUpperCase() };
}

export default async function TestCasePage({ params }: PageProps<"/tests/cases/[caseKey]">) {
  const format = await getFormatter();
  const t = await getTranslations("testCases.detail");
  const active = await loadActiveProject();

  if (active.status === "none" || active.status === "unavailable") {
    return <WorkspaceUnavailable status={active.status} />;
  }

  // The key names its project, which may differ from the one picked in the library.
  const caseKey = decodeURIComponent((await params).caseKey)
    .trim()
    .toUpperCase();
  const projectKey = projectKeyOf(caseKey);
  const project = active.projects.find((candidate) => candidate.key === projectKey);
  if (!project) {
    notFound();
  }

  const { workspace } = active;
  const workspaceId = workspace.detail.workspace.id;
  const token = workspace.sessionToken;

  let testCase;
  try {
    testCase = await fetchCase(token, workspaceId, project.id, caseKey);
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) {
      notFound();
    }
    throw error;
  }

  const [folders, members, versions, integrations] = await Promise.all([
    fetchFolders(token, workspaceId, project.id),
    fetchMembers(token, workspaceId),
    fetchVersions(token, workspaceId, project.id, testCase.id),
    fetchIntegrationsOrNull(token, workspaceId),
  ]);
  const connected = Boolean(integrations?.atlassian);
  const settings = integrations?.projects.find((candidate) => candidate.project_id === project.id);
  const statuses = connected ? await fetchIssueStatusesOrEmpty(token, workspaceId, jiraKeysOf(testCase.links)) : [];
  const when = (iso: string) => format.dateTime(new Date(iso), { dateStyle: "medium", timeStyle: "short" });

  return (
    <>
      {project.archived_at ? <p className="mb-4 text-sm text-fg-muted">{t("projectArchived")}</p> : null}
      <CaseDetail
        // Another case (a duplicate, say) starts from a clean form.
        key={testCase.id}
        workspaceId={workspaceId}
        projectId={project.id}
        testCase={testCase}
        folders={folders}
        members={members.map((member) => ({ id: member.user_id, name: member.name }))}
        versions={versions.map((version) => ({ ...version, createdLabel: when(version.created_at) }))}
        updatedLabel={when(testCase.updated_at)}
        canWrite={workspace.detail.permissions.includes("write_tests") && project.archived_at == null}
        jira={
          integrations ? { connected, testsReady: connected && Boolean(settings?.jira_tests_ready), statuses } : null
        }
      />
    </>
  );
}
