import type { Activity } from "@/lib/api";

/** Actions the feed has its own sentence for; anything else reads as a generic change. */
export const KNOWN_ACTIONS = [
  "test_cycle.created",
  "test_cycle.status_changed",
  "test_cycle.archived",
  "test_cycle.cases_added",
  "test_execution.result_recorded",
  "test_execution.rerun",
  "test_execution.defects_changed",
  "evidence.uploaded",
  "test_case.created",
  "test_cases.imported",
  "project.created",
] as const;

export type KnownAction = (typeof KNOWN_ACTIONS)[number];

/** The message key of an action: dots become underscores (`test_cycle_created`). */
export function actionKey(action: string): string | null {
  return (KNOWN_ACTIONS as readonly string[]).includes(action) ? action.replace(/\./g, "_") : null;
}

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number" ? String(value) : "";
}

export interface ActivityValues {
  actor: string;
  cycle: string;
  name: string;
  case: string;
  status: string;
  filename: string;
  count: string;
}

/** The values a sentence about `activity` can use, read defensively from its metadata. */
export function activityValues(activity: Activity): ActivityValues {
  const meta = (activity.metadata ?? {}) as Record<string, unknown>;
  return {
    actor: activity.actor_name ?? "",
    cycle: text(meta.cycle) || text(meta.key),
    name: text(meta.name),
    case: text(meta.case) || text(meta.key),
    status: text(meta.status),
    filename: text(meta.filename),
    count: text(meta.added) || text(meta.created) || "0",
  };
}
