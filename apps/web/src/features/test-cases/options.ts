import type { Automation, CaseType, LinkKind, Priority, Status } from "@/lib/api";

/**
 * The values of each closed set the API accepts, in display order. The
 * `satisfies` checks keep them in step with the generated client: a value the
 * API drops fails the typecheck.
 */
export const PRIORITIES = ["critical", "high", "medium", "low"] as const satisfies readonly Priority[];
export const STATUSES = ["draft", "ready", "deprecated"] as const satisfies readonly Status[];
export const CASE_TYPES = [
  "functional",
  "smoke",
  "regression",
  "integration",
  "e2e",
  "performance",
  "security",
  "usability",
  "accessibility",
] as const satisfies readonly CaseType[];
export const AUTOMATIONS = ["manual", "automated", "to_automate"] as const satisfies readonly Automation[];
export const LINK_KINDS = ["jira_issue", "url", "confluence_page"] as const satisfies readonly LinkKind[];

/** Columns the case list can be sorted by. */
export const SORT_FIELDS = ["key", "title", "priority", "status", "created_at", "updated_at"] as const;
export type SortField = (typeof SORT_FIELDS)[number];

/** Cases per page of the library. */
export const PAGE_SIZE = 50;

/** Largest CSV file the import accepts, matching the API's limit. */
export const IMPORT_MAX_BYTES = 2 * 1024 * 1024;
