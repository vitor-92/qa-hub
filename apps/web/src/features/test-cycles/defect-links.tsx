import { Bug, ExternalLink } from "lucide-react";

import type { Link as DefectLink } from "@/lib/api";

function hostOf(address: string): string {
  try {
    return new URL(address).hostname;
  } catch {
    return address;
  }
}

/** Defect links as compact chips; Jira keys show as text since no Jira site is connected yet. */
export function DefectLinks({ defects }: { defects: readonly DefectLink[] }) {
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
            <span
              title={defect.title || undefined}
              className="inline-flex items-center gap-1 rounded border border-danger/40 px-1.5 py-px font-mono text-xs text-danger"
            >
              <Bug aria-hidden className="size-3" />
              {defect.ref}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}
