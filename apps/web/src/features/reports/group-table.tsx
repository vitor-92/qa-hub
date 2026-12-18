import { useFormatter, useTranslations } from "next-intl";

import type { StatusCounts } from "@/lib/api";

import { StatusBar } from "../test-cycles/status-bar";

interface GroupRow {
  key: string;
  label: string;
  counts: StatusCounts;
  total: number;
  passRate: number | null;
}

/** Status breakdown per group (assignee, priority): a bar for the eye, numbers for reading. */
export function GroupTable({ caption, groupLabel, rows }: { caption: string; groupLabel: string; rows: GroupRow[] }) {
  const t = useTranslations("reports.cycle");
  const format = useFormatter();
  return (
    <table className="w-full text-left text-sm">
      <caption className="sr-only">{caption}</caption>
      <thead className="text-xs text-fg-subtle">
        <tr>
          <th scope="col" className="py-2 pr-3 font-medium">
            {groupLabel}
          </th>
          <th scope="col" className="w-1/2 py-2 pr-3 font-medium">
            {t("results")}
          </th>
          <th scope="col" className="py-2 pr-3 text-right font-medium">
            {t("total")}
          </th>
          <th scope="col" className="py-2 text-right font-medium">
            {t("passRate")}
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.key} className="border-t border-line">
            <th scope="row" className="py-2.5 pr-3 font-normal text-fg">
              {row.label}
            </th>
            <td className="py-2.5 pr-3">
              <StatusBar counts={row.counts} />
            </td>
            <td className="py-2.5 pr-3 text-right font-mono tabular-nums text-fg-muted">{format.number(row.total)}</td>
            <td className="py-2.5 text-right font-mono tabular-nums">
              {row.passRate == null
                ? "–"
                : format.number(row.passRate, { style: "percent", maximumFractionDigits: 0 })}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
