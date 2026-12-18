import type { BadgeTone } from "@/components/ui/badge";
import type { Link } from "@/lib/api";
import type { JiraIssueStatus, StatusCategory } from "@/lib/api/integrations";

/** Jira's status categories, colored the way Jira colors them: grey, blue, green. */
const CATEGORY_TONES: Record<StatusCategory, BadgeTone> = {
  to_do: "neutral",
  in_progress: "accent",
  done: "success",
  unknown: "muted",
};

export function categoryTone(category: StatusCategory): BadgeTone {
  return CATEGORY_TONES[category] ?? "muted";
}

/** The distinct Jira keys among links, upper-cased, in first-seen order. */
export function jiraKeysOf(links: readonly Pick<Link, "kind" | "ref">[]): string[] {
  const keys = new Set<string>();
  for (const link of links) {
    if (link.kind === "jira_issue") {
      const key = link.ref.trim().toUpperCase();
      if (key) {
        keys.add(key);
      }
    }
  }
  return [...keys];
}

/** Statuses by key, for looking up each link's chip. */
export type StatusIndex = ReadonlyMap<string, JiraIssueStatus>;

export function indexStatuses(statuses: readonly JiraIssueStatus[] | undefined): StatusIndex {
  return new Map((statuses ?? []).map((status) => [status.key.toUpperCase(), status]));
}

/**
 * What a person typed as their Atlassian site, as the API expects it: an
 * https address without a path. Returns null for something that isn't a URL.
 */
export function normalizeSiteUrl(input: string): string | null {
  const trimmed = input.trim();
  if (!trimmed) {
    return null;
  }
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
  try {
    const url = new URL(withScheme);
    return `${url.protocol}//${url.host}`;
  } catch {
    return null;
  }
}

/** Labels typed as a comma-separated list, trimmed, without blanks or repeats. */
export function parseLabels(input: string): string[] {
  return [...new Set(input.split(",").map((label) => label.trim()).filter(Boolean))];
}
