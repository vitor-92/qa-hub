"use client";

import { useMemo, useState, useTransition } from "react";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Archive, ArchiveRestore, ChartColumn, Download, ListPlus, Pencil, Play, SearchX } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { SelectField } from "@/components/ui/select-field";
import { testCyclesApi, type TestCycle, type TestExecutionSummary, type TestFolder } from "@/lib/api";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { PriorityBadge } from "../test-cases/badges";

import { AddCasesDialog } from "./add-cases-dialog";
import { CycleStatusBadge, ExecutionStatusBadge } from "./badges";
import { CycleFormDialog } from "./cycle-form-dialog";
import { DefectLinks } from "./defect-links";
import { executionQuery, hasExecutionFilters, NO_FILTERS, type ExecutionFilters } from "./execution-filters";
import { failure } from "./feedback";
import { cycleHref, EXECUTION_STATUSES, executionHref, RESULT_STATUSES, type ResultStatus } from "./status";
import { StatusBar } from "./status-bar";

interface CycleViewProps {
  workspaceId: string;
  projectId: string;
  cycle: TestCycle;
  executions: readonly TestExecutionSummary[];
  filters: ExecutionFilters;
  members: readonly { id: string; name: string }[];
  folders: readonly TestFolder[];
  /** Ids of every case in the cycle, whatever the filters. */
  caseIds: readonly string[];
  /** The first execution nobody has finished, to start or continue from. */
  nextOpenId: string | null;
  canManage: boolean;
  canExecute: boolean;
}

