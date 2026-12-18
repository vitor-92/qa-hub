/** Message keys for the closed sets that analyses and audits use. Unknown values are shown as written. */

export const FINDING_CATEGORIES = [
  "untested_code",
  "flaky_test",
  "vacuous_test",
  "test_shape",
  "pipeline",
  "tooling",
  "suspicious_content",
] as const;

export const TEST_LEVELS = ["unit", "integration", "api", "ui", "e2e", "manual_only"] as const;

/** Findings grouped by category, in the order above, with categories outside it last. */
export function groupByCategory<T extends { category: string }>(items: readonly T[]): { category: string; items: T[] }[] {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    groups.set(item.category, [...(groups.get(item.category) ?? []), item]);
  }
  const rank = (category: string) => {
    const index = (FINDING_CATEGORIES as readonly string[]).indexOf(category);
    return index === -1 ? FINDING_CATEGORIES.length : index;
  };
  return [...groups.entries()]
    .map(([category, grouped]) => ({ category, items: grouped }))
    .sort((a, b) => rank(a.category) - rank(b.category));
}

const SEVERITY_RANK: Record<string, number> = { critical: 0, high: 1, medium: 2, low: 3 };

/** Highest severity or priority first. */
export function bySeverity<T>(key: (item: T) => string): (a: T, b: T) => number {
  return (a, b) => (SEVERITY_RANK[key(a)] ?? 9) - (SEVERITY_RANK[key(b)] ?? 9);
}

export function severityTone(severity: string): "danger" | "warning" | "muted" {
  return severity === "critical" || severity === "high" ? "danger" : severity === "medium" ? "warning" : "muted";
}
