import type { Metadata } from "next";
import type { Route } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { ArrowLeft } from "lucide-react";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { CycleView } from "@/features/test-cycles/cycle-view";
import { parseExecutionFilters, executionQuery, projectKeyOfCycle } from "@/features/test-cycles/execution-filters";
import { ApiError } from "@/lib/api";
import { fetchCycle, fetchExecutions, fetchFolders, fetchMembers } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata({ params }: PageProps<"/tests/cycles/[cycleKey]">): Promise<Metadata> {
  const { cycleKey } = await params;
  return { title: decodeURIComponent(cycleKey).toUpperCase() };
}

export default async function TestCyclePage({ params, searchParams }: PageProps<"/tests/cycles/[cycleKey]">) {
  const t = await getTranslations("testCycles.cycle");
  const active = await loadActiveProject();
  if (active.status === "none" || active.status === "unavailable") {
    return <WorkspaceUnavailable status={active.status} />;
  }

  // The key names its project, which may differ from the one picked in the header.
  const cycleKey = decodeURIComponent((await params).cycleKey)
    .trim()
    .toUpperCase();
  const project = active.projects.find((candidate) => candidate.key === projectKeyOfCycle(cycleKey));
  if (!project) {
    notFound();
  }

  const { workspace } = active;
  const workspaceId = workspace.detail.workspace.id;
  const token = workspace.sessionToken;
  let cycle;
  try {
    cycle = await fetchCycle(token, workspaceId, project.id, cycleKey);
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) {
      notFound();
    }
    throw error;
  }

  const filters = parseExecutionFilters(await searchParams);
  const [executions, all, members, folders] = await Promise.all([
    fetchExecutions(token, workspaceId, project.id, cycle.id, executionQuery(filters)),
    fetchExecutions(token, workspaceId, project.id, cycle.id),
    fetchMembers(token, workspaceId),
    fetchFolders(token, workspaceId, project.id),
  ]);
  const permissions = workspace.detail.permissions;
  const writable = project.archived_at == null;
  const nextOpen = all.find((row) => row.status === "not_run" || row.status === "in_progress");

  return (
    <>
      <Link
        href={"/tests/cycles" as Route}
        className="mb-4 inline-flex items-center gap-1.5 text-sm text-fg-muted hover:text-fg"
      >
        <ArrowLeft aria-hidden className="size-4" />
        {t("back")}
      </Link>
      <PageHeader title={`${cycle.key} · ${cycle.name}`} description={t("description", { project: project.name })} />
      <CycleView
        workspaceId={workspaceId}
        projectId={project.id}
        cycle={cycle}
        executions={executions}
        filters={filters}
        members={members.map((member) => ({ id: member.user_id, name: member.name }))}
        folders={folders}
        caseIds={all.map((row) => row.case_id)}
        nextOpenId={nextOpen?.id ?? null}
        canManage={permissions.includes("manage_cycles") && writable}
        canExecute={permissions.includes("execute_tests") && writable}
      />
    </>
  );
}
