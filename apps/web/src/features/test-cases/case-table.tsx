"use client";

import type { Route } from "next";
import Link from "next/link";
import { ArrowDown, ArrowUp, ArrowUpDown } from "lucide-react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { AiBadge } from "@/features/agents/ai-badge";
import type { TestCaseSummary } from "@/lib/api";

import { PriorityBadge, StatusBadge } from "./badges";
import { casePath } from "./case-key";
import { effectiveOrder, type CaseFilters } from "./filters";
import type { SortField } from "./options";

export interface CaseRow extends TestCaseSummary {
  /** Last change, already formatted for the user's locale. */
  updatedLabel: string;
}

interface CaseTableProps {
  rows: readonly CaseRow[];
  filters: CaseFilters;
  /** `null` hides the selection column, for people who cannot change cases. */
  selection: { selected: ReadonlySet<string>; onChange: (selected: Set<string>) => void } | null;
  onSort: (field: SortField) => void;
  labelHref: (label: string) => string;
}

export function CaseTable({ rows, filters, selection, onSort, labelHref }: CaseTableProps) {
  const t = useTranslations("testCases.table");
  const tEnums = useTranslations("testCases.enums");

  const allSelected = selection !== null && rows.length > 0 && rows.every((row) => selection.selected.has(row.id));
  const someSelected = selection !== null && rows.some((row) => selection.selected.has(row.id));

  function sortHeader(field: SortField, label: string) {
    const isSorted = filters.sort === field;
    const order = isSorted ? effectiveOrder(filters) : null;
    const Icon = order === "asc" ? ArrowUp : order === "desc" ? ArrowDown : ArrowUpDown;
    return (
      <th
        scope="col"
        aria-sort={order === "asc" ? "ascending" : order === "desc" ? "descending" : undefined}
        className="px-3 py-3 font-medium"
      >
        <button
          type="button"
          onClick={() => onSort(field)}
          className="inline-flex items-center gap-1 rounded hover:text-fg"
          aria-label={t("sortBy", { column: label })}
        >
          {label}
          <Icon aria-hidden className={isSorted ? "size-3.5 text-accent" : "size-3.5 opacity-60"} />
        </button>
      </th>
    );
  }

  return (
    <div className="overflow-x-auto rounded-xl border border-line bg-surface">
      <table className="w-full min-w-[52rem] text-left text-sm">
        <caption className="sr-only">{t("caption")}</caption>
        <thead className="border-b border-line text-xs text-fg-subtle">
          <tr>
            {selection ? (
              <th scope="col" className="w-10 px-3 py-3">
                <input
                  type="checkbox"
                  aria-label={t("selectAll")}
                  className="size-4 accent-[var(--qa-accent)]"
                  checked={allSelected}
                  ref={(node) => {
                    if (node) {
                      node.indeterminate = someSelected && !allSelected;
                    }
                  }}
                  onChange={(event) => {
                    const next = new Set(selection.selected);
                    for (const row of rows) {
                      if (event.target.checked) {
                        next.add(row.id);
                      } else {
                        next.delete(row.id);
                      }
                    }
                    selection.onChange(next);
                  }}
                />
              </th>
            ) : null}
            {sortHeader("key", t("columns.key"))}
            {sortHeader("title", t("columns.title"))}
            {sortHeader("priority", t("columns.priority"))}
            {sortHeader("status", t("columns.status"))}
            <th scope="col" className="px-3 py-3 font-medium">
              {t("columns.type")}
            </th>
            <th scope="col" className="px-3 py-3 font-medium">
              {t("columns.owner")}
            </th>
            {sortHeader("updated_at", t("columns.updated"))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => {
            const isSelected = selection?.selected.has(row.id) ?? false;
            return (
              <tr
                key={row.id}
                className={
                  isSelected
                    ? "border-b border-line bg-accent-soft last:border-b-0"
                    : "border-b border-line last:border-b-0 hover:bg-surface-raised/50"
                }
              >
                {selection ? (
                  <td className="px-3 py-3 align-top">
                    <input
                      type="checkbox"
                      aria-label={t("select", { key: row.key })}
                      className="size-4 accent-[var(--qa-accent)]"
                      checked={isSelected}
                      onChange={(event) => {
                        const next = new Set(selection.selected);
                        if (event.target.checked) {
                          next.add(row.id);
                        } else {
                          next.delete(row.id);
                        }
                        selection.onChange(next);
                      }}
                    />
                  </td>
                ) : null}
                <td className="whitespace-nowrap px-3 py-3 align-top font-mono text-xs font-semibold">
                  <Link href={casePath(row.key)} className="text-accent hover:underline">
                    {row.key}
                  </Link>
                </td>
                <th scope="row" className="min-w-[18rem] px-3 py-3 text-left align-top font-normal">
                  <Link href={casePath(row.key)} className="font-medium text-fg hover:text-accent">
                    {row.title}
                  </Link>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5">
                    <AiBadge source={row.source} />
                    {row.archived_at ? <Badge tone="muted">{t("archived")}</Badge> : null}
                    {row.labels.map((label) => (
                      <Link
                        key={label}
                        href={labelHref(label) as Route}
                        aria-label={t("filterByLabel", { label })}
                        className="rounded border border-line px-1.5 py-px font-mono text-[0.6875rem] text-fg-muted hover:border-fg-subtle hover:text-fg"
                      >
                        {label}
                      </Link>
                    ))}
                    <span className="text-xs text-fg-subtle">{t("steps", { count: row.step_count })}</span>
                  </div>
                </th>
                <td className="px-3 py-3 align-top">
                  <PriorityBadge priority={row.priority} />
                </td>
                <td className="px-3 py-3 align-top">
                  <StatusBadge status={row.status} />
                </td>
                <td className="whitespace-nowrap px-3 py-3 align-top">
                  <span className="block text-fg-muted">{tEnums(`type.${row.type}`)}</span>
                  <span className="block text-xs text-fg-subtle">{tEnums(`automation.${row.automation}`)}</span>
                </td>
                <td className="whitespace-nowrap px-3 py-3 align-top text-fg-muted">
                  {row.owner?.name ?? t("noOwner")}
                </td>
                <td className="whitespace-nowrap px-3 py-3 align-top text-fg-muted">{row.updatedLabel}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
