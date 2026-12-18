"use client";

import { useEffect, useMemo, useState } from "react";
import { Folder, FolderOpen, Inbox, Layers } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import { cn } from "@/lib/cn";
import {
  testLibraryApi,
  type AddCasesResult,
  type Priority,
  type Status,
  type TestCaseSummary,
  type TestCyclesApi,
  type TestFolder,
} from "@/lib/api";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { PriorityBadge } from "../test-cases/badges";
import { DEFAULT_FILTERS, toApiQuery, type CaseFilters } from "../test-cases/filters";
import { buildFolderTree, flattenFolderTree } from "../test-cases/folder-tree";
import { PRIORITIES, STATUSES } from "../test-cases/options";

import { failure } from "./feedback";

const PAGE = 100;

interface AddCasesDialogProps {
  open: boolean;
  onClose: () => void;
  workspaceId: string;
  projectId: string;
  cycleRef: string;
  api: TestCyclesApi;
  folders: readonly TestFolder[];
  /** Cases already in the cycle, shown as such. */
  inCycle: ReadonlySet<string>;
  onAdded: (result: AddCasesResult) => void;
}

/**
 * Picks cases for a cycle: browse a folder (with its subfolders), narrow by
 * priority, status or text, then add the checked cases or everything that
 * matches.
 */