/** A cycle: its plan and progress, and the table of its executions. */
export function CycleView({
  workspaceId,
  projectId,
  cycle,
  executions,
  filters,
  members,
  folders,
  caseIds,
  nextOpenId,
  canManage,
  canExecute,
}: CycleViewProps) {
  const t = useTranslations("testCycles.cycle");
  const tStatus = useTranslations("testCycles.enums.executionStatus");
  const format = useFormatter();
  const router = useRouter();
  const api = useMemo(() => testCyclesApi(workspaceId, projectId), [workspaceId, projectId]);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [editing, setEditing] = useState(false);
  const [adding, setAdding] = useState(false);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [bulkAssignee, setBulkAssignee] = useState("");
  const [bulkStatus, setBulkStatus] = useState<ResultStatus | "">("");
  const [busy, setBusy] = useState(false);
  const [, startNavigation] = useTransition();

  const archived = cycle.archived_at != null;
  const manage = canManage && !archived;
  const execute = canExecute && !archived;
  const selectedIds = executions.filter((row) => selected.has(row.id)).map((row) => row.id);
  const percent = (value: number) => format.number(value, { style: "percent", maximumFractionDigits: 0 });
  const when = (iso: string) => format.dateTime(new Date(iso), { dateStyle: "medium", timeStyle: "short" });
  const day = (iso: string) => format.dateTime(new Date(`${iso}T00:00:00`), { dateStyle: "medium" });

  function navigate(next: ExecutionFilters) {
    const query = executionQuery(next);
    startNavigation(() => {
      router.replace(`${cycleHref(cycle.key)}${query ? `?${query}` : ""}` as Route, { scroll: false });
    });
  }

  async function run(action: () => Promise<unknown>, success?: string) {
    setBusy(true);
    setFeedback(null);
    try {
      await action();
      if (success) {
        setFeedback({ tone: "success", message: success });
      }
      router.refresh();
      return true;
    } catch (error) {
      setFeedback(failure(error));
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function applyBulk(input: { assignee_id?: string | null; status?: ResultStatus }) {
    const ok = await run(
      () => api.bulk(cycle.id, { execution_ids: selectedIds, ...input }),
      t("bulk.done", { count: selectedIds.length }),
    );
    if (ok) {
      setSelected(new Set());
    }
  }

  const allSelected = executions.length > 0 && executions.every((row) => selected.has(row.id));
  const done = cycle.total - cycle.counts.not_run - cycle.counts.in_progress;

  return (
    <div className="flex flex-col gap-6">
      <ActionFeedback feedback={feedback} />

      <section aria-label={t("summary")} className="grid gap-4 rounded-xl border border-line bg-surface p-5 sm:p-6 lg:grid-cols-[minmax(0,1fr)_auto]">
        <div className="flex min-w-0 flex-col gap-4">
          <div className="flex flex-wrap items-center gap-2">
            <CycleStatusBadge status={cycle.status} />
            {archived ? <Badge tone="muted">{t("archived")}</Badge> : null}
            {cycle.environment ? <Badge tone="muted">{t("environment", { value: cycle.environment })}</Badge> : null}
            {cycle.build ? <Badge tone="muted">{t("build", { value: cycle.build })}</Badge> : null}
          </div>
          {cycle.description ? <p className="max-w-prose text-sm text-fg-muted">{cycle.description}</p> : null}
          <StatusBar counts={cycle.counts} legend />
          <dl className="grid grid-cols-2 gap-4 text-sm sm:grid-cols-4">
            <div>
              <dt className="text-xs text-fg-subtle">{t("stats.executions")}</dt>
              <dd className="mt-1 font-mono text-xl font-semibold tabular-nums">{format.number(cycle.total)}</dd>
            </div>
            <div>
              <dt className="text-xs text-fg-subtle">{t("stats.progress")}</dt>
              <dd className="mt-1 font-mono text-xl font-semibold tabular-nums">
                {percent(cycle.progress)}
                <span className="ml-1.5 text-xs font-normal text-fg-subtle">
                  {t("stats.done", { done, total: cycle.total })}
                </span>
              </dd>
            </div>
            <div>
              <dt className="text-xs text-fg-subtle">{t("stats.passRate")}</dt>
              <dd className="mt-1 font-mono text-xl font-semibold tabular-nums">
                {cycle.pass_rate == null ? "–" : percent(cycle.pass_rate)}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-fg-subtle">{t("stats.plan")}</dt>
              <dd className="mt-1 text-fg-muted">
                {cycle.planned_start || cycle.planned_end
                  ? `${cycle.planned_start ? day(cycle.planned_start) : "…"} – ${cycle.planned_end ? day(cycle.planned_end) : "…"}`
                  : t("noDates")}
                <span className="block text-xs text-fg-subtle">
                  {t("owner", { name: cycle.owner?.name ?? t("noOwner") })}
                </span>
              </dd>
            </div>
          </dl>
        </div>
        <div className="flex flex-wrap content-start items-start gap-2 lg:max-w-60 lg:flex-col lg:items-stretch">
          {nextOpenId && execute ? (
            <Link
              href={executionHref(cycle.key, nextOpenId)}
              className="inline-flex items-center justify-center gap-2 rounded-lg bg-accent px-4 py-2.5 text-sm font-semibold text-on-accent hover:bg-accent-hover"
            >
              <Play aria-hidden className="size-4" />
              {done === 0 ? t("actions.start") : t("actions.continue")}
            </Link>
          ) : null}
          <Link
            href={`/tests/reports?cycle=${encodeURIComponent(cycle.key)}` as Route}
            className="inline-flex items-center justify-center gap-2 rounded-lg border border-line-strong bg-surface-raised px-4 py-2.5 text-sm font-semibold text-fg hover:border-fg-subtle"
          >
            <ChartColumn aria-hidden className="size-4" />
            {t("actions.report")}
          </Link>
          <a
            href={api.exportUrl(cycle.id, "csv")}
            className="inline-flex items-center justify-center gap-2 rounded-lg border border-line-strong bg-surface-raised px-4 py-2.5 text-sm font-semibold text-fg hover:border-fg-subtle"
          >
            <Download aria-hidden className="size-4" />
            {t("actions.exportCsv")}
          </a>
          {manage ? (
            <Button variant="secondary" onClick={() => setEditing(true)}>
              <Pencil aria-hidden className="size-4" />
              {t("actions.edit")}
            </Button>
          ) : null}
          {canManage ? (
            archived ? (
              <Button variant="secondary" disabled={busy} onClick={() => void run(() => api.restoreCycle(cycle.id), t("restored"))}>
                <ArchiveRestore aria-hidden className="size-4" />
                {t("actions.restore")}
              </Button>
            ) : (
              <Button variant="ghost" disabled={busy} onClick={() => void run(() => api.archiveCycle(cycle.id), t("archivedDone"))}>
                <Archive aria-hidden className="size-4" />
                {t("actions.archive")}
              </Button>
            )
          ) : null}
        </div>
      </section>

      <section aria-labelledby="executions-heading" className="flex flex-col gap-3">
        <div className="flex flex-wrap items-end justify-between gap-3">
          <h2 id="executions-heading" className="text-base font-semibold text-fg">
            {t("executions")}
          </h2>
          <div className="flex flex-wrap items-end gap-3">
            <SelectField
              compact
              label={t("filters.status")}
              value={filters.status ?? ""}
              onChange={(event) =>
                navigate({ ...filters, status: (event.target.value || null) as ExecutionFilters["status"] })
              }
              options={[
                { value: "", label: t("filters.anyStatus") },
                ...EXECUTION_STATUSES.map((status) => ({ value: status, label: tStatus(status) })),
              ]}
            />
            <SelectField
              compact
              label={t("filters.assignee")}
              value={filters.assignee ?? ""}
              onChange={(event) => navigate({ ...filters, assignee: event.target.value || null })}
              options={[
                { value: "", label: t("filters.anyone") },
                { value: "unassigned", label: t("filters.unassigned") },
                ...members.map((member) => ({ value: member.id, label: member.name })),
              ]}
            />
            <form
              role="search"
              onSubmit={(event) => {
                event.preventDefault();
                const q = String(new FormData(event.currentTarget).get("q") ?? "").trim();
                navigate({ ...filters, q });
              }}
              className="flex flex-col gap-1.5"
            >
              <label htmlFor="execution-search" className="text-sm font-medium text-fg">
                {t("filters.search")}
              </label>
              <input
                id="execution-search"
                name="q"
                type="search"
                defaultValue={filters.q}
                placeholder={t("filters.searchPlaceholder")}
                className="w-56 rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg placeholder:text-fg-subtle hover:border-fg-subtle"
              />
            </form>
            {manage ? (
              <Button onClick={() => setAdding(true)}>
                <ListPlus aria-hidden className="size-4" />
                {t("actions.addCases")}
              </Button>
            ) : null}
          </div>
        </div>

        {(manage || execute) && selectedIds.length > 0 ? (
          <div
            role="region"
            aria-label={t("bulk.label")}
            className="flex flex-wrap items-end gap-3 rounded-xl border border-accent/40 bg-accent-soft px-4 py-3"
          >
            <p className="mr-auto self-center text-sm font-medium text-fg">{t("bulk.selected", { count: selectedIds.length })}</p>
            {manage ? (
              <div className="flex items-end gap-2">
                <SelectField
                  compact
                  label={t("bulk.assignTo")}
                  value={bulkAssignee}
                  onChange={(event) => setBulkAssignee(event.target.value)}
                  options={[
                    { value: "", label: t("bulk.choose") },
                    { value: "unassigned", label: t("filters.unassigned") },
                    ...members.map((member) => ({ value: member.id, label: member.name })),
                  ]}
                />
                <Button
                  size="sm"
                  variant="secondary"
                  className="mb-0.5"
                  disabled={busy || bulkAssignee === ""}
                  onClick={() => void applyBulk({ assignee_id: bulkAssignee === "unassigned" ? null : bulkAssignee })}
                >
                  {t("bulk.assign")}
                </Button>
              </div>
            ) : null}
            {execute ? (
              <div className="flex items-end gap-2">
                <SelectField
                  compact
                  label={t("bulk.setStatus")}
                  value={bulkStatus}
                  onChange={(event) => setBulkStatus(event.target.value as ResultStatus | "")}
                  options={[
                    { value: "", label: t("bulk.choose") },
                    ...RESULT_STATUSES.map((status) => ({ value: status, label: tStatus(status) })),
                  ]}
                />
                <Button
                  size="sm"
                  variant="secondary"
                  className="mb-0.5"
                  disabled={busy || bulkStatus === ""}
                  onClick={() => bulkStatus && void applyBulk({ status: bulkStatus })}
                >
                  {t("bulk.apply")}
                </Button>
              </div>
            ) : null}
          </div>
        ) : null}

        {executions.length === 0 ? (
          <div className="rounded-xl border border-dashed border-line-strong p-6">
            {hasExecutionFilters(filters) ? (
              <div className="flex flex-col items-start gap-4">
                <EmptyState icon={SearchX} title={t("empty.filteredTitle")} body={t("empty.filteredBody")} headingLevel="h3" />
                <Button variant="secondary" onClick={() => navigate(NO_FILTERS)}>
                  {t("empty.clear")}
                </Button>
              </div>
            ) : (
              <EmptyState
                icon={ListPlus}
                title={t("empty.title")}
                body={t(manage ? "empty.body" : "empty.bodyReadOnly")}
                headingLevel="h3"
              />
            )}
          </div>
        ) : (
          <div className="overflow-x-auto rounded-xl border border-line bg-surface">
            <table className="w-full min-w-[60rem] text-left text-sm">
              <caption className="sr-only">{t("caption", { key: cycle.key })}</caption>
              <thead className="border-b border-line text-xs text-fg-subtle">
                <tr>
                  {manage || execute ? (
                    <th scope="col" className="w-10 px-3 py-3">
                      <input
                        type="checkbox"
                        aria-label={t("table.selectAll")}
                        className="size-4 accent-[var(--qa-accent)]"
                        checked={allSelected}
                        onChange={(event) =>
                          setSelected(event.target.checked ? new Set(executions.map((row) => row.id)) : new Set())
                        }
                      />
                    </th>
                  ) : null}
                  <th scope="col" className="px-3 py-3 font-medium">
                    {t("table.case")}
                  </th>
                  <th scope="col" className="px-3 py-3 font-medium">
                    {t("table.priority")}
                  </th>
                  <th scope="col" className="px-3 py-3 font-medium">
                    {t("table.assignee")}
                  </th>
                  <th scope="col" className="px-3 py-3 font-medium">
                    {t("table.status")}
                  </th>
                  <th scope="col" className="px-3 py-3 font-medium">
                    {t("table.executed")}
                  </th>
                  <th scope="col" className="px-3 py-3 font-medium">
                    {t("table.defects")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {executions.map((row) => (
                  <tr
                    key={row.id}
                    className={
                      selected.has(row.id)
                        ? "border-b border-line bg-accent-soft last:border-b-0"
                        : "border-b border-line last:border-b-0 hover:bg-surface-raised/50"
                    }
                  >
                    {manage || execute ? (
                      <td className="px-3 py-3 align-top">
                        <input
                          type="checkbox"
                          aria-label={t("table.select", { key: row.case_key })}
                          className="size-4 accent-[var(--qa-accent)]"
                          checked={selected.has(row.id)}
                          onChange={(event) => {
                            const next = new Set(selected);
                            if (event.target.checked) {
                              next.add(row.id);
                            } else {
                              next.delete(row.id);
                            }
                            setSelected(next);
                          }}
                        />
                      </td>
                    ) : null}
                    <th scope="row" className="min-w-[20rem] px-3 py-3 text-left align-top font-normal">
                      <Link href={executionHref(cycle.key, row.id)} className="group block">
                        <span className="font-mono text-xs font-semibold text-accent group-hover:underline">
                          {row.case_key}
                        </span>
                        <span className="ml-2 font-medium text-fg group-hover:text-accent">{row.case_title}</span>
                      </Link>
                      <span className="mt-1 flex flex-wrap items-center gap-2 text-xs text-fg-subtle">
                        <span>{t("table.version", { version: row.case_version })}</span>
                        {row.latest_case_version > row.case_version ? (
                          <Badge tone="warning">{t("table.newerVersion", { version: row.latest_case_version })}</Badge>
                        ) : null}
                        {row.attempts > 1 ? <span>{t("table.attempts", { count: row.attempts })}</span> : null}
                      </span>
                    </th>
                    <td className="px-3 py-3 align-top">
                      <PriorityBadge priority={row.case_priority} />
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 align-top text-fg-muted">
                      {row.assignee?.name ?? t("table.unassigned")}
                    </td>
                    <td className="px-3 py-3 align-top">
                      <ExecutionStatusBadge status={row.status} />
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 align-top text-fg-muted">
                      {row.executed_at ? (
                        <>
                          <span className="block">{row.executed_by?.name ?? "–"}</span>
                          <span className="block text-xs text-fg-subtle">{when(row.executed_at)}</span>
                        </>
                      ) : (
                        "–"
                      )}
                    </td>
                    <td className="px-3 py-3 align-top">
                      <DefectLinks defects={row.defects} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {manage ? (
        <>
          <CycleFormDialog
            open={editing}
            onClose={() => setEditing(false)}
            api={api}
            members={members}
            cycle={cycle}
            onSaved={() => {
              setEditing(false);
              setFeedback({ tone: "success", message: t("saved") });
              router.refresh();
            }}
          />
          <AddCasesDialog
            open={adding}
            onClose={() => setAdding(false)}
            workspaceId={workspaceId}
            projectId={projectId}
            cycleRef={cycle.id}
            api={api}
            folders={folders}
            inCycle={new Set(caseIds)}
            onAdded={(result) => {
              setAdding(false);
              setFeedback({
                tone: "success",
                message: t("added", { added: result.added, skipped: result.already_in_cycle }),
              });
              router.refresh();
            }}
          />
        </>
      ) : null}
    </div>
  );
}
