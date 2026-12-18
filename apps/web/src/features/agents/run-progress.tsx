"use client";

import { useEffect, useState } from "react";
import { Bot, CircleSlash, Loader2, Wrench } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import type { AgentRun, AgentRunEvent } from "@/lib/api";

import { describeEvent } from "./outputs";
import { RunStatusBadge } from "./run-status-badge";
import { isFinished } from "./use-agent-run";

/** `1:05` from milliseconds. */
export function formatElapsed(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

function useNow(running: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!running) {
      return;
    }
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running]);
  return now;
}

interface RunProgressProps {
  run: AgentRun;
  events: readonly AgentRunEvent[];
  reconnecting: boolean;
  cancelling: boolean;
  /** `null` hides the cancel button, for people who may not run agents. */
  onCancel: (() => void) | null;
}

/** Live progress of a run: status, elapsed time, what the agent is doing, and cancel. */
export function RunProgress({ run, events, reconnecting, cancelling, onCancel }: RunProgressProps) {
  const t = useTranslations("agents.progress");
  const running = !isFinished(run.status);
  const now = useNow(running);
  const startedAt = Date.parse(run.started_at ?? run.created_at);
  const endedAt = run.finished_at ? Date.parse(run.finished_at) : now;

  return (
    <section
      aria-labelledby="run-progress-title"
      className="flex flex-col gap-4 rounded-xl border border-line bg-surface p-5"
      data-testid="run-progress"
    >
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h2 id="run-progress-title" className="text-base font-semibold text-fg">
            {t("title")}
          </h2>
          <RunStatusBadge status={run.status} />
          <span className="font-mono text-xs text-fg-subtle" aria-label={t("elapsed")}>
            {formatElapsed(endedAt - startedAt)}
          </span>
          <span className="text-xs text-fg-subtle">{t("provider", { provider: run.provider })}</span>
        </div>
        {running && onCancel ? (
          <Button variant="secondary" size="sm" onClick={onCancel} disabled={cancelling}>
            <CircleSlash aria-hidden className="size-3.5" />
            {cancelling ? t("cancelling") : t("cancel")}
          </Button>
        ) : null}
      </header>

      {reconnecting && running ? <p className="text-xs text-warning">{t("reconnecting")}</p> : null}

      <ol role="log" aria-live="polite" aria-label={t("log")} className="flex max-h-72 flex-col gap-1.5 overflow-y-auto text-sm">
        {events.length === 0 && running ? (
          <li className="flex items-center gap-2 text-fg-muted">
            <Loader2 aria-hidden className="size-4 animate-spin" />
            {t("waiting")}
          </li>
        ) : null}
        {events.map((event) => {
          const { kind, text } = describeEvent(event.payload as Record<string, unknown>);
          const Icon = kind === "tool" ? Wrench : Bot;
          return (
            <li key={event.seq} className="flex gap-2">
              <Icon aria-hidden className="mt-0.5 size-3.5 shrink-0 text-fg-subtle" />
              <span className="font-mono text-[0.6875rem] text-fg-subtle">{t(`kinds.${kindKey(kind)}`)}</span>
              <span className={kind === "text" ? "text-fg-muted" : "text-fg"}>{text}</span>
            </li>
          );
        })}
        {running && events.length > 0 ? (
          <li className="flex items-center gap-2 text-fg-subtle">
            <Loader2 aria-hidden className="size-3.5 animate-spin" />
            {t("working")}
          </li>
        ) : null}
      </ol>

      {run.status === "failed" && run.error ? (
        <p role="alert" className="rounded-lg border border-danger bg-danger-soft px-3 py-2 text-sm text-fg">
          {t("failed", { message: run.error.message })}
        </p>
      ) : null}
      {run.status === "cancelled" ? <p className="text-sm text-fg-muted">{t("cancelled")}</p> : null}
    </section>
  );
}

function kindKey(kind: string): "status" | "text" | "tool" | "subagent" | "denied" {
  return kind === "text" || kind === "tool" || kind === "subagent" || kind === "denied" ? kind : "status";
}
