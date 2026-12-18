"use client";

import { useMemo, useState } from "react";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CirclePlay, Plus } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { testCyclesApi, type TestCycle } from "@/lib/api";

import { CycleStatusBadge } from "./badges";
import { CycleFormDialog } from "./cycle-form-dialog";
import { cycleHref } from "./status";
import { StatusBar } from "./status-bar";

interface CycleListProps {
  workspaceId: string;
  projectId: string;
  cycles: readonly TestCycle[];
  members: readonly { id: string; name: string }[];
  showArchived: boolean;
  canManage: boolean;
}

/** The cycles of the active project, newest first. */
export function CycleList({ workspaceId, projectId, cycles, members, showArchived, canManage }: CycleListProps) {
  const t = useTranslations("testCycles.list");
  const format = useFormatter();
  const router = useRouter();
  const api = useMemo(() => testCyclesApi(workspaceId, projectId), [workspaceId, projectId]);
  const [creating, setCreating] = useState(false);

  const percent = (value: number) => format.number(value, { style: "percent", maximumFractionDigits: 0 });
  const day = (iso: string) => format.dateTime(new Date(`${iso}T00:00:00`), { dateStyle: "medium" });

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Link
          href={(showArchived ? "/tests/cycles" : "/tests/cycles?archived=1") as Route}
          className="text-sm text-fg-muted underline-offset-4 hover:text-fg hover:underline"
        >
          {showArchived ? t("hideArchived") : t("showArchived")}
        </Link>
        {canManage ? (
          <Button onClick={() => setCreating(true)}>
            <Plus aria-hidden className="size-4" />
            {t("newCycle")}
          </Button>
        ) : null}
      </div>

      {cycles.length === 0 ? (
        <div className="rounded-xl border border-dashed border-line-strong p-6 sm:p-8">
          <EmptyState icon={CirclePlay} title={t("emptyTitle")} body={t(canManage ? "emptyBody" : "emptyBodyReadOnly")} />
        </div>
      ) : (
        <div className="overflow-x-auto rounded-xl border border-line bg-surface">
          <table className="w-full min-w-[56rem] text-left text-sm">
            <caption className="sr-only">{t("caption")}</caption>
            <thead className="border-b border-line text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.cycle")}
                </th>
                <th scope="col" className="px-3 py-3 font-medium">
                  {t("columns.status")}
                </th>
                <th scope="col" className="w-64 px-3 py-3 font-medium">
                  {t("columns.progress")}
                </th>
                <th scope="col" className="px-3 py-3 text-right font-medium">
                  {t("columns.passRate")}
                </th>
                <th scope="col" className="px-3 py-3 font-medium">
                  {t("columns.dates")}
                </th>
                <th scope="col" className="px-3 py-3 font-medium">
                  {t("columns.owner")}
                </th>
              </tr>
            </thead>
            <tbody>
              {cycles.map((cycle) => {
                const done = cycle.total - cycle.counts.not_run - cycle.counts.in_progress;
                return (
                  <tr key={cycle.id} className="border-b border-line last:border-b-0 hover:bg-surface-raised/50">
                    <th scope="row" className="px-4 py-3 text-left align-top font-normal">
                      <Link href={cycleHref(cycle.key)} className="group block">
                        <span className="font-mono text-xs font-semibold text-accent group-hover:underline">
                          {cycle.key}
                        </span>
                        <span className="mt-0.5 block font-medium text-fg group-hover:text-accent">{cycle.name}</span>
                      </Link>
                      <span className="mt-1 flex flex-wrap gap-1.5">
                        {cycle.environment ? <Badge tone="muted">{cycle.environment}</Badge> : null}
                        {cycle.build ? <Badge tone="muted">{cycle.build}</Badge> : null}
                        {cycle.archived_at ? <Badge tone="muted">{t("archived")}</Badge> : null}
                      </span>
                    </th>
                    <td className="px-3 py-3 align-top">
                      <CycleStatusBadge status={cycle.status} />
                    </td>
                    <td className="px-3 py-3 align-top">
                      <StatusBar counts={cycle.counts} />
                      <span className="mt-1.5 block text-xs text-fg-subtle">
                        {t("progress", { done, total: cycle.total })}
                      </span>
                    </td>
                    <td className="px-3 py-3 text-right align-top font-mono tabular-nums">
                      {cycle.pass_rate == null ? (
                        <span className="text-fg-subtle">{t("noResults")}</span>
                      ) : (
                        percent(cycle.pass_rate)
                      )}
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 align-top text-fg-muted">
                      {cycle.planned_start || cycle.planned_end
                        ? `${cycle.planned_start ? day(cycle.planned_start) : "…"} – ${
                            cycle.planned_end ? day(cycle.planned_end) : "…"
                          }`
                        : t("noDates")}
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 align-top text-fg-muted">
                      {cycle.owner?.name ?? t("noOwner")}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {canManage ? (
        <CycleFormDialog
          open={creating}
          onClose={() => setCreating(false)}
          api={api}
          members={members}
          onSaved={(cycle) => {
            setCreating(false);
            router.push(cycleHref(cycle.key));
          }}
        />
      ) : null}
    </div>
  );
}
