import { Activity as ActivityIcon } from "lucide-react";
import { getFormatter, getTranslations } from "next-intl/server";

import { Card } from "@/components/ui/card";
import { EmptyState } from "@/components/ui/empty-state";
import type { Activity } from "@/lib/api";

import { actionKey, activityValues } from "./activity";

/** What happened lately in the workspace, from the audit log. */
export async function RecentActivity({ activities }: { activities: readonly Activity[] }) {
  const t = await getTranslations("dashboard.activity");
  const tStatus = await getTranslations("testCycles.enums.executionStatus");
  const format = await getFormatter();
  const now = new Date();

  return (
    <Card title={t("title")}>
      {activities.length === 0 ? (
        <EmptyState icon={ActivityIcon} title={t("emptyTitle")} body={t("emptyBody")} headingLevel="h3" />
      ) : (
        <ol className="flex flex-col divide-y divide-line">
          {activities.map((activity) => {
            const values = activityValues(activity);
            const key = actionKey(activity.action);
            const status = ["passed", "failed", "blocked", "skipped"].includes(values.status)
              ? tStatus(values.status as "passed")
              : values.status;
            const sentence = key
              ? t(`actions.${key}` as "actions.test_cycle_created", { ...values, status })
              : t("actions.other", { actor: values.actor, action: activity.action });
            return (
              <li key={activity.id} className="flex items-baseline justify-between gap-4 py-2.5 text-sm">
                <span className="min-w-0 text-fg">{sentence}</span>
                <time
                  dateTime={activity.created_at}
                  title={format.dateTime(new Date(activity.created_at), { dateStyle: "medium", timeStyle: "short" })}
                  className="shrink-0 text-xs text-fg-subtle"
                >
                  {format.relativeTime(new Date(activity.created_at), now)}
                </time>
              </li>
            );
          })}
        </ol>
      )}
    </Card>
  );
}
