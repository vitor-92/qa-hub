import { Activity } from "lucide-react";
import { getTranslations } from "next-intl/server";

import { Card } from "@/components/ui/card";
import { EmptyState } from "@/components/ui/empty-state";

/** Feed of what happened in the workspace. Empty until modules start recording events. */
export async function RecentActivity() {
  const t = await getTranslations("dashboard.activity");

  return (
    <Card title={t("title")}>
      <EmptyState icon={Activity} title={t("emptyTitle")} body={t("emptyBody")} headingLevel="h3" />
    </Card>
  );
}
