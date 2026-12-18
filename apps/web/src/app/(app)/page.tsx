import type { Metadata } from "next";
import type { Messages } from "next-intl";
import { getFormatter, getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { RecentActivity } from "@/features/dashboard/recent-activity";
import { StatTile } from "@/features/dashboard/stat-tile";
import { WorkflowSteps } from "@/features/dashboard/workflow-steps";
import type { Dashboard } from "@/lib/api";
import { fetchDashboard } from "@/lib/api/server";
import { loadActiveWorkspace } from "@/lib/workspace/server";

type StatId = Exclude<keyof Messages["dashboard"]["stats"], "noData" | "latestCycle">;

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("dashboard");
  return { title: t("title") };
}

export default async function DashboardPage() {
  const t = await getTranslations("dashboard");
  const format = await getFormatter();
  const workspace = await loadActiveWorkspace();
  const detail = workspace.status === "ready" ? workspace.detail : null;

  let dashboard: Dashboard | null = null;
  if (workspace.status === "ready") {
    try {
      dashboard = await fetchDashboard(workspace.sessionToken, workspace.detail.workspace.id);
    } catch {
      // The tiles fall back to "no data"; the rest of the page still works.
    }
  }
  const latest = dashboard?.latest_cycle ?? null;
  const count = (value: number | null | undefined) => (value == null ? null : format.number(value));

  const stats: readonly { id: StatId; value: string | null; hint?: string }[] = [
    { id: "projects", value: count(detail?.active_project_count) },
    { id: "members", value: count(detail?.member_count) },
    { id: "testCases", value: count(detail?.test_case_count) },
    { id: "activeCycles", value: count(dashboard?.active_cycles) },
    {
      id: "passRate",
      value:
        latest?.pass_rate == null
          ? null
          : format.number(latest.pass_rate, { style: "percent", maximumFractionDigits: 0 }),
      hint: latest ? t("stats.latestCycle", { key: latest.key, name: latest.name }) : undefined,
    },
    { id: "flakyCases", value: count(dashboard?.flaky_cases) },
  ];

  return (
    <>
      <PageHeader
        title={t("title")}
        description={detail ? t("descriptionWithWorkspace", { workspace: detail.workspace.name }) : t("description")}
      />
      <dl className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
        {stats.map((stat) => (
          <StatTile
            key={stat.id}
            label={t(`stats.${stat.id}`)}
            value={stat.value}
            hint={stat.hint}
            emptyLabel={t("stats.noData")}
          />
        ))}
      </dl>
      <div className="mt-6 grid gap-6 lg:grid-cols-2">
        <WorkflowSteps />
        <RecentActivity activities={dashboard?.recent_activity ?? []} />
      </div>
    </>
  );
}
