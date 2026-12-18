"use client";

import { useFormatter, useTranslations } from "next-intl";

import type { AgentRunSummary } from "@/lib/api";

/** Scores of a repository's succeeded audits, oldest first. */
export function trendPoints(runs: readonly AgentRunSummary[]): { id: string; at: string; score: number }[] {
  return runs
    .filter((run) => run.status === "succeeded" && typeof run.reliability_score === "number")
    .map((run) => ({ id: run.id, at: run.created_at, score: run.reliability_score as number }))
    .sort((a, b) => a.at.localeCompare(b.at));
}

/** A small line chart of the reliability score across audits of one repository. */
export function ScoreTrend({ runs, repository }: { runs: readonly AgentRunSummary[]; repository: string }) {
  const t = useTranslations("agents.repoQuality.history");
  const format = useFormatter();
  const points = trendPoints(runs);
  if (points.length === 0) {
    return null;
  }
  const width = 260;
  const height = 64;
  const x = (index: number) => (points.length === 1 ? width / 2 : 8 + (index * (width - 16)) / (points.length - 1));
  const y = (score: number) => height - 6 - (score / 100) * (height - 12);
  const path = points.map((point, index) => `${index === 0 ? "M" : "L"} ${x(index)} ${y(point.score)}`).join(" ");
  const first = points[0];
  const last = points[points.length - 1];

  return (
    <figure className="flex flex-col gap-2">
      <figcaption className="text-xs text-fg-muted">
        {t("trend", { repository, count: points.length })}
        {first && last && points.length > 1 ? (
          <span className="ml-1 font-mono">{t("change", { from: first.score, to: last.score })}</span>
        ) : null}
      </figcaption>
      <svg viewBox={`0 0 ${width} ${height}`} className="w-full" role="img" aria-label={t("trendLabel", { scores: points.map((p) => p.score).join(", ") })}>
        <line x1="0" x2={width} y1={y(50)} y2={y(50)} stroke="var(--qa-line)" strokeDasharray="3 3" />
        <path d={path} fill="none" stroke="var(--qa-accent)" strokeWidth="2" />
        {points.map((point, index) => (
          <circle key={point.id} cx={x(index)} cy={y(point.score)} r="3" fill="var(--qa-accent)">
            <title>{`${format.dateTime(new Date(point.at), { dateStyle: "short" })}: ${point.score}`}</title>
          </circle>
        ))}
      </svg>
    </figure>
  );
}
