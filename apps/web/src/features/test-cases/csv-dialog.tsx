"use client";

import { useId, useState, useTransition, type ChangeEvent } from "react";
import { Download, FileUp } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import type { ImportReport, TestLibraryApi } from "@/lib/api";

import { describeActionError, type ActionErrorDescription } from "../settings/action-error";
import { ActionFeedback } from "../settings/action-feedback";

import { IMPORT_MAX_BYTES } from "./options";

interface CsvDialogProps {
  open: boolean;
  onClose: () => void;
  api: TestLibraryApi;
  canWrite: boolean;
  /** Query string of the current filters, so the export holds what the list shows. */
  exportQuery: string;
  matching: number;
  onImported: (report: ImportReport) => void;
}

/**
 * Exports the filtered cases as CSV and imports a CSV file: a dry run first
 * shows what would change or every problem found, then the import applies it
 * all at once.
 */
export function CsvDialog({ open, onClose, api, canWrite, exportQuery, matching, onImported }: CsvDialogProps) {
  const t = useTranslations("testCases.csv");
  const fileId = useId();
  const [file, setFile] = useState<{ name: string; content: string } | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [error, setError] = useState<ActionErrorDescription | null>(null);
  const [pending, startTransition] = useTransition();

  function reset() {
    setFile(null);
    setReport(null);
    setProblem(null);
    setError(null);
  }

  function close() {
    reset();
    onClose();
  }

  async function handleFile(event: ChangeEvent<HTMLInputElement>) {
    reset();
    const chosen = event.target.files?.[0];
    if (!chosen) {
      return;
    }
    if (chosen.size > IMPORT_MAX_BYTES) {
      setProblem(t("tooLarge"));
      return;
    }
    setFile({ name: chosen.name, content: await chosen.text() });
  }

  function send(dryRun: boolean) {
    if (!file) {
      return;
    }
    setError(null);
    startTransition(async () => {
      try {
        const result = await api.importCsv(file.content, dryRun);
        if (!dryRun && result.applied) {
          reset();
          onImported(result);
          return;
        }
        setReport(result);
      } catch (cause) {
        setError(describeActionError(cause));
      }
    });
  }

  const canApply = report !== null && report.errors.length === 0 && report.created + report.updated > 0;

  return (
    <Dialog open={open} onClose={close} title={t("title")} description={t("description")} size="wide">
      <section aria-labelledby={`${fileId}-export`} className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h3 id={`${fileId}-export`} className="text-sm font-semibold text-fg">
            {t("exportTitle")}
          </h3>
          <p className="mt-1 text-sm text-fg-muted">{t("exportBody", { count: matching })}</p>
        </div>
        <a
          href={api.exportUrl(exportQuery)}
          download
          className="inline-flex items-center gap-2 rounded-lg border border-line-strong bg-surface-raised px-4 py-2.5 text-sm font-semibold text-fg transition-colors hover:border-fg-subtle"
        >
          <Download aria-hidden className="size-4" />
          {t("exportAction")}
        </a>
      </section>

      {canWrite ? (
        <>
          <hr className="my-5 border-line" />
          <section aria-labelledby={`${fileId}-import`} className="flex flex-col gap-4">
            <div>
              <h3 id={`${fileId}-import`} className="text-sm font-semibold text-fg">
                {t("importTitle")}
              </h3>
              <p className="mt-1 text-sm text-fg-muted">{t("importBody")}</p>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label
                htmlFor={fileId}
                className="inline-flex cursor-pointer items-center gap-2 rounded-lg border border-dashed border-line-strong px-4 py-2.5 text-sm text-fg hover:border-fg-subtle focus-within:outline-2 focus-within:outline-accent"
              >
                <FileUp aria-hidden className="size-4" />
                {t("chooseFile")}
                <input id={fileId} type="file" accept=".csv,text/csv" onChange={handleFile} className="sr-only" />
              </label>
              {file ? <span className="max-w-56 truncate font-mono text-xs text-fg-muted">{file.name}</span> : null}
              <Button variant="secondary" disabled={!file || pending} onClick={() => send(true)}>
                {pending && !report ? t("checking") : t("check")}
              </Button>
            </div>

            {problem ? <Alert tone="danger">{problem}</Alert> : null}
            <ActionFeedback feedback={error ? { tone: "danger", error } : null} />
            {report ? <ImportPreview report={report} /> : null}

            <div className="flex flex-wrap justify-end gap-3">
              <Button variant="secondary" onClick={close}>
                {t("close")}
              </Button>
              {canApply ? (
                <Button disabled={pending} onClick={() => send(false)}>
                  {pending ? t("importing") : t("importAction", { count: report.created + report.updated })}
                </Button>
              ) : null}
            </div>
          </section>
        </>
      ) : (
        <div className="mt-5 flex justify-end">
          <Button variant="secondary" onClick={close}>
            {t("close")}
          </Button>
        </div>
      )}
    </Dialog>
  );
}

function ImportPreview({ report }: { report: ImportReport }) {
  const t = useTranslations("testCases.csv");

  if (report.errors.length > 0) {
    return (
      <div className="flex flex-col gap-3">
        <Alert tone="danger">{t("errorsSummary", { count: report.errors.length })}</Alert>
        <div className="max-h-64 overflow-auto rounded-lg border border-line">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">{t("errorsCaption")}</caption>
            <thead className="sticky top-0 border-b border-line bg-surface text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.row")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.column")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.problem")}
                </th>
              </tr>
            </thead>
            <tbody>
              {report.errors.map((error, index) => (
                <tr key={`${error.row}-${index}`} className="border-b border-line last:border-b-0">
                  <td className="px-3 py-2 font-mono text-xs">{error.row}</td>
                  <td className="px-3 py-2 text-fg-muted">{error.column ?? "—"}</td>
                  <td className="px-3 py-2">{error.message}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <p role="status" className="text-sm text-fg">
        {t("summary", {
          created: report.created,
          updated: report.updated,
          unchanged: report.unchanged,
          folders: report.folders_created.length,
        })}
      </p>
      {report.rows.length > 0 ? (
        <div className="max-h-64 overflow-auto rounded-lg border border-line">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">{t("rowsCaption")}</caption>
            <thead className="sticky top-0 border-b border-line bg-surface text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.row")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.action")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.key")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.title")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.folder")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {t("columns.steps")}
                </th>
              </tr>
            </thead>
            <tbody>
              {report.rows.map((row) => (
                <tr key={row.row} className="border-b border-line last:border-b-0">
                  <td className="px-3 py-2 font-mono text-xs">{row.row}</td>
                  <td className="px-3 py-2">
                    <Badge tone={row.action === "create" ? "success" : row.action === "update" ? "accent" : "muted"}>
                      {t(`actions.${row.action}`)}
                    </Badge>
                  </td>
                  <td className="px-3 py-2 font-mono text-xs">{row.key ?? "—"}</td>
                  <td className="max-w-56 truncate px-3 py-2" title={row.title}>
                    {row.title}
                  </td>
                  <td className="max-w-40 truncate px-3 py-2 text-fg-muted" title={row.folder}>
                    {row.folder || "—"}
                  </td>
                  <td className="px-3 py-2 font-mono text-xs">{row.steps}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}
    </div>
  );
}
