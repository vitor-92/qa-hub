import { useTranslations } from "next-intl";

/** Tone of a reliability score: below 50 poor, below 75 fair, else good. */
export function scoreTone(score: number): "danger" | "warning" | "success" {
  return score < 50 ? "danger" : score < 75 ? "warning" : "success";
}

const COLORS = { danger: "var(--qa-danger)", warning: "var(--qa-warning)", success: "var(--qa-success)" };

/** A half-circle gauge from 0 to 100. The number and its band are written out too. */
export function ScoreGauge({ score }: { score: number }) {
  const t = useTranslations("agents.repoQuality.dashboard");
  const value = Math.max(0, Math.min(100, score));
  const tone = scoreTone(value);
  const radius = 80;
  const length = Math.PI * radius;
  return (
    <figure className="flex flex-col items-center" aria-label={t("scoreLabel", { score: value })}>
      <svg viewBox="0 0 200 112" className="w-48" role="img" aria-hidden>
        <path d="M 20 100 A 80 80 0 0 1 180 100" fill="none" stroke="var(--qa-line)" strokeWidth="16" strokeLinecap="round" />
        <path
          d="M 20 100 A 80 80 0 0 1 180 100"
          fill="none"
          stroke={COLORS[tone]}
          strokeWidth="16"
          strokeLinecap="round"
          strokeDasharray={`${(value / 100) * length} ${length}`}
        />
        <text x="100" y="92" textAnchor="middle" className="fill-[var(--qa-fg)] font-mono text-[2.25rem] font-semibold">
          {value}
        </text>
      </svg>
      <figcaption className="mt-1 text-center text-xs text-fg-muted">
        <span className="block text-sm font-semibold text-fg" data-testid="reliability-score">
          {t("score", { score: value })}
        </span>
        {t(`band.${tone}`)}
      </figcaption>
    </figure>
  );
}