export function AddCasesDialog({
  open,
  onClose,
  workspaceId,
  projectId,
  cycleRef,
  api,
  folders,
  inCycle,
  onAdded,
}: AddCasesDialogProps) {
  const t = useTranslations("testCycles.addCases");
  const tEnums = useTranslations("testCases.enums");
  const format = useFormatter();
  const library = useMemo(() => testLibraryApi(workspaceId, projectId), [workspaceId, projectId]);
  const tree = useMemo(() => flattenFolderTree(buildFolderTree(folders)), [folders]);

  const [filters, setFilters] = useState<CaseFilters>({ ...DEFAULT_FILTERS, sort: "key" });
  const [rows, setRows] = useState<TestCaseSummary[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [checked, setChecked] = useState<ReadonlySet<string>>(new Set());
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      setLoading(true);
      library
        .cases(toApiQuery(filters, PAGE))
        .then((page) => {
          if (!controller.signal.aborted) {
            setRows(page.items);
            setTotal(page.total);
          }
        })
        .catch((error: unknown) => {
          if (!controller.signal.aborted) {
            setFeedback(failure(error));
          }
        })
        .finally(() => {
          if (!controller.signal.aborted) {
            setLoading(false);
          }
        });
    }, 200);
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [open, filters, library]);

  const change = (next: Partial<CaseFilters>) => setFilters((current) => ({ ...current, ...next }));
  const addable = rows.filter((row) => !inCycle.has(row.id));

  async function add(mode: "checked" | "matching") {
    setSaving(true);
    setFeedback(null);
    try {
      const result =
        mode === "checked"
          ? await api.addCases(cycleRef, { case_ids: [...checked] })
          : await api.addCases(cycleRef, {
              filter: {
                folder_id: filters.folder,
                include_subfolders: filters.includeSubfolders,
                statuses: filters.statuses,
                priorities: filters.priorities,
                q: filters.q || null,
              },
            });
      setChecked(new Set());
      onAdded(result);
    } catch (error) {
      setFeedback(failure(error));
    } finally {
      setSaving(false);
    }
  }

  const folderButton = (id: string | null, label: string, depth: number, Icon: typeof Folder, count?: number) => {
    const selected = filters.folder === id;
    return (
      <li key={id ?? "all"}>
        <button
          type="button"
          aria-pressed={selected}
          onClick={() => change({ folder: id })}
          className={cn(
            "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm",
            selected ? "bg-accent-soft text-fg" : "text-fg-muted hover:bg-surface-raised hover:text-fg",
          )}
          style={{ paddingLeft: `${0.5 + depth * 0.875}rem` }}
        >
          <Icon aria-hidden className="size-4 shrink-0" />
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {count !== undefined ? <span className="font-mono text-xs text-fg-subtle">{count}</span> : null}
        </button>
      </li>
    );
  };

  return (
    <Dialog open={open} onClose={onClose} title={t("title")} description={t("description")} size="wide">
      <div className="flex flex-col gap-4">
        <ActionFeedback feedback={feedback} />
        <div className="grid gap-4 md:grid-cols-[13rem_minmax(0,1fr)]">
          <nav aria-label={t("folders")} className="max-h-80 overflow-y-auto rounded-lg border border-line p-1.5">
            <ul className="flex flex-col gap-0.5">
              {folderButton(null, t("allCases"), 0, Layers)}
              {folderButton("root", t("noFolder"), 0, Inbox)}
              {tree.map((node) =>
                folderButton(
                  node.folder.id,
                  node.folder.name,
                  node.depth,
                  filters.folder === node.folder.id ? FolderOpen : Folder,
                  node.totalCases,
                ),
              )}
            </ul>
          </nav>

          <div className="flex min-w-0 flex-col gap-3">
            <div className="grid gap-3 sm:grid-cols-3">
              <div className="flex flex-col gap-1.5 sm:col-span-3">
                <label htmlFor="add-cases-search" className="text-sm font-medium text-fg">
                  {t("search")}
                </label>
                <input
                  id="add-cases-search"
                  type="search"
                  value={filters.q}
                  onChange={(event) => change({ q: event.target.value })}
                  placeholder={t("searchPlaceholder")}
                  className="w-full rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg placeholder:text-fg-subtle hover:border-fg-subtle"
                />
              </div>
              <SelectField
                compact
                label={t("priority")}
                value={filters.priorities[0] ?? ""}
                onChange={(event) => change({ priorities: event.target.value ? [event.target.value as Priority] : [] })}
                options={[
                  { value: "", label: t("any") },
                  ...PRIORITIES.map((priority) => ({ value: priority, label: tEnums(`priority.${priority}`) })),
                ]}
              />
              <SelectField
                compact
                label={t("status")}
                value={filters.statuses[0] ?? ""}
                onChange={(event) => change({ statuses: event.target.value ? [event.target.value as Status] : [] })}
                options={[
                  { value: "", label: t("any") },
                  ...STATUSES.map((status) => ({ value: status, label: tEnums(`status.${status}`) })),
                ]}
              />
              <label className="flex items-end gap-2 pb-2 text-sm text-fg-muted">
                <input
                  type="checkbox"
                  className="size-4 accent-[var(--qa-accent)]"
                  checked={filters.includeSubfolders}
                  disabled={filters.folder === null || filters.folder === "root"}
                  onChange={(event) => change({ includeSubfolders: event.target.checked })}
                />
                {t("includeSubfolders")}
              </label>
            </div>

            <div aria-busy={loading} className="max-h-72 overflow-y-auto rounded-lg border border-line">
              {rows.length === 0 ? (
                <p className="p-4 text-sm text-fg-muted">{loading ? t("loading") : t("noMatches")}</p>
              ) : (
                <ul className="divide-y divide-line">
                  {rows.map((row) => {
                    const already = inCycle.has(row.id);
                    return (
                      <li key={row.id}>
                        <label
                          className={cn(
                            "flex items-start gap-3 px-3 py-2 text-sm",
                            already ? "opacity-60" : "cursor-pointer hover:bg-surface-raised/60",
                          )}
                        >
                          <input
                            type="checkbox"
                            className="mt-0.5 size-4 accent-[var(--qa-accent)]"
                            disabled={already}
                            checked={already || checked.has(row.id)}
                            onChange={(event) => {
                              const next = new Set(checked);
                              if (event.target.checked) {
                                next.add(row.id);
                              } else {
                                next.delete(row.id);
                              }
                              setChecked(next);
                            }}
                          />
                          <span className="font-mono text-xs font-semibold text-accent">{row.key}</span>
                          <span className="min-w-0 flex-1 text-fg">{row.title}</span>
                          {already ? <span className="text-xs text-fg-subtle">{t("alreadyIn")}</span> : null}
                          <PriorityBadge priority={row.priority} />
                        </label>
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-fg-subtle">
              <span>{t("matching", { count: total, shown: rows.length })}</span>
              {addable.length > 0 ? (
                <button
                  type="button"
                  className="text-accent hover:underline"
                  onClick={() => setChecked(new Set(addable.map((row) => row.id)))}
                >
                  {t("checkAll", { count: addable.length })}
                </button>
              ) : null}
            </div>
          </div>
        </div>

        <div className="flex flex-wrap justify-end gap-3">
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button variant="secondary" disabled={saving || total === 0} onClick={() => void add("matching")}>
            {t("addMatching", { count: format.number(total) })}
          </Button>
          <Button disabled={saving || checked.size === 0} onClick={() => void add("checked")}>
            {t("addChecked", { count: checked.size })}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
