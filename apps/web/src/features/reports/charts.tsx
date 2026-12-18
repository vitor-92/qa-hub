import { useId } from "react";
import { useFormatter, useTranslations } from "next-intl";

import type { CyclePoint, DayCounts, ExecutionStatus } from "@/lib/api";

import { STATUS_COLORS } from "../test-cycles/status";

import { niceMax, sparseLabels, ticks } from "./scale";

/**
 * Charts are plain SVG drawn on the server: no chart library, colours from
 * the design tokens, a `<title>` and `<desc>` for assistive tech, a tooltip
 * (`<title>`) on every mark, and the numbers in a table under "Show data".
 */

const WIDTH = 960;
const HEIGHT = 260;
const PAD = { top: 16, right: 12, bottom: 28, left: 36 };
const PLOT_W = WIDTH - PAD.left - PAD.right;
const PLOT_H = HEIGHT - PAD.top - PAD.bottom;
/** Surface gap between stacked segments and adjacent bars. */
const GAP = 2;

const STACKED: readonly ExecutionStatus[] = ["passed", "failed", "blocked", "skipped"];

function DataTable({ caption, head, rows }: { caption: string; head: string[]; rows: (string | number)[][] }) {
  const t = useTranslations("reports.charts");
  return (
    <details className="mt-3 text-sm">
      <summary className="cursor-pointer text-xs text-fg-subtle hover:text-fg">{t("showData")}</summary>
      <div className="mt-2 max-h-64 overflow-auto rounded-lg border border-line">
        <table className="w-full text-left text-xs">
          <caption className="sr-only">{caption}</caption>
          <thead className="sticky top-0 bg-surface text-fg-subtle">
            <tr>
              {head.map((cell) => (
                <th key={cell} scope="col" className="px-3 py-2 font-medium">
                  {cell}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row, index) => (
              <tr key={index} className="border-t border-line">
                {row.map((cell, column) =>
                  column === 0 ? (
                    <th key={column} scope="row" className="px-3 py-1.5 font-normal text-fg">
                      {cell}
                    </th>
                  ) : (
                    <td key={column} className="px-3 py-1.5 font-mono tabular-nums text-fg-muted">
                      {cell}
                    </td>
                  ),
                )}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}

function Legend({ statuses }: { statuses: readonly ExecutionStatus[] }) {
  const t = useTranslations("testCycles.enums.executionStatus");
  return (
    <ul className="mb-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-fg-muted">
      {statuses.map((status) => (
        <li key={status} className="inline-flex items-center gap-1.5">
          <span aria-hidden className="size-2.5 rounded-sm" style={{ backgroundColor: STATUS_COLORS[status] }} />
          {t(status)}
        </li>
      ))}
    </ul>
  );
}

function Gridlines({ values, max, format }: { values: number[]; max: number; format: (value: number) => string }) {
  return (
    <g aria-hidden>
      {values.map((value) => {
        const y = PAD.top + PLOT_H - (value / max) * PLOT_H;
        return (
          <g key={value}>
            <line x1={PAD.left} x2={WIDTH - PAD.right} y1={y} y2={y} stroke="var(--qa-line)" strokeWidth={1} />
            <text x={PAD.left - 6} y={y + 3} textAnchor="end" fontSize={10} fill="var(--qa-fg-subtle)">
              {format(value)}
            </text>
          </g>
        );
      })}
    </g>
  );
}

/** A bar with 4px rounded data-end, square at the baseline. */
function barPath(x: number, y: number, width: number, height: number, rounded: boolean): string {
  const r = rounded ? Math.min(4, width / 2, height) : 0;
  return [
    `M${x},${y + height}`,
    `V${y + r}`,
    r ? `Q${x},${y} ${x + r},${y}` : "",
    `H${x + width - r}`,
    r ? `Q${x + width},${y} ${x + width},${y + r}` : "",
    `V${y + height}`,
    "Z",
  ].join(" ");
}

interface DailyChartProps {
  title: string;
  description: string;
  days: readonly DayCounts[];
}

/** Executions per day, stacked by result. */
export function DailyChart({ title, description, days }: DailyChartProps) {
  const t = useTranslations("reports.charts");
  const tStatus = useTranslations("testCycles.enums.executionStatus");
  const format = useFormatter();
  const id = useId();
  const max = niceMax(Math.max(0, ...days.map((day) => day.total)));
  const slot = PLOT_W / Math.max(1, days.length);
  const barWidth = Math.max(2, Math.min(28, slot - GAP * 2));
  const labels = sparseLabels(days);
  const dayLabel = (iso: string) =>
    format.dateTime(new Date(`${iso}T00:00:00`), { month: "short", day: "numeric" });

  return (
    <figure>
      <Legend statuses={STACKED} />
      <svg
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        role="img"
        aria-labelledby={`${id}-title ${id}-desc`}
        className="h-auto w-full"
      >
        <title id={`${id}-title`}>{title}</title>
        <desc id={`${id}-desc`}>{description}</desc>
        <Gridlines values={ticks(max)} max={max} format={(value) => format.number(value)} />
        {days.map((day, index) => {
          const x = PAD.left + index * slot + (slot - barWidth) / 2;
          let top = PAD.top + PLOT_H;
          const parts = STACKED.filter((status) => day.counts[status] > 0);
          return (
            <g key={day.day}>
              {parts.map((status, part) => {
                const height = (day.counts[status] / max) * PLOT_H;
                top -= height;
                return (
                  <path
                    key={status}
                    d={barPath(x, top, barWidth, Math.max(0, height - (part > 0 ? GAP : 0)), part === parts.length - 1)}
                    fill={STATUS_COLORS[status]}
                  >
                    <title>{`${dayLabel(day.day)} · ${tStatus(status)}: ${day.counts[status]}`}</title>
                  </path>
                );
              })}
              {labels.has(index) ? (
                <text
                  x={x + barWidth / 2}
                  y={HEIGHT - 8}
                  textAnchor="middle"
                  fontSize={10}
                  fill="var(--qa-fg-subtle)"
                  aria-hidden
                >
                  {dayLabel(day.day)}
                </text>
              ) : null}
            </g>
          );
        })}
      </svg>
      <figcaption className="sr-only">{title}</figcaption>
      <DataTable
        caption={title}
        head={[t("day"), ...STACKED.map((status) => tStatus(status)), t("total")]}
        rows={days
          .filter((day) => day.total > 0)
          .map((day) => [dayLabel(day.day), ...STACKED.map((status) => day.counts[status]), day.total])}
      />
    </figure>
  );
}

interface PassRateChartProps {
  title: string;
  description: string;
  cycles: readonly CyclePoint[];
}

/** Pass rate of each cycle, oldest first. One series, so no legend. */
export function PassRateChart({ title, description, cycles }: PassRateChartProps) {
  const t = useTranslations("reports.charts");
  const format = useFormatter();
  const id = useId();
  const percent = (value: number) => format.number(value, { style: "percent", maximumFractionDigits: 0 });
  const slot = PLOT_W / Math.max(1, cycles.length);
  const barWidth = Math.max(6, Math.min(40, slot - 12));

  return (
    <figure>
      <svg
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        role="img"
        aria-labelledby={`${id}-title ${id}-desc`}
        className="h-auto w-full"
      >
        <title id={`${id}-title`}>{title}</title>
        <desc id={`${id}-desc`}>{description}</desc>
        <Gridlines values={[0, 0.25, 0.5, 0.75, 1]} max={1} format={percent} />
        {cycles.map((cycle, index) => {
          const x = PAD.left + index * slot + (slot - barWidth) / 2;
          const rate = cycle.pass_rate ?? 0;
          const height = rate * PLOT_H;
          const y = PAD.top + PLOT_H - height;
          return (
            <g key={cycle.id}>
              {cycle.pass_rate == null ? (
                <text
                  x={x + barWidth / 2}
                  y={PAD.top + PLOT_H - 6}
                  textAnchor="middle"
                  fontSize={10}
                  fill="var(--qa-fg-subtle)"
                >
                  {t("noResults")}
                </text>
              ) : (
                <>
                  <path d={barPath(x, y, barWidth, height, true)} fill="var(--qa-accent)">
                    <title>{`${cycle.key} ${cycle.name}: ${percent(rate)}`}</title>
                  </path>
                  <text
                    x={x + barWidth / 2}
                    y={y - 5}
                    textAnchor="middle"
                    fontSize={11}
                    fontWeight={600}
                    fill="var(--qa-fg)"
                  >
                    {percent(rate)}
                  </text>
                </>
              )}
              <text x={x + barWidth / 2} y={HEIGHT - 8} textAnchor="middle" fontSize={10} fill="var(--qa-fg-muted)">
                {cycle.key}
              </text>
            </g>
          );
        })}
      </svg>
      <DataTable
        caption={title}
        head={[t("cycle"), t("passRate"), t("executed"), t("total")]}
        rows={cycles.map((cycle) => [
          `${cycle.key} ${cycle.name}`,
          cycle.pass_rate == null ? "–" : percent(cycle.pass_rate),
          cycle.counts.passed + cycle.counts.failed + cycle.counts.blocked,
          cycle.total,
        ])}
      />
    </figure>
  );
}
