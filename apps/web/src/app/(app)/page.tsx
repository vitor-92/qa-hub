import type { Metadata } from "next";
import type { Messages } from "next-intl";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { RecentActivity } from "@/features/dashboard/recent-activity";
import { StatTile } from "@/features/dashboard/stat-tile";
import { WorkflowSteps } from "@/features/dashboard/workflow-steps";
import { getActiveMembership, requireMe } from "@/lib/auth/session";

type StatId = Exclude<keyof Messages["dashboard"]["stats"], "noData">;

// No module reports numbers yet, so every tile renders its empty state.
const stats: readonly StatId[] = ["testCases", "activeCycles", "passRate", "repositories"];

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("dashboard");
  return { title: t("title") };
}

export default async function DashboardPage() {
  const t = await getTranslations("dashboard");
  const me = await requireMe();
  const workspaceName = me ? getActiveMembership(me)?.workspace.name : undefined;

  return (
    <>
      <PageHeader
        title={t("title")}
        description={workspaceName ? t("descriptionWithWorkspace", { workspace: workspaceName }) : t("description")}
      />
      <dl className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {stats.map((stat) => (
          <StatTile key={stat} label={t(`stats.${stat}`)} value={null} emptyLabel={t("stats.noData")} />
        ))}
      </dl>
      <div className="mt-6 grid gap-6 lg:grid-cols-2">
        <WorkflowSteps />
        <RecentActivity />
      </div>
    </>
  );
}
