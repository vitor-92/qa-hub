"use client";

import { useEffect, useState } from "react";
import type { Route } from "next";
import Link from "next/link";
import { History } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { agentRunsApi, type AgentRunSummary } from "@/lib/api";

import { RunStatusBadge } from "./run-status-badge";

interface RecentRunsProps {
  workspaceId: string;
  /** The list's query string, e.g. `task=generate-test-cases,write-test-documentation`. */
  query: string;
  initial: readonly AgentRunSummary[];
  hrefFor: (run: AgentRunSummary) => string;
  /** Changes when the list should be loaded again, e.g. after a run ends. */
  refreshKey: string;
  currentRunId: string | null;
  /**
   * Opens a run in place. Links still work in a new tab; a plain click calls
   * this instead of navigating, so the page keeps its state.
   */
  onOpen?: (run: AgentRunSummary) => void;
}

/** The latest runs, newest first, each linking back to its result. */
export function RecentRuns({ workspaceId, query, initial, hrefFor, refreshKey, currentRunId, onOpen }: RecentRunsProps) {
  const t = useTranslations("agents.recent");
  const tTask = useTranslations("agents.tasks");
  const format = useFormatter();
  const [runs, setRuns] = useState(initial);

  useEffect(() => {
    if (refreshKey === "") {
      return;
    }
    let current = true;
    agentRunsApi(workspaceId)
      .list(query)
      .then((page) => {
        if (current) {
          setRuns(page.items);
        }
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [workspaceId, query, refreshKey]);

  return (
    <section aria-labelledby="recent-runs" className="rounded-xl border border-line bg-surface p-4">
      <h2 id="recent-runs" className="flex items-center gap-2 text-sm font-semibold text-fg">
        <History aria-hidden className="size-4 text-fg-subtle" />
        {t("title")}
      </h2>
      {runs.length === 0 ? (
        <p className="mt-3 text-sm text-fg-muted">{t("empty")}</p>
      ) : (
        <ul className="mt-3 flex flex-col divide-y divide-line">
          {runs.map((run) => (
            <li key={run.id} className="py-2.5">
              <Link
                href={hrefFor(run) as Route}
                aria-current={run.id === currentRunId ? "true" : undefined}
                onClick={(event) => {
                  if (onOpen && event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey) {
                    event.preventDefault();
                    onOpen(run);
                  }
                }}
                className="group flex flex-col gap-1"
              >
                <span className="truncate text-sm font-medium text-fg group-hover:text-accent group-aria-[current]:text-accent">
                  {run.label}
                </span>
                <span className="flex flex-wrap items-center gap-2 text-xs text-fg-subtle">
                  <RunStatusBadge status={run.status} />
                  <span>{tTask(run.task)}</span>
                  {run.reliability_score !== null && run.reliability_score !== undefined ? (
                    <span className="font-mono">{t("score", { score: run.reliability_score })}</span>
                  ) : null}
                  <time dateTime={run.created_at}>
                    {format.dateTime(new Date(run.created_at), { dateStyle: "short", timeStyle: "short" })}
                  </time>
                </span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
