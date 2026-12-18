import { Bug } from "lucide-react";
import { useTranslations } from "next-intl";

import { BADGE_TONES } from "@/components/ui/badge";
import { cn } from "@/lib/cn";
import type { JiraIssueStatus } from "@/lib/api/integrations";

import { categoryTone } from "./jira-status";

/**
 * A Jira key with its live status, linking to the issue. The status is
 * written out, so color is never the only signal. Without a status (Jira not
 * connected or unreachable) it is the plain key.
 */
export function JiraChip({ issueKey, status, title }: { issueKey: string; status?: JiraIssueStatus; title?: string }) {
  const t = useTranslations("jira");

  if (!status) {
    return (
      <span
        title={title || undefined}
        className="inline-flex items-center gap-1 rounded border border-danger/40 px-1.5 py-px font-mono text-xs text-danger"
      >
        <Bug aria-hidden className="size-3" />
        {issueKey}
      </span>
    );
  }

  if (!status.found) {
    return (
      <span
        title={t("notFound", { key: issueKey })}
        className="inline-flex items-center gap-1 rounded border border-line px-1.5 py-px font-mono text-xs text-fg-subtle line-through"
      >
        {issueKey}
      </span>
    );
  }

  const tone = categoryTone(status.category);
  const description = [
    t("chipTitle", { key: status.key, summary: status.summary, status: status.status }),
    status.assignee ? t("assignee", { name: status.assignee }) : null,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <a
      href={status.url}
      target="_blank"
      rel="noreferrer noopener"
      title={description}
      data-category={status.category}
      className={cn(
        "inline-flex items-center gap-1.5 rounded border px-1.5 py-px text-xs hover:underline",
        BADGE_TONES[tone],
      )}
    >
      <span className="font-mono font-semibold">{status.key}</span>
      <span aria-hidden>·</span>
      <span>{status.status}</span>
    </a>
  );
}
