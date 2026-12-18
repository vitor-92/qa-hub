import type { Route } from "next";

import type { CycleStatus, ExecutionStatus, StatusCounts, StepStatus } from "@/lib/api";

export const CYCLE_STATUSES = ["planned", "in_progress", "done"] as const satisfies readonly CycleStatus[];

/** Every execution status, in the order lists and legends show them. */
export const EXECUTION_STATUSES = [
  "passed",
  "failed",
  "blocked",
  "skipped",
  "in_progress",
  "not_run",
] as const satisfies readonly ExecutionStatus[];

/** Statuses a person can give an attempt as its result. */
export const RESULT_STATUSES = ["passed", "failed", "blocked", "skipped"] as const satisfies readonly ExecutionStatus[];
export type ResultStatus = (typeof RESULT_STATUSES)[number];

/** Statuses a step can be marked with in the player. */
export const STEP_STATUSES = ["passed", "failed", "blocked", "skipped"] as const satisfies readonly StepStatus[];
export type MarkableStepStatus = (typeof STEP_STATUSES)[number];

/** Keyboard shortcuts of the player: p, f, b and s mark the focused step. */
const SHORTCUTS: Record<string, MarkableStepStatus> = { p: "passed", f: "failed", b: "blocked", s: "skipped" };

export function shortcutStatus(key: string): MarkableStepStatus | null {
  return SHORTCUTS[key.toLowerCase()] ?? null;
}

export function isFinal(status: ExecutionStatus): status is ResultStatus {
  return (RESULT_STATUSES as readonly string[]).includes(status);
}

/** CSS colour of each status in bars and charts. Not run is the empty track. */
export const STATUS_COLORS: Record<ExecutionStatus, string> = {
  passed: "var(--qa-success)",
  failed: "var(--qa-danger)",
  blocked: "var(--qa-warning)",
  skipped: "var(--qa-fg-subtle)",
  in_progress: "var(--qa-accent)",
  not_run: "var(--qa-line)",
};

export interface Segment {
  status: ExecutionStatus;
  count: number;
  /** Share of the total, 0 to 1. */
  share: number;
}

/** The non-empty parts of a stacked progress bar, in legend order. */
export function segments(counts: StatusCounts): Segment[] {
  const total = EXECUTION_STATUSES.reduce((sum, status) => sum + counts[status], 0);
  if (total === 0) {
    return [];
  }
  return EXECUTION_STATUSES.filter((status) => counts[status] > 0).map((status) => ({
    status,
    count: counts[status],
    share: counts[status] / total,
  }));
}

/** `75 s` → `1:15`, `3725 s` → `1:02:05`. */
export function formatDuration(totalSeconds: number): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = seconds % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

export function cycleHref(cycleKey: string): Route {
  return `/tests/cycles/${encodeURIComponent(cycleKey)}` as Route;
}

export function executionHref(cycleKey: string, executionId: string): Route {
  return `/tests/cycles/${encodeURIComponent(cycleKey)}/executions/${encodeURIComponent(executionId)}` as Route;
}
