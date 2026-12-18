"use client";

import { Gauge } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import type { StaticAnalysis } from "@/features/agents/outputs";

import { TEST_LEVELS, severityTone } from "./labels";

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg border border-line bg-canvas px-3 py-2">
      <dt className="text-xs text-fg-muted">{label}</dt>
      <dd className="font-mono text-lg font-semibold text-fg">{value}</dd>
    </div>
  );
}

/**
 * What `qa-analyze` measured: counted from the files, the same on every run.
 * Shown apart from the model's assessment so a reader knows which is which.
 */
export function MeasuredFacts({ analysis }: { analysis: StaticAnalysis | null }) {
  const t = useTranslations("agents.repoQuality.measured");
  const tLevel = useTranslations("agents.repoQuality.levels");
  const format = useFormatter();
  const level = (value: string) => ((TEST_LEVELS as readonly string[]).includes(value) ? tLevel(value as (typeof TEST_LEVELS)[number]) : value);
  const percent = (value: number | null) => (value === null ? "-" : format.number(value / 100, { style: "percent", maximumFractionDigits: 1 }));

  return (
    <section
      aria-labelledby="measured-facts"
      data-testid="measured-facts"
      className="rounded-xl border border-line bg-surface p-5 sm:p-6"
    >
      <header className="mb-4 flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 id="measured-facts" className="flex items-center gap-2 text-base font-semibold text-fg">
            <Gauge aria-hidden className="size-4 text-success" />
            {t("title")}
          </h2>
          <p className="mt-1 text-sm text-fg-muted">{t("description")}</p>
        </div>
        <Badge tone="success">{t("badge")}</Badge>
      </header>

      {analysis === null ? (
        <p className="text-sm text-fg-muted">{t("none")}</p>
      ) : analysis.status !== "ok" ? (
        <p className="text-sm text-fg-muted">{t("unavailable", { reason: analysis.reason || "-" })}</p>
      ) : (
        <div className="flex flex-col gap-5">
          <dl className="grid grid-cols-2 gap-2 sm:grid-cols-5">
            <Stat label={t("testFiles")} value={format.number(analysis.facts.summary.testFiles)} />
            <Stat label={t("testCases")} value={format.number(analysis.facts.summary.testCases)} />
            <Stat label={t("sourceFiles")} value={format.number(analysis.facts.summary.sourceFiles)} />
            <Stat label={t("smells")} value={format.number(analysis.facts.summary.smells)} />
            <Stat label={t("untested")} value={format.number(analysis.facts.summary.untestedModules)} />
          </dl>

          <div className="grid gap-5 lg:grid-cols-2">
            <div>
              <h3 className="mb-2 text-sm font-semibold text-fg">{t("byLevel")}</h3>
              {analysis.facts.testsByLevel.length === 0 ? (
                <p className="text-sm text-fg-muted">{t("noTests")}</p>
              ) : (
                <table className="w-full text-sm">
                  <thead className="text-left text-xs text-fg-muted">
                    <tr>
                      <th scope="col" className="py-1 font-medium">{t("level")}</th>
                      <th scope="col" className="py-1 text-right font-medium">{t("testFiles")}</th>
                      <th scope="col" className="py-1 text-right font-medium">{t("testCases")}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {analysis.facts.testsByLevel.map((row) => (
                      <tr key={row.level}>
                        <th scope="row" className="py-1.5 text-left font-normal text-fg">{level(row.level)}</th>
                        <td className="py-1.5 text-right font-mono">{format.number(row.testFiles)}</td>
                        <td className="py-1.5 text-right font-mono">{format.number(row.testCases)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
            <dl className="grid content-start gap-3 text-sm">
              <div>
                <dt className="text-xs text-fg-muted">{t("frameworks")}</dt>
                <dd className="text-fg">{analysis.facts.frameworks.join(", ") || "-"}</dd>
              </div>
              <div>
                <dt className="text-xs text-fg-muted">{t("ci")}</dt>
                <dd className="text-fg">
                  {analysis.facts.ci.providers.length === 0
                    ? t("noCi")
                    : t("ciProviders", {
                        providers: analysis.facts.ci.providers.join(", "),
                        runsTests: analysis.facts.ci.runsTests ? "yes" : "no",
                      })}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-fg-muted">{t("coverage")}</dt>
                <dd className="text-fg">
                  {analysis.facts.coverage.length === 0 ? (
                    t("noCoverage")
                  ) : (
                    <ul>
                      {analysis.facts.coverage.map((report, index) => (
                        <li key={`${report.format}-${index}`}>
                          {t("coverageLine", {
                            format: report.format,
                            lines: percent(report.linePercent),
                            hit: report.linesHit,
                            found: report.linesFound,
                            branches: percent(report.branchPercent),
                          })}
                        </li>
                      ))}
                    </ul>
                  )}
                </dd>
              </div>
            </dl>
          </div>

          {analysis.facts.smells.shown.length > 0 ? (
            <div>
              <h3 className="mb-2 text-sm font-semibold text-fg">
                {t("topSmells", { shown: analysis.facts.smells.shown.length, total: analysis.facts.smells.total })}
              </h3>
              <ul className="flex flex-col divide-y divide-line text-sm">
                {analysis.facts.smells.shown.map((smell, index) => (
                  <li key={`${smell.path}:${smell.line}:${index}`} className="flex flex-wrap items-baseline gap-x-3 gap-y-1 py-2">
                    <Badge tone={severityTone(smell.severity)}>{smell.kind}</Badge>
                    <code className="font-mono text-xs text-fg">{`${smell.path}:${smell.line}`}</code>
                    <span className="text-fg-muted">{smell.message}</span>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          {analysis.facts.analyzerVersion ? (
            <p className="text-xs text-fg-subtle">{t("analyzer", { version: analysis.facts.analyzerVersion })}</p>
          ) : null}
        </div>
      )}
    </section>
  );
}
