import { describe, expect, it } from "vitest";

import {
  DEFAULT_FILTERS,
  clearFilters,
  effectiveOrder,
  hasActiveFilters,
  parseFilters,
  toApiQuery,
  toExportQuery,
  toSearchParams,
  toggleSort,
  withFilters,
  type CaseFilters,
} from "./filters";

const FOLDER = "0b6f6c2e-8f0e-4a43-9a43-6f3f0a0f6a11";
const OWNER = "5d1c1c2e-1111-4a43-9a43-6f3f0a0f6a22";

describe("parseFilters", () => {
  it("returns the defaults for an empty URL", () => {
    expect(parseFilters({})).toEqual(DEFAULT_FILTERS);
  });

  it("reads every filter from Next.js search params", () => {
    const filters = parseFilters({
      folder: FOLDER,
      include_subfolders: "false",
      status: "ready,draft",
      priority: ["high", "low"],
      type: "smoke",
      automation: "to_automate",
      label: " pix ",
      owner_id: OWNER,
      q: "  qr code ",
      archived: "true",
      sort: "priority",
      order: "desc",
      page: "3",
    });

    expect(filters).toEqual<CaseFilters>({
      folder: FOLDER,
      includeSubfolders: false,
      // Canonical order, not the order in the URL.
      statuses: ["draft", "ready"],
      // Only the first of a repeated param counts.
      priorities: ["high"],
      types: ["smoke"],
      automations: ["to_automate"],
      label: "pix",
      ownerId: OWNER,
      q: "qr code",
      archived: true,
      sort: "priority",
      order: "desc",
      page: 3,
    });
  });

  it("reads URLSearchParams too", () => {
    expect(parseFilters(new URLSearchParams("folder=root&priority=critical")).folder).toBe("root");
  });

  it.each([
    ["folder", { folder: "../etc" }, { folder: null }],
    ["owner", { owner_id: "me" }, { ownerId: null }],
    ["status", { status: "ready,bogus,ready" }, { statuses: ["ready"] }],
    ["sort", { sort: "owner" }, { sort: "updated_at" }],
    ["order", { order: "up" }, { order: null }],
    ["page zero", { page: "0" }, { page: 1 }],
    ["fractional page", { page: "1.5" }, { page: 1 }],
    ["page that is not a number", { page: "two" }, { page: 1 }],
    ["blank label", { label: "  " }, { label: null }],
  ])("ignores a malformed %s", (_label, params, expected) => {
    expect(parseFilters(params)).toMatchObject(expected);
  });

  it("caps the search text", () => {
    expect(parseFilters({ q: "x".repeat(500) }).q).toHaveLength(200);
  });
});

describe("toSearchParams", () => {
  it("leaves out defaults", () => {
    expect(toSearchParams(DEFAULT_FILTERS).toString()).toBe("");
  });

  it("drops the subfolder switch when no folder is chosen", () => {
    expect(toSearchParams({ ...DEFAULT_FILTERS, includeSubfolders: false }).toString()).toBe("");
  });

  it("round-trips through parseFilters", () => {
    const filters: CaseFilters = {
      ...DEFAULT_FILTERS,
      folder: FOLDER,
      includeSubfolders: false,
      statuses: ["ready"],
      priorities: ["critical", "high"],
      types: ["e2e"],
      automations: ["manual"],
      label: "smoke",
      ownerId: OWNER,
      q: "pix & boleto",
      archived: true,
      sort: "title",
      order: "desc",
      page: 2,
    };

    expect(parseFilters(toSearchParams(filters))).toEqual(filters);
  });
});

describe("API queries", () => {
  const filters = { ...DEFAULT_FILTERS, priorities: ["high" as const], page: 2 };

  it("adds the page size to the list query", () => {
    expect(toApiQuery(filters, 50)).toBe("priority=high&page=2&per_page=50");
  });

  it("exports every page", () => {
    expect(toExportQuery(filters)).toBe("priority=high");
  });
});

describe("changing filters", () => {
  it("goes back to the first page", () => {
    const onPage3 = { ...DEFAULT_FILTERS, page: 3 };
    expect(withFilters(onPage3, { q: "pix" }).page).toBe(1);
    expect(withFilters(onPage3, { page: 4 }).page).toBe(4);
  });

  it("knows when the list is narrowed", () => {
    expect(hasActiveFilters({ ...DEFAULT_FILTERS, folder: FOLDER })).toBe(false);
    expect(hasActiveFilters({ ...DEFAULT_FILTERS, label: "pix" })).toBe(true);
  });

  it("clears facets but keeps the folder and sort", () => {
    const busy = { ...DEFAULT_FILTERS, folder: FOLDER, sort: "key" as const, q: "pix", statuses: ["draft" as const] };
    expect(clearFilters(busy)).toEqual({ ...DEFAULT_FILTERS, folder: FOLDER, sort: "key" });
  });
});

describe("sorting", () => {
  it("sorts dates newest first and text A to Z by default", () => {
    expect(effectiveOrder({ sort: "updated_at", order: null })).toBe("desc");
    expect(effectiveOrder({ sort: "key", order: null })).toBe("asc");
  });

  it("flips the order of the current column", () => {
    const sorted = toggleSort(DEFAULT_FILTERS, "updated_at");
    expect(sorted).toMatchObject({ sort: "updated_at", order: "asc" });
    expect(toggleSort(sorted, "updated_at")).toMatchObject({ order: "desc" });
  });

  it("starts another column at its natural order", () => {
    expect(toggleSort({ ...DEFAULT_FILTERS, order: "asc" }, "title")).toMatchObject({ sort: "title", order: null });
  });
});
