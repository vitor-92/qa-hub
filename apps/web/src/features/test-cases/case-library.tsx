"use client";

import { useMemo, useOptimistic, useState, useTransition } from "react";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { FileSpreadsheet, ListChecks, Plus, SearchX } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { testLibraryApi, type TestFolder } from "@/lib/api";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";

import { BulkEditDialog } from "./bulk-edit-dialog";
import { CaseFiltersBar } from "./case-filters-bar";
import { CaseTable, type CaseRow } from "./case-table";
import { CsvDialog } from "./csv-dialog";
import {
  clearFilters,
  hasActiveFilters,
  toExportQuery,
  toSearchParams,
  toggleSort,
  withFilters,
  type CaseFilters,
} from "./filters";
import { FolderPanel } from "./folder-panel";

interface CaseLibraryProps {
  workspaceId: string;
  projectId: string;
  folders: TestFolder[];
  members: { id: string; name: string }[];
  filters: CaseFilters;
  rows: CaseRow[];
  total: number;
  perPage: number;
  canWrite: boolean;
}

function libraryHref(filters: CaseFilters): Route {
  const query = toSearchParams(filters).toString();
  return (query ? `/tests/cases?${query}` : "/tests/cases") as Route;
}

/** The case library: folder tree, filters, the case table with bulk actions, and CSV import and export. */
export function CaseLibrary({
  workspaceId,
  projectId,
  folders,
  members,
  filters: loadedFilters,
  rows,
  total,
  perPage,
  canWrite,
}: CaseLibraryProps) {
  const t = useTranslations("testCases");
  const router = useRouter();
  const api = useMemo(() => testLibraryApi(workspaceId, projectId), [workspaceId, projectId]);
  // Controls show a change at once, while the list for it loads.
  const [filters, setOptimisticFilters] = useOptimistic(loadedFilters);
  const [, startNavigation] = useTransition();
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [bulkOpen, setBulkOpen] = useState(0);
  const [csvOpen, setCsvOpen] = useState(false);

  // Only cases on the current page can stay selected.
  const selectedIds = rows.filter((row) => selected.has(row.id)).map((row) => row.id);

  function navigate(next: CaseFilters) {
    setFeedback(null);
    startNavigation(() => {
      setOptimisticFilters(next);
      router.replace(libraryHref(next), { scroll: false });
    });
  }

  function done(next: Feedback) {
    setFeedback(next);
    if (next?.tone === "success") {
      router.refresh();
    }
  }

  const pages = Math.max(1, Math.ceil(total / perPage));
  const from = total === 0 ? 0 : (filters.page - 1) * perPage + 1;
  const to = Math.min(total, filters.page * perPage);
  const newCaseHref = (
    filters.folder && filters.folder !== "root" ? `/tests/cases/new?folder=${filters.folder}` : "/tests/cases/new"
  ) as Route;
  const isEmptyLibrary = total === 0 && !hasActiveFilters(filters) && filters.folder === null && folders.length === 0;

  return (
    <div className="flex flex-col gap-4">
      <ActionFeedback feedback={feedback} />

      <div className="grid gap-6 lg:grid-cols-[15rem_minmax(0,1fr)]">
        <aside className="lg:sticky lg:top-6 lg:self-start">
          <FolderPanel
            api={api}
            folders={folders}
            selected={filters.folder}
            canWrite={canWrite}
            hrefFor={(folder) => libraryHref(withFilters(filters, { folder }))}
            onChanged={(next, deletedFolderId) => {
              if (deletedFolderId && filters.folder === deletedFolderId) {
                setFeedback(next);
                router.replace(libraryHref(withFilters(filters, { folder: null })), { scroll: false });
                router.refresh();
              } else {
                done(next);
              }
            }}
          />
        </aside>

        <div className="flex min-w-0 flex-col gap-4">
          <CaseFiltersBar
            filters={filters}
            members={members}
            onChange={navigate}
            actions={
              <>
                <Button variant="secondary" onClick={() => setCsvOpen(true)}>
                  <FileSpreadsheet aria-hidden className="size-4" />
                  {t("toolbar.importExport")}
                </Button>
                {canWrite ? (
                  <Link
                    href={newCaseHref}
                    className="inline-flex items-center gap-2 rounded-lg bg-accent px-4 py-2.5 text-sm font-semibold text-on-accent transition-colors hover:bg-accent-hover"
                  >
                    <Plus aria-hidden className="size-4" />
                    {t("toolbar.newCase")}
                  </Link>
                ) : null}
              </>
            }
          />

          {canWrite && selectedIds.length > 0 ? (
            <div
              role="region"
              aria-label={t("bulk.label")}
              className="flex flex-wrap items-center gap-3 rounded-xl border border-accent/40 bg-accent-soft px-4 py-2.5"
            >
              <p className="text-sm font-medium text-fg">{t("bulk.selected", { count: selectedIds.length })}</p>
              <Button size="sm" onClick={() => setBulkOpen((count) => count + 1)}>
                {t("bulk.edit")}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setSelected(new Set())}>
                {t("bulk.clear")}
              </Button>
            </div>
          ) : null}

          {rows.length === 0 ? (
            <div className="rounded-xl border border-dashed border-line-strong p-6 sm:p-8">
              {isEmptyLibrary ? (
                <EmptyState
                  icon={ListChecks}
                  title={t("empty.libraryTitle")}
                  body={t(canWrite ? "empty.libraryBody" : "empty.libraryBodyReadOnly")}
                />
              ) : hasActiveFilters(filters) ? (
                <div className="flex flex-col items-start gap-4">
                  <EmptyState icon={SearchX} title={t("empty.filteredTitle")} body={t("empty.filteredBody")} />
                  <Button variant="secondary" onClick={() => navigate(clearFilters(filters))}>
                    {t("filters.clear")}
                  </Button>
                </div>
              ) : (
                <EmptyState
                  icon={ListChecks}
                  title={t("empty.folderTitle")}
                  body={t(canWrite ? "empty.folderBody" : "empty.folderBodyReadOnly")}
                />
              )}
            </div>
          ) : (
            <CaseTable
              rows={rows}
              filters={filters}
              selection={canWrite ? { selected, onChange: setSelected } : null}
              onSort={(field) => navigate(toggleSort(filters, field))}
              labelHref={(label) => libraryHref(withFilters(filters, { label }))}
            />
          )}

          {total > 0 ? (
            <nav
              aria-label={t("pagination.label")}
              className="flex flex-wrap items-center justify-between gap-3 text-sm"
            >
              <p className="text-fg-muted">{t("pagination.summary", { from, to, total })}</p>
              <div className="flex items-center gap-2">
                <PageLink
                  href={filters.page > 1 ? libraryHref({ ...filters, page: filters.page - 1 }) : null}
                  label={t("pagination.previous")}
                />
                <span className="px-2 text-fg-muted">{t("pagination.page", { page: filters.page, pages })}</span>
                <PageLink
                  href={filters.page < pages ? libraryHref({ ...filters, page: filters.page + 1 }) : null}
                  label={t("pagination.next")}
                />
              </div>
            </nav>
          ) : null}
        </div>
      </div>

      {canWrite ? (
        <BulkEditDialog
          // A fresh form each time it opens.
          key={bulkOpen}
          open={bulkOpen > 0}
          onClose={() => setBulkOpen(0)}
          api={api}
          folders={folders}
          caseIds={selectedIds}
          onDone={(updated) => {
            setBulkOpen(0);
            setSelected(new Set());
            done({ tone: "success", message: t("bulk.done", { count: updated }) });
          }}
        />
      ) : null}

      <CsvDialog
        open={csvOpen}
        onClose={() => setCsvOpen(false)}
        api={api}
        canWrite={canWrite}
        exportQuery={toExportQuery(filters)}
        matching={total}
        onImported={(report) => {
          setCsvOpen(false);
          done({
            tone: "success",
            message: t("csv.imported", {
              created: report.created,
              updated: report.updated,
              folders: report.folders_created.length,
            }),
          });
        }}
      />
    </div>
  );
}

function PageLink({ href, label }: { href: Route | null; label: string }) {
  const className = "rounded-lg border border-line-strong px-3 py-1.5 font-medium";
  if (href === null) {
    return (
      <span aria-disabled="true" className={`${className} text-fg-subtle opacity-60`}>
        {label}
      </span>
    );
  }
  return (
    <Link href={href} scroll={false} className={`${className} text-fg hover:border-fg-subtle`}>
      {label}
    </Link>
  );
}
