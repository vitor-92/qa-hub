import type { Metadata } from "next";
import type { Messages } from "next-intl";
import { getFormatter, getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { RecentActivity } from "@/features/dashboard/recent-activity";
import { StatTile } from "@/features/dashboard/stat-tile";
import { WorkflowSteps } from "@/features/dashboard/workflow-steps";
import { loadActiveWorkspace } from "@/lib/workspace/server";

type StatId = Exclude<keyof Messages["dashboard"]["stats"], "noData">;

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("dashboard");
  return { title: t("title") };
}

export default async function DashboardPage() {
  const t = await getTranslations("dashboard");
  const format = await getFormatter();
  const workspace = await loadActiveWorkspace();
  const detail = workspace.status === "ready" ? workspace.detail : null;

  // Projects, members and test cases come from the workspace; the other
  // modules do not report numbers yet, so their tiles render the empty state.
  const stats: readonly { id: StatId; value: number | null }[] = [
    { id: "projects", value: detail?.active_project_count ?? null },
    { id: "members", value: detail?.member_count ?? null },
    { id: "testCases", value: detail?.test_case_count ?? null },
    { id: "activeCycles", value: null },
    { id: "passRate", value: null },
    { id: "repositories", value: null },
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
            value={stat.value === null ? null : format.number(stat.value)}
            emptyLabel={t("stats.noData")}
          />
        ))}
      </dl>
      <div className="mt-6 grid gap-6 lg:grid-cols-2">
        <WorkflowSteps />
        <RecentActivity />
      </div>
    </>
  );
}
