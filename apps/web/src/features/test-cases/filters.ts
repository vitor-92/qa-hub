import type { Automation, CaseType, Priority, Status } from "@/lib/api";

import { AUTOMATIONS, CASE_TYPES, PRIORITIES, SORT_FIELDS, STATUSES, type SortField } from "./options";

export type SortOrder = "asc" | "desc";

/** What the case library shows, as kept in the page's search params. */
export interface CaseFilters {
  /** `null` for every case, `"root"` for cases outside any folder, otherwise a folder id. */
  folder: string | null;
  includeSubfolders: boolean;
  statuses: Status[];
  priorities: Priority[];
  types: CaseType[];
  automations: Automation[];
  label: string | null;
  ownerId: string | null;
  q: string;
  archived: boolean;
  sort: SortField;
  /** `null` for the field's natural order: newest first for dates, A to Z otherwise. */
  order: SortOrder | null;
  page: number;
}

export const DEFAULT_FILTERS: CaseFilters = {
  folder: null,
  includeSubfolders: true,
  statuses: [],
  priorities: [],
  types: [],
  automations: [],
  label: null,
  ownerId: null,
  q: "",
  archived: false,
  sort: "updated_at",
  order: null,
  page: 1,
};

/** Search params as Next.js hands them to a page, or as the browser holds them. */
export type RawSearchParams = Record<string, string | string[] | undefined> | URLSearchParams;

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const SEARCH_MAX_LENGTH = 200;
const LABEL_MAX_LENGTH = 40;
const PAGE_MAX = 10_000;

function first(params: RawSearchParams, name: string): string | undefined {
  if (params instanceof URLSearchParams) {
    return params.get(name) ?? undefined;
  }
  const value = params[name];
  return Array.isArray(value) ? value[0] : value;
}

/** A comma-separated list, keeping only known values, without repeats, in their canonical order. */
function list<T extends string>(raw: string | undefined, allowed: readonly T[]): T[] {
  if (!raw) {
    return [];
  }
  const wanted = new Set(raw.split(",").map((value) => value.trim()));
  return allowed.filter((value) => wanted.has(value));
}

function isOneOf<T extends string>(value: string | undefined, allowed: readonly T[]): value is T {
  return value !== undefined && (allowed as readonly string[]).includes(value);
}

/**
 * Reads the filters from search params. Anything unknown or malformed falls
 * back to its default, so a hand-edited URL never breaks the page.
 */
export function parseFilters(params: RawSearchParams): CaseFilters {
  const folder = first(params, "folder");
  const owner = first(params, "owner_id");
  const label = first(params, "label")?.trim();
  const sort = first(params, "sort");
  const order = first(params, "order");
  const page = Number(first(params, "page"));

  return {
    folder: folder === "root" || (folder !== undefined && UUID.test(folder)) ? folder : null,
    includeSubfolders: first(params, "include_subfolders") !== "false",
    statuses: list(first(params, "status"), STATUSES),
    priorities: list(first(params, "priority"), PRIORITIES),
    types: list(first(params, "type"), CASE_TYPES),
    automations: list(first(params, "automation"), AUTOMATIONS),
    label: label && label.length <= LABEL_MAX_LENGTH ? label : null,
    ownerId: owner !== undefined && UUID.test(owner) ? owner : null,
    q: (first(params, "q") ?? "").trim().slice(0, SEARCH_MAX_LENGTH),
    archived: first(params, "archived") === "true",
    sort: isOneOf(sort, SORT_FIELDS) ? sort : DEFAULT_FILTERS.sort,
    order: isOneOf(order, ["asc", "desc"] as const) ? order : null,
    page: Number.isInteger(page) && page >= 1 && page <= PAGE_MAX ? page : 1,
  };
}

/** The search params for `filters`, leaving out every default so URLs stay short. */
export function toSearchParams(filters: CaseFilters): URLSearchParams {
  const params = new URLSearchParams();
  if (filters.folder !== null) {
    params.set("folder", filters.folder);
    if (!filters.includeSubfolders) {
      params.set("include_subfolders", "false");
    }
  }
  const lists: [string, readonly string[]][] = [
    ["status", filters.statuses],
    ["priority", filters.priorities],
    ["type", filters.types],
    ["automation", filters.automations],
  ];
  for (const [name, values] of lists) {
    if (values.length > 0) {
      params.set(name, values.join(","));
    }
  }
  if (filters.label) {
    params.set("label", filters.label);
  }
  if (filters.ownerId) {
    params.set("owner_id", filters.ownerId);
  }
  if (filters.q) {
    params.set("q", filters.q);
  }
  if (filters.archived) {
    params.set("archived", "true");
  }
  if (filters.sort !== DEFAULT_FILTERS.sort) {
    params.set("sort", filters.sort);
  }
  if (filters.order !== null) {
    params.set("order", filters.order);
  }
  if (filters.page > 1) {
    params.set("page", String(filters.page));
  }
  return params;
}

/** The query string of `GET .../cases` (and the CSV export) for `filters`. */
export function toApiQuery(filters: CaseFilters, perPage: number): string {
  const params = toSearchParams(filters);
  params.set("per_page", String(perPage));
  return params.toString();
}

/** The same query without paging, for the CSV export of everything that matches. */
export function toExportQuery(filters: CaseFilters): string {
  const params = toSearchParams(filters);
  params.delete("page");
  return params.toString();
}

/** `filters` with `changes` applied. Any change other than the page goes back to page 1. */
export function withFilters(filters: CaseFilters, changes: Partial<CaseFilters>): CaseFilters {
  return { ...filters, page: 1, ...changes };
}

/** Whether anything narrows the list beyond the folder. */
export function hasActiveFilters(filters: CaseFilters): boolean {
  return (
    filters.statuses.length > 0 ||
    filters.priorities.length > 0 ||
    filters.types.length > 0 ||
    filters.automations.length > 0 ||
    filters.label !== null ||
    filters.ownerId !== null ||
    filters.q !== "" ||
    filters.archived
  );
}

/** `filters` without the facets and search, keeping the folder and sort. */
export function clearFilters(filters: CaseFilters): CaseFilters {
  return {
    ...DEFAULT_FILTERS,
    folder: filters.folder,
    includeSubfolders: filters.includeSubfolders,
    sort: filters.sort,
    order: filters.order,
  };
}

/** The order the list is actually sorted in. */
export function effectiveOrder(filters: Pick<CaseFilters, "sort" | "order">): SortOrder {
  if (filters.order) {
    return filters.order;
  }
  return filters.sort === "created_at" || filters.sort === "updated_at" ? "desc" : "asc";
}

/** Clicking a column header: the same column flips the order, another starts at its natural order. */
export function toggleSort(filters: CaseFilters, field: SortField): CaseFilters {
  if (filters.sort === field) {
    return withFilters(filters, { order: effectiveOrder(filters) === "asc" ? "desc" : "asc" });
  }
  return withFilters(filters, { sort: field, order: null });
}
