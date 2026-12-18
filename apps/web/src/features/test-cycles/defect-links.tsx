import { ExternalLink } from "lucide-react";

import type { Link as DefectLink } from "@/lib/api";

import { JiraChip } from "../integrations/jira-chip";
import type { StatusIndex } from "../integrations/jira-status";

function hostOf(address: string): string {
  try {
    return new URL(address).hostname;
  } catch {
    return address;
  }
}

/**
 * Defect links as compact chips. Jira keys show their live status when
 * `statuses` has them, and the plain key otherwise.
 */
export function DefectLinks({ defects, statuses }: { defects: readonly DefectLink[]; statuses?: StatusIndex }) {
  if (defects.length === 0) {
    return <span className="text-fg-subtle">–</span>;
  }
  return (
    <ul className="flex flex-wrap gap-1.5">
      {defects.map((defect) => (
        <li key={`${defect.kind}:${defect.ref}`}>
          {defect.kind === "url" ? (
            <a
              href={defect.ref}
              target="_blank"
              rel="noreferrer noopener"
              title={defect.title || defect.ref}
              className="inline-flex max-w-48 items-center gap-1 rounded border border-line px-1.5 py-px text-xs text-fg-muted hover:border-fg-subtle hover:text-fg"
            >
              <ExternalLink aria-hidden className="size-3 shrink-0" />
              <span className="truncate">{defect.title || hostOf(defect.ref)}</span>
            </a>
          ) : (
            <JiraChip
              issueKey={defect.ref}
              status={statuses?.get(defect.ref.trim().toUpperCase())}
              title={defect.title}
            />
          )}
        </li>
      ))}
    </ul>
  );
}
