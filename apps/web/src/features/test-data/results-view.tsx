"use client";

import { useId, useState } from "react";
import { Braces, LayoutGrid, Table2, type LucideIcon } from "lucide-react";
import { useTranslations } from "next-intl";

import type { GeneratedItem, KindInfo } from "@/lib/api/test-data";
import { cn } from "@/lib/cn";

import { CopyButton } from "./copy-button";
import { useLabels } from "./use-labels";
import { flattenRecord, recordTitle } from "./values";

/** Items rendered on the page; the rest are still copied and exported. */
export const DISPLAY_LIMIT = 100;

type RecordView = "cards" | "table" | "json";

const VIEWS: readonly { id: RecordView; icon: LucideIcon }[] = [
  { id: "cards", icon: LayoutGrid },
  { id: "table", icon: Table2 },
  { id: "json", icon: Braces },
];

interface ResultsViewProps {
  kind: KindInfo;
  items: readonly GeneratedItem[];
}

/** A list of copyable values for documents; cards, a table or JSON for records. */
export function ResultsView({ kind, items }: ResultsViewProps) {
  const t = useTranslations("testData");
  const [view, setView] = useState<RecordView>("cards");
  const shown = items.slice(0, DISPLAY_LIMIT);

  return (
    <div className="flex flex-col gap-3">
      {kind.output === "record" ? (
        <div role="group" aria-label={t("results.views.label")} className="flex gap-1 self-start rounded-lg border border-line p-0.5">
          {VIEWS.map(({ id, icon: Icon }) => (
            <button
              key={id}
              type="button"
              aria-pressed={view === id}
              onClick={() => setView(id)}
              className={cn(
                "inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors",
                view === id ? "bg-accent-soft text-fg" : "text-fg-muted hover:text-fg",
              )}
            >
              <Icon aria-hidden className="size-3.5" />
              {t(`results.views.${id}`)}
            </button>
          ))}
        </div>
      ) : null}

      {kind.output === "text" ? (
        <TextList items={shown as string[]} />
      ) : view === "cards" ? (
        <RecordCards items={shown} />
      ) : view === "table" ? (
        <RecordTable kind={kind} items={shown} />
      ) : (
        <JsonView items={shown} />
      )}

      {items.length > shown.length ? (
        <p className="text-xs text-fg-subtle">{t("results.truncated", { shown: shown.length, total: items.length })}</p>
      ) : null}
    </div>
  );
}

function TextList({ items }: { items: readonly string[] }) {
  const t = useTranslations("testData");
  return (
    <ol className="divide-y divide-line overflow-hidden rounded-xl border border-line bg-canvas">
      {items.map((value, index) => (
        <li key={`${index}-${value}`} className="flex items-center gap-3 px-3 py-1.5">
          <span aria-hidden className="w-8 shrink-0 text-right font-mono text-xs text-fg-subtle">
            {index + 1}
          </span>
          <span className="min-w-0 flex-1 truncate font-mono text-sm text-fg">{value}</span>
          <CopyButton
            text={value}
            label={t("results.copyLabel", { value })}
            announcement={t("announce.copied", { value })}
          />
        </li>
      ))}
    </ol>
  );
}

function RecordCards({ items }: { items: readonly GeneratedItem[] }) {
  const t = useTranslations("testData");
  const labels = useLabels();

  return (
    <ul className="grid gap-3 lg:grid-cols-2">
      {items.map((item, index) => {
        const title = recordTitle(item);
        return (
          <li key={index} className="rounded-xl border border-line bg-canvas p-4">
            <article aria-label={title}>
              <header className="mb-3 flex items-start justify-between gap-3">
                <h3 className="text-sm font-semibold text-fg">{title}</h3>
                <CopyButton
                  text={JSON.stringify(item, null, 2)}
                  label={t("results.copyRecordLabel", { title })}
                  announcement={t("announce.copied", { value: title })}
                >
                  <Braces aria-hidden className="size-3.5" />
                  <span>{t("results.copyRecord")}</span>
                </CopyButton>
              </header>
              <dl className="grid grid-cols-[minmax(0,9rem)_minmax(0,1fr)] gap-x-3 gap-y-1 text-sm">
                {flattenRecord(item).map(([key, value]) => {
                  const text = labels.value(value);
                  const field = labels.column(key);
                  return (
                    <div key={key} className="contents">
                      <dt className="truncate py-0.5 text-fg-subtle">{field}</dt>
                      <dd className="min-w-0">
                        {value === null ? (
                          <span className="py-0.5 text-fg-subtle">{text}</span>
                        ) : (
                          <CopyButton
                            text={String(value)}
                            label={t("results.copyField", { field, value: text })}
                            announcement={t("announce.copied", { value: text })}
                            className="-mx-2 max-w-full justify-start px-2 py-0.5 font-mono text-sm text-fg"
                          >
                            <span className="truncate" title={text}>
                              {text}
                            </span>
                          </CopyButton>
                        )}
                      </dd>
                    </div>
                  );
                })}
              </dl>
            </article>
          </li>
        );
      })}
    </ul>
  );
}

function RecordTable({ kind, items }: { kind: KindInfo; items: readonly GeneratedItem[] }) {
  const t = useTranslations("testData");
  const labels = useLabels();
  const captionId = useId();

  return (
    <div className="overflow-x-auto rounded-xl border border-line bg-canvas">
      <table aria-labelledby={captionId} className="w-full text-left text-sm">
        <caption id={captionId} className="sr-only">
          {t("results.tableLabel", { kind: labels.kind(kind.kind) })}
        </caption>
        <thead className="border-b border-line text-xs text-fg-subtle">
          <tr>
            {kind.columns.map((column) => (
              <th key={column} scope="col" className="whitespace-nowrap px-3 py-2 font-medium">
                {labels.column(column)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {items.map((item, index) => {
            const values = Object.fromEntries(flattenRecord(item));
            return (
              <tr key={index} className="border-b border-line last:border-b-0">
                {kind.columns.map((column) => (
                  <td key={column} className="whitespace-nowrap px-3 py-1.5 font-mono text-xs text-fg">
                    {labels.value(values[column] ?? null)}
                  </td>
                ))}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

function JsonView({ items }: { items: readonly GeneratedItem[] }) {
  return (
    <pre className="max-h-[32rem] overflow-auto rounded-xl border border-line bg-canvas p-4 font-mono text-xs leading-relaxed text-fg">
      {JSON.stringify(items, null, 2)}
    </pre>
  );
}
