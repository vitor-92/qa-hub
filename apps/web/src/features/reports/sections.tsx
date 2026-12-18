import type { ReactNode } from "react";
import Link from "next/link";
import { CircleCheck, CircleDashed, CircleX, Download, ExternalLink, Printer } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import type {
  CoverageReport,
  CoverageStatus,
  CycleReport,
  FlakyReport,
  ReportExportFormat,
  TrendReport,
} from "@/lib/api";

import { PriorityBadge } from "../test-cases/badges";
import { casePath } from "../test-cases/case-key";
import { CycleStatusBadge, ExecutionStatusBadge } from "../test-cycles/badges";
import { DefectLinks } from "../test-cycles/defect-links";
import { cycleHref, executionHref, STATUS_COLORS } from "../test-cycles/status";
import { StatusBar } from "../test-cycles/status-bar";

import { DailyChart, PassRateChart } from "./charts";
import { GroupTable } from "./group-table";

const linkButton =
  "inline-flex items-center gap-2 rounded-lg border border-line-strong bg-surface-raised px-3 py-2 text-sm font-semibold text-fg hover:border-fg-subtle";

function Stat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="rounded-xl border border-line bg-surface p-4">
      <dt className="text-xs text-fg-subtle">{label}</dt>
      <dd className="mt-1.5 font-mono text-2xl font-semibold tabular-nums text-fg">
        {value}
        {hint ? <span className="ml-1.5 font-sans text-xs font-normal text-fg-subtle">{hint}</span> : null}
      </dd>
    </div>
  );
}

/** One cycle: totals, breakdowns, failures and the day-by-day timeline. */
export function CycleReportSection({
  report,
  exportHref,
  actions,
}: {
  report: CycleReport;
  exportHref: Record<ReportExportFormat, string>;
  /** Extra buttons next to the exports, such as "Create document". */
  actions?: ReactNode;
}) {
  const t = useTranslations("reports.cycle");
  const tAssignee = useTranslations("testCycles.cycle.table");
  const tPriority = useTranslations("testCases.enums.priority");
  const format = useFormatter();
  const { cycle } = report;
  const percent = (value: number | null | undefined) =>
    value == null ? "–" : format.number(value, { style: "percent", maximumFractionDigits: 0 });
  const executed = cycle.counts.passed + cycle.counts.failed + cycle.counts.blocked;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <Link href={cycleHref(cycle.key)} className="font-mono text-sm font-semibold text-accent hover:underline">
            {cycle.key}
          </Link>
          <span className="text-sm text-fg">{cycle.name}</span>
          <CycleStatusBadge status={cycle.status} />
          {cycle.environment ? <Badge tone="muted">{cycle.environment}</Badge> : null}
          {cycle.build ? <Badge tone="muted">{cycle.build}</Badge> : null}
        </div>
        <div className="flex flex-wrap gap-2">
          <a href={exportHref.csv} className={linkButton}>
            <Download aria-hidden className="size-4" />
            {t("exportCsv")}
          </a>
          <a href={exportHref.markdown} className={linkButton}>
            <Download aria-hidden className="size-4" />
            {t("exportMarkdown")}
          </a>
          <a href={exportHref.html} target="_blank" rel="noreferrer" className={linkButton}>
            <Printer aria-hidden className="size-4" />
            {t("printable")}
          </a>
          {actions}
        </div>
      </div>

      <dl className="grid grid-cols-2 gap-4 lg:grid-cols-4">
        <Stat label={t("executions")} value={format.number(cycle.total)} />
        <Stat label={t("passRate")} value={percent(cycle.pass_rate)} hint={t("ofExecuted", { count: executed })} />
        <Stat label={t("progress")} value={percent(cycle.progress)} />
        <Stat label={t("failedBlocked")} value={format.number(cycle.counts.failed + cycle.counts.blocked)} />
      </dl>

      <Card title={t("breakdown")}>
        <StatusBar counts={cycle.counts} legend />
      </Card>

      <div className="grid gap-6 lg:grid-cols-2">
        <Card title={t("byAssignee")}>
          <GroupTable
            caption={t("byAssignee")}
            groupLabel={t("assignee")}
            rows={report.by_assignee.map((row) => ({
              key: row.assignee?.id ?? "unassigned",
              label: row.assignee?.name ?? tAssignee("unassigned"),
              counts: row.counts,
              total: row.total,
              passRate: row.pass_rate ?? null,
            }))}
          />
        </Card>
        <Card title={t("byPriority")}>
          <GroupTable
            caption={t("byPriority")}
            groupLabel={t("priority")}
            rows={report.by_priority.map((row) => ({
              key: row.priority,
              label: tPriority(row.priority),
              counts: row.counts,
              total: row.total,
              passRate: row.pass_rate ?? null,
            }))}
          />
        </Card>
      </div>

      <Card title={t("timeline")} description={t("timelineHint")}>
        {report.timeline.length === 0 ? (
          <p className="text-sm text-fg-subtle">{t("noResults")}</p>
        ) : (
          <DailyChart
            title={t("timelineTitle", { key: cycle.key })}
            description={t("timelineDesc", { days: report.timeline.length, total: executed })}
            days={report.timeline}
          />
        )}
      </Card>

      <Card title={t("problems")}>
        {report.problems.length === 0 ? (
          <p className="text-sm text-fg-subtle">{t("noProblems")}</p>
        ) : (
          <ul className="divide-y divide-line">
            {report.problems.map((row) => (
              <li key={row.id} className="flex flex-wrap items-center gap-3 py-2.5 text-sm">
                <ExecutionStatusBadge status={row.status} />
                <Link
                  href={executionHref(cycle.key, row.id)}
                  className="font-mono text-xs font-semibold text-accent hover:underline"
                >
                  {row.case_key}
                </Link>
                <span className="min-w-0 flex-1 text-fg">{row.case_title}</span>
                <PriorityBadge priority={row.case_priority} />
                <DefectLinks defects={row.defects} />
              </li>
            ))}
          </ul>
        )}
      </Card>
    </div>
  );
}

