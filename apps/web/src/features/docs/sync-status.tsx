import { ExternalLink } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import type { DocumentSync } from "@/lib/api/documents";
import { cn } from "@/lib/cn";

import { summarizeSync } from "./docs";

/** "Published v3 · 2 hours ago · Open in Confluence", or "Not published". */
export function SyncStatus({
  sync,
  now,
  showLink = true,
  className,
}: {
  sync: DocumentSync;
  /** Reference time for "2 hours ago", in milliseconds. */
  now: number;
  showLink?: boolean;
  className?: string;
}) {
  const t = useTranslations("docs.sync");
  const format = useFormatter();
  const summary = summarizeSync(sync);

  if (summary.kind === "not_published") {
    return <span className={cn("text-fg-subtle", className)}>{t("notPublished")}</span>;
  }

  const when = summary.at ? format.relativeTime(new Date(summary.at), now) : "–";
  const label =
    summary.kind === "published"
      ? t("published", { version: summary.version ?? "–", when })
      : t("outdated", { version: summary.version ?? "–" });

  return (
    <span
      data-testid="sync-status"
      className={cn(
        "inline-flex flex-wrap items-center gap-x-1.5",
        summary.kind === "published" ? "text-success" : "text-warning",
        className,
      )}
    >
      <span>{label}</span>
      {showLink && summary.url ? (
        <>
          <span aria-hidden className="text-fg-subtle">
            ·
          </span>
          <a
            href={summary.url}
            target="_blank"
            rel="noreferrer noopener"
            className="inline-flex items-center gap-1 text-accent hover:underline"
          >
            {t("open")}
            <ExternalLink aria-hidden className="size-3" />
          </a>
        </>
      ) : null}
    </span>
  );
}
