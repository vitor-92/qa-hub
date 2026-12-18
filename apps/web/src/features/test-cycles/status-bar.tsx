import { useFormatter, useTranslations } from "next-intl";

import type { StatusCounts } from "@/lib/api";
import { cn } from "@/lib/cn";

import { EXECUTION_STATUSES, STATUS_COLORS, segments } from "./status";

interface StatusBarProps {
  counts: StatusCounts;
  /** Shows the count of each status under the bar. */
  legend?: boolean;
  className?: string;
}

/**
 * A stacked bar of execution statuses. The bar is an image with a text
 * alternative; the legend repeats every number as text.
 */
export function StatusBar({ counts, legend = false, className }: StatusBarProps) {
  const t = useTranslations("testCycles.enums.executionStatus");
  const tBar = useTranslations("testCycles.statusBar");
  const format = useFormatter();
  const parts = segments(counts);
  const description = parts.length
    ? parts.map((part) => `${t(part.status)} ${part.count}`).join(", ")
    : tBar("empty");

  return (
    <div className={cn("flex flex-col gap-2", className)}>
      <div
        role="img"
        aria-label={tBar("label", { summary: description })}
        className="flex h-2.5 w-full gap-0.5 overflow-hidden rounded-full bg-[var(--qa-line)]"
      >
        {parts.map((part) => (
          <span
            key={part.status}
            title={`${t(part.status)}: ${part.count}`}
            className="h-full first:rounded-l-full last:rounded-r-full"
            style={{ width: `${part.share * 100}%`, backgroundColor: STATUS_COLORS[part.status] }}
          />
        ))}
      </div>
      {legend ? (
        <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-fg-muted">
          {EXECUTION_STATUSES.map((status) => (
            <li key={status} className="inline-flex items-center gap-1.5">
              <span
                aria-hidden
                className="size-2.5 rounded-sm"
                style={{
                  backgroundColor: STATUS_COLORS[status],
                  outline: status === "not_run" ? "1px solid var(--qa-line-strong)" : undefined,
                }}
              />
              {t(status)}
              <span className="font-mono tabular-nums text-fg">{format.number(counts[status])}</span>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
