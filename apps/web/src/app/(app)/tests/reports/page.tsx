import type { ReactNode } from "react";
import type { Metadata, Route } from "next";
import Link from "next/link";
import { ChartColumn } from "lucide-react";
import { getTranslations } from "next-intl/server";

import { EmptyState } from "@/components/ui/empty-state";
import { CreateFromCycleButton } from "@/features/docs/create-from-cycle-button";
import { CyclePicker } from "@/features/reports/cycle-picker";
import { CoverageSection, CycleReportSection, FlakySection, TrendSection } from "@/features/reports/sections";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { NoProject } from "@/features/test-cases/no-project";
import { TestsHeader } from "@/features/test-cases/tests-header";
import { cn } from "@/lib/cn";
import { ApiError, testCyclesApi } from "@/lib/api";
import { fetchCoverage, fetchCycleReport, fetchCycles, fetchFlaky, fetchTrend } from "@/lib/api/server";
import { loadActiveProject } from "@/lib/project/server";

const TABS = ["cycle", "trend", "coverage", "flaky"] as const;
type Tab = (typeof TABS)[number];
const TREND_DAYS = 30;

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("reports");
  return { title: t("title") };
}

export default async function ReportsPage({ searchParams }: PageProps<"/tests/reports">) {
  const t = await getTranslations("reports");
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
  if (active.status === "no-project") {
    return (
      <>
        <TestsHeader title={t("title")} description={t("description")} projects={projects} activeProjectId={null} />
        <NoProject canManageProjects={workspace.detail.permissions.includes("manage_projects")} />
      </>
    );
  }

  const { project } = active;
  const token = workspace.sessionToken;
  const workspaceId = workspace.detail.workspace.id;
  const params = await searchParams;
  const requested = typeof params.tab === "string" ? params.tab : "";
  const tab: Tab = (TABS as readonly string[]).includes(requested) ? (requested as Tab) : "cycle";

  let body: ReactNode;
  if (tab === "cycle") {
    const cycles = await fetchCycles(token, workspaceId, project.id);
    const wanted = typeof params.cycle === "string" ? params.cycle.toUpperCase() : null;
    const cycle = cycles.find((candidate) => candidate.key === wanted) ?? cycles[0];
    if (!cycle) {
      body = <EmptyState icon={ChartColumn} title={t("cycle.emptyTitle")} body={t("cycle.emptyBody")} />;
    } else {
      let report;
      try {
        report = await fetchCycleReport(token, workspaceId, project.id, cycle.id);
      } catch (error) {
        if (!(error instanceof ApiError && error.status === 404)) {
          throw error;
        }
      }
      const api = testCyclesApi(workspaceId, project.id);
      body = (
        <div className="flex flex-col gap-6">
          <CyclePicker cycles={cycles.map(({ key, name }) => ({ key, name }))} selected={cycle.key} />
          {report ? (
            <CycleReportSection
              report={report}
              exportHref={{
                csv: api.exportUrl(cycle.id, "csv"),
                markdown: api.exportUrl(cycle.id, "markdown"),
                html: api.exportUrl(cycle.id, "html"),
              }}
              actions={
                workspace.detail.permissions.includes("write_tests") ? (
                  <CreateFromCycleButton workspaceId={workspaceId} projectId={project.id} cycleId={cycle.id} />
                ) : null
              }
            />
          ) : null}
        </div>
      );
    }
  } else if (tab === "trend") {
    body = <TrendSection trend={await fetchTrend(token, workspaceId, project.id, TREND_DAYS)} days={TREND_DAYS} />;
  } else if (tab === "coverage") {
    body = <CoverageSection coverage={await fetchCoverage(token, workspaceId, project.id)} />;
  } else {
    body = <FlakySection flaky={await fetchFlaky(token, workspaceId, project.id)} />;
  }

  return (
    <>
      <TestsHeader title={t("title")} description={t("description")} projects={projects} activeProjectId={project.id} />
      <nav aria-label={t("tabsLabel")} className="mb-6 flex gap-1 overflow-x-auto border-b border-line">
        {TABS.map((id) => (
          <Link
            key={id}
            href={`/tests/reports?tab=${id}` as Route}
            aria-current={id === tab ? "page" : undefined}
            className={cn(
              "-mb-px whitespace-nowrap border-b-2 px-3 py-2.5 text-sm font-medium transition-colors",
              id === tab ? "border-accent text-fg" : "border-transparent text-fg-muted hover:text-fg",
            )}
          >
            {t(`tabs.${id}`)}
          </Link>
        ))}
      </nav>
      {body}
    </>
  );
}
