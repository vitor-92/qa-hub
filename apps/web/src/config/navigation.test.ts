import { describe, expect, it } from "vitest";

import en from "@messages/en.json";
import ptBR from "@messages/pt-BR.json";

import { isNavItemActive, navItems, navItemsIn } from "./navigation";

describe("isNavItemActive", () => {
  it("matches the item's own page", () => {
    expect(isNavItemActive("/tests/cases", "/tests/cases")).toBe(true);
  });

  it("matches pages nested under the item", () => {
    expect(isNavItemActive("/tests/cases", "/tests/cases/42/edit")).toBe(true);
  });

  it("does not match a sibling that shares a prefix", () => {
    expect(isNavItemActive("/tests/cases", "/tests/cycles")).toBe(false);
    expect(isNavItemActive("/docs", "/docs-archive")).toBe(false);
  });

  it("matches the home page only exactly", () => {
    expect(isNavItemActive("/", "/")).toBe(true);
    expect(isNavItemActive("/", "/settings")).toBe(false);
  });
});

describe("navItems", () => {
  it("has unique ids and hrefs", () => {
    expect(new Set(navItems.map((item) => item.id)).size).toBe(navItems.length);
    expect(new Set(navItems.map((item) => item.href)).size).toBe(navItems.length);
  });

  it("activates exactly one item for each item's own page", () => {
    for (const item of navItems) {
      const active = navItems.filter((candidate) => isNavItemActive(candidate.href, item.href));
      expect(active.map((candidate) => candidate.id)).toEqual([item.id]);
    }
  });

  it("keeps the rail in the agreed order", () => {
    expect(navItemsIn("primary").map((item) => item.id)).toEqual([
      "dashboard",
      "aiStudio",
      "repoQuality",
      "testCases",
      "testCycles",
      "reports",
      "testData",
      "docs",
    ]);
    expect(navItemsIn("secondary").map((item) => item.id)).toEqual(["integrations"]);
    expect(navItemsIn("footer").map((item) => item.id)).toEqual(["settings"]);
  });
});

/** Flattens a message catalog into sorted dotted key paths. */
function keyPaths(value: unknown, prefix = ""): string[] {
  if (Array.isArray(value)) {
    return [`${prefix}[${value.length}]`];
  }
  if (typeof value === "object" && value !== null) {
    return Object.entries(value)
      .flatMap(([key, child]) => keyPaths(child, prefix ? `${prefix}.${key}` : key))
      .sort();
  }
  return [prefix];
}

describe("message catalogs", () => {
  it("define the same keys in every locale", () => {
    expect(keyPaths(ptBR)).toEqual(keyPaths(en));
  });

  // The rail shows the short label while the full title is the link's
  // accessible name. Voice-control users say what they see, so the visible
  // text has to be part of that name (WCAG 2.5.3, Label in Name).
  it.each([
    ["en", en],
    ["pt-BR", ptBR],
  ])("keep each rail label inside its accessible title (%s)", (_locale, catalog) => {
    for (const { label, title } of Object.values(catalog.nav.items)) {
      expect(title.toLowerCase()).toContain(label.toLowerCase());
    }
  });
});