/** Pass rate per cycle and executions per day across the project. */
export function TrendSection({ trend, days }: { trend: TrendReport; days: number }) {
  const t = useTranslations("reports.trend");
  const total = trend.daily.reduce((sum, day) => sum + day.total, 0);
  return (
    <div className="grid gap-6">
      <Card title={t("passRate")} description={t("passRateHint")}>
        {trend.cycles.length === 0 ? (
          <p className="text-sm text-fg-subtle">{t("noCycles")}</p>
        ) : (
          <PassRateChart
            title={t("passRateTitle")}
            description={t("passRateDesc", { count: trend.cycles.length })}
            cycles={trend.cycles}
          />
        )}
      </Card>
      <Card title={t("daily", { days })} description={t("dailyHint")}>
        <DailyChart title={t("dailyTitle", { days })} description={t("dailyDesc", { days, total })} days={trend.daily} />
      </Card>
    </div>
  );
}

const coverageIcons: Record<CoverageStatus, typeof CircleCheck> = {
  failing: CircleX,
  uncovered: CircleDashed,
  passing: CircleCheck,
};

const coverageColors: Record<CoverageStatus, string> = {
  failing: "text-danger",
  uncovered: "text-fg-subtle",
  passing: "text-success",
};

/** Requirements linked from cases, by the latest result of the cases that cover them. */
export function CoverageSection({ coverage }: { coverage: CoverageReport }) {
  const t = useTranslations("reports.coverage");
  const tStatus = useTranslations("testCycles.enums.executionStatus");
  const format = useFormatter();
  const { totals } = coverage;
  const all = totals.passing + totals.failing + totals.uncovered;

  return (
    <div className="flex flex-col gap-6">
      <dl className="grid grid-cols-3 gap-4">
        {(["failing", "uncovered", "passing"] as const).map((status) => {
          const Icon = coverageIcons[status];
          return (
            <div key={status} className="rounded-xl border border-line bg-surface p-4">
              <dt className={`inline-flex items-center gap-1.5 text-xs ${coverageColors[status]}`}>
                <Icon aria-hidden className="size-3.5" />
                {t(`status.${status}`)}
              </dt>
              <dd className="mt-1.5 font-mono text-2xl font-semibold tabular-nums text-fg">
                {format.number(totals[status])}
                {all > 0 ? (
                  <span className="ml-1.5 font-sans text-xs font-normal text-fg-subtle">
                    {format.number(totals[status] / all, { style: "percent", maximumFractionDigits: 0 })}
                  </span>
                ) : null}
              </dd>
            </div>
          );
        })}
      </dl>
      <Card title={t("title")} description={t("hint")}>
        {coverage.requirements.length === 0 ? (
          <p className="text-sm text-fg-subtle">{t("none")}</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full min-w-[40rem] text-left text-sm">
              <caption className="sr-only">{t("title")}</caption>
              <thead className="text-xs text-fg-subtle">
                <tr>
                  <th scope="col" className="py-2 pr-3 font-medium">
                    {t("requirement")}
                  </th>
                  <th scope="col" className="py-2 pr-3 font-medium">
                    {t("statusLabel")}
                  </th>
                  <th scope="col" className="py-2 font-medium">
                    {t("cases")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {coverage.requirements.map((requirement) => {
                  const Icon = coverageIcons[requirement.status];
                  return (
                    <tr key={`${requirement.kind}:${requirement.ref}`} className="border-t border-line align-top">
                      <th scope="row" className="py-2.5 pr-3 font-normal">
                        {requirement.kind === "jira_issue" ? (
                          <span className="font-mono text-xs font-semibold text-fg">{requirement.ref}</span>
                        ) : (
                          <a
                            href={requirement.ref}
                            target="_blank"
                            rel="noreferrer noopener"
                            className="inline-flex items-center gap-1 text-xs text-accent hover:underline"
                          >
                            <ExternalLink aria-hidden className="size-3" />
                            {requirement.title || requirement.ref}
                          </a>
                        )}
                        {requirement.title && requirement.kind === "jira_issue" ? (
                          <span className="block text-xs text-fg-muted">{requirement.title}</span>
                        ) : null}
                      </th>
                      <td className="py-2.5 pr-3">
                        <span className={`inline-flex items-center gap-1.5 text-xs font-medium ${coverageColors[requirement.status]}`}>
                          <Icon aria-hidden className="size-3.5" />
                          {t(`status.${requirement.status}`)}
                        </span>
                      </td>
                      <td className="py-2.5">
                        <ul className="flex flex-col gap-1">
                          {requirement.cases.map((covering) => (
                            <li key={covering.id} className="flex flex-wrap items-center gap-2 text-xs">
                              <Link href={casePath(covering.key)} className="font-mono font-semibold text-accent hover:underline">
                                {covering.key}
                              </Link>
                              <span className="text-fg-muted">{covering.title}</span>
                              <span className="text-fg-subtle">
                                {covering.latest_status ? tStatus(covering.latest_status) : t("neverRun")}
                              </span>
                            </li>
                          ))}
                        </ul>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    </div>
  );
}

/** Cases whose results flip between passed and failed. */
export function FlakySection({ flaky }: { flaky: FlakyReport }) {
  const t = useTranslations("reports.flaky");
  const tStatus = useTranslations("testCycles.enums.executionStatus");
  const format = useFormatter();
  const percent = (value: number) => format.number(value, { style: "percent", maximumFractionDigits: 0 });
  const flakyCases = flaky.cases.filter((row) => row.score.flaky);
  const watch = flaky.cases.filter((row) => !row.score.flaky);

  const table = (rows: typeof flaky.cases, caption: string) => (
    <div className="overflow-x-auto">
      <table className="w-full min-w-[40rem] text-left text-sm">
        <caption className="sr-only">{caption}</caption>
        <thead className="text-xs text-fg-subtle">
          <tr>
            <th scope="col" className="py-2 pr-3 font-medium">
              {t("case")}
            </th>
            <th scope="col" className="py-2 pr-3 text-right font-medium">
              {t("flipRate")}
            </th>
            <th scope="col" className="py-2 pr-3 text-right font-medium">
              {t("flips")}
            </th>
            <th scope="col" className="py-2 font-medium">
              {t("recent")}
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.case_id} className="border-t border-line align-top">
              <th scope="row" className="py-2.5 pr-3 font-normal">
                <Link href={casePath(row.key)} className="font-mono text-xs font-semibold text-accent hover:underline">
                  {row.key}
                </Link>
                <span className="block text-fg">{row.title}</span>
              </th>
              <td className="py-2.5 pr-3 text-right font-mono tabular-nums text-fg">{percent(row.score.flip_rate)}</td>
              <td className="py-2.5 pr-3 text-right font-mono tabular-nums text-fg-muted">
                {t("flipsOf", { flips: row.score.flips, attempts: row.score.attempts })}
              </td>
              <td className="py-2.5">
                <ol className="flex items-center gap-1" aria-label={t("recentLabel")}>
                  {row.recent.map((attempt, index) => (
                    <li
                      key={index}
                      title={`${attempt.cycle_key} · ${tStatus(attempt.status)}`}
                      className="size-3 rounded-full ring-2 ring-[var(--qa-surface)]"
                      style={{ backgroundColor: STATUS_COLORS[attempt.status] }}
                    >
                      <span className="sr-only">{`${attempt.cycle_key}: ${tStatus(attempt.status)}`}</span>
                    </li>
                  ))}
                </ol>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );

  return (
    <div className="flex flex-col gap-6">
      <Card
        title={t("title", { count: flakyCases.length })}
        description={t("hint", {
          window: flaky.window,
          threshold: percent(flaky.threshold),
          min: flaky.min_attempts,
        })}
      >
        {flakyCases.length === 0 ? <p className="text-sm text-fg-subtle">{t("none")}</p> : table(flakyCases, t("caption"))}
      </Card>
      {watch.length > 0 ? (
        <Card title={t("watchTitle")} description={t("watchHint")}>
          {table(watch, t("watchTitle"))}
        </Card>
      ) : null}
    </div>
  );
}
