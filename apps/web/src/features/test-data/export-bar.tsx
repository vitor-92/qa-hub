"use client";

import { useId, useState } from "react";
import { Download } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { testDataApi, type ExportFormat, type GenerateInput, type GenerateResult } from "@/lib/api/test-data";

import { useAnnounce } from "./announcer";
import { describeTestDataError, type TestDataErrorKey } from "./errors";
import { exportFileName, isValidTableName } from "./values";

const FORMATS: readonly ExportFormat[] = ["csv", "json", "sql"];

interface ExportBarProps {
  /** The request and response of the batch on screen. */
  input: GenerateInput;
  result: GenerateResult;
}

/** Saves a Blob through a temporary link, which is how a browser downloads generated content. */
function saveBlob(blob: Blob, fileName: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = fileName;
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/**
 * Downloads the batch on screen as a file. The request repeats the batch's
 * seed and reference date, so the file holds exactly the items shown.
 */
export function ExportBar({ input, result }: ExportBarProps) {
  const t = useTranslations("testData");
  const announce = useAnnounce();
  const [table, setTable] = useState<string>(input.kind);
  const [tableError, setTableError] = useState(false);
  const [busy, setBusy] = useState<ExportFormat | null>(null);
  const [error, setError] = useState<TestDataErrorKey | null>(null);
  const tableId = useId();

  async function download(format: ExportFormat) {
    if (format === "sql" && !isValidTableName(table)) {
      setTableError(true);
      document.getElementById(tableId)?.focus();
      return;
    }
    setTableError(false);
    setError(null);
    setBusy(format);
    try {
      const blob = await testDataApi.exportFile(
        { ...input, seed: result.seed, options: { ...input.options, reference_date: result.reference_date } },
        format,
        format === "sql" ? table.trim() : undefined,
      );
      const fileName = exportFileName(result.kind, result.items.length, result.seed, format);
      saveBlob(blob, fileName);
      announce(t("announce.downloaded", { file: fileName }));
    } catch (caught) {
      setError(describeTestDataError(caught));
    } finally {
      setBusy(null);
    }
  }

  return (
    <section aria-labelledby={`${tableId}-title`} className="flex flex-col gap-3 border-t border-line pt-4">
      <h3 id={`${tableId}-title`} className="text-sm font-semibold text-fg">
        {t("export.title")}
      </h3>
      <div className="flex flex-wrap items-end gap-3">
        <div className="flex gap-2">
          {FORMATS.map((format) => (
            <Button
              key={format}
              variant="secondary"
              size="sm"
              disabled={busy !== null}
              aria-label={t("export.download", { format: t(`export.${format}`) })}
              onClick={() => download(format)}
            >
              <Download aria-hidden className="size-3.5" />
              {t(`export.${format}`)}
            </Button>
          ))}
        </div>
        <div className="flex min-w-48 flex-1 flex-col gap-1">
          <label htmlFor={tableId} className="text-xs font-medium text-fg-muted">
            {t("export.table")}
          </label>
          <input
            id={tableId}
            value={table}
            onChange={(event) => setTable(event.target.value)}
            autoComplete="off"
            spellCheck={false}
            aria-invalid={tableError ? true : undefined}
            aria-describedby={`${tableId}-hint`}
            className={
              "w-full max-w-xs rounded-lg border bg-canvas px-2.5 py-1.5 font-mono text-xs text-fg " +
              (tableError ? "border-danger" : "border-line-strong hover:border-fg-subtle")
            }
          />
          <p id={`${tableId}-hint`} className={tableError ? "text-xs text-danger" : "text-xs text-fg-subtle"}>
            {tableError ? t("export.tableInvalid") : t("export.tableHint")}
          </p>
        </div>
      </div>
      {error ? <Alert tone="danger">{t(`errors.${error}`)}</Alert> : null}
    </section>
  );
}
