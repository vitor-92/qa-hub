import type { ExecutionStatus } from "@/lib/api";

import { EXECUTION_STATUSES } from "./status";

const CYCLE_KEY = /^([A-Z][A-Z0-9]*)-C([1-9][0-9]*)$/;

/** The project key of a cycle key: `CHK` for `CHK-C3`; `null` for anything else. */
export function projectKeyOfCycle(cycleKey: string): string | null {
  return CYCLE_KEY.exec(cycleKey.trim().toUpperCase())?.[1] ?? null;
}

/** Which executions of a cycle the table shows. */
export interface ExecutionFilters {
  status: ExecutionStatus | null;
  /** A user id, `unassigned`, or `null` for everyone. */
  assignee: string | null;
  q: string;
}

export const NO_FILTERS: ExecutionFilters = { status: null, assignee: null, q: "" };

type RawSearchParams = Record<string, string | string[] | undefined>;

function first(value: string | string[] | undefined): string {
  return (Array.isArray(value) ? value[0] : value)?.trim() ?? "";
}

export function parseExecutionFilters(params: RawSearchParams): ExecutionFilters {
  const status = first(params.status);
  const assignee = first(params.assignee);
  return {
    status: (EXECUTION_STATUSES as readonly string[]).includes(status) ? (status as ExecutionStatus) : null,
    assignee: assignee || null,
    q: first(params.q).slice(0, 200),
  };
}

/** The query string for both the page address and `GET .../executions`. */
export function executionQuery(filters: ExecutionFilters): string {
  const params = new URLSearchParams();
  if (filters.status) {
    params.set("status", filters.status);
  }
  if (filters.assignee) {
    params.set("assignee", filters.assignee);
  }
  if (filters.q) {
    params.set("q", filters.q);
  }
  return params.toString();
}

export function hasExecutionFilters(filters: ExecutionFilters): boolean {
  return filters.status !== null || filters.assignee !== null || filters.q !== "";
}
