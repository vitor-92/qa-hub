"use client";

import type { ReactNode } from "react";
import { Sparkles } from "lucide-react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import type { RepoAudit } from "@/features/agents/outputs";

import { FINDING_CATEGORIES, bySeverity, groupByCategory, severityTone } from "./labels";
import { ScoreGauge } from "./score-gauge";

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div>
      <h3 className="mb-2 text-sm font-semibold text-fg">{title}</h3>
      {children}
    </div>
  );
}

/** The model's judgement of the repository: score, verdict, findings with evidence. */
export function AiAssessment({ audit }: { audit: RepoAudit }) {
  const t = useTranslations("agents.repoQuality.assessed");
  const tCategory = useTranslations("agents.repoQuality.categories");
  const tSeverity = useTranslations("agents.repoQuality.severity");
  const category = (value: string) =>
    (FINDING_CATEGORIES as readonly string[]).includes(value) ? tCategory(value as (typeof FINDING_CATEGORIES)[number]) : value;
  const groups = groupByCategory(audit.findings);
  const untested = [...audit.untestedModules].sort(bySeverity((module) => module.risk));

  return (
    <section
      aria-labelledby="ai-assessment"
      data-testid="ai-assessment"
      className="rounded-xl border border-accent/40 bg-surface p-5 sm:p-6"
    >
      <header className="mb-4 flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 id="ai-assessment" className="flex items-center gap-2 text-base font-semibold text-fg">
            <Sparkles aria-hidden className="size-4 text-accent" />
            {t("title")}
          </h2>
          <p className="mt-1 text-sm text-fg-muted">{t("description")}</p>
        </div>
        <Badge tone="accent">{t("badge")}</Badge>
      </header>

      <div className="flex flex-col gap-6">
        <div className="flex flex-col items-center gap-5 sm:flex-row sm:items-start">
          <ScoreGauge score={audit.reliabilityScore} />
          <div className="flex min-w-0 flex-1 flex-col gap-3">
            <p className="text-sm leading-relaxed text-fg" data-testid="audit-verdict">
              {audit.verdict}
            </p>
            <dl className="grid gap-2 text-sm sm:grid-cols-3">
              <div>
                <dt className="text-xs text-fg-muted">{t("languages")}</dt>
                <dd className="text-fg">{audit.stack.languages.join(", ") || "-"}</dd>
              </div>
              <div>
                <dt className="text-xs text-fg-muted">{t("frameworks")}</dt>
                <dd className="text-fg">{audit.stack.testFrameworks.join(", ") || "-"}</dd>
              </div>
              <div>
                <dt className="text-xs text-fg-muted">{t("commands")}</dt>
                <dd className="flex flex-col font-mono text-xs text-fg">
                  {audit.stack.testCommands.length === 0 ? "-" : audit.stack.testCommands.map((command) => <span key={command}>{command}</span>)}
                </dd>
              </div>
            </dl>
          </div>
        </div>

        <Section title={t("findings", { count: audit.findings.length })}>
          {groups.length === 0 ? (
            <p className="text-sm text-fg-muted">{t("noFindings")}</p>
          ) : (
            <div className="flex flex-col gap-4">
              {groups.map((group) => (
                <div key={group.category}>
                  <h4 className="mb-2 text-xs font-semibold uppercase tracking-wide text-fg-muted">{category(group.category)}</h4>
                  <ul className="flex flex-col gap-3">
                    {[...group.items].sort(bySeverity((finding) => finding.severity)).map((finding, index) => (
                      <li
                        key={`${finding.title}-${index}`}
                        data-testid="audit-finding"
                        className="rounded-lg border border-line bg-canvas p-4"
                      >
                        <div className="flex flex-wrap items-center gap-2">
                          <Badge tone={severityTone(finding.severity)}>{tSeverity(finding.severity)}</Badge>
                          <p className="text-sm font-medium text-fg">{finding.title}</p>
                        </div>
                        <dl className="mt-3 grid gap-2 text-sm">
                          <div>
                            <dt className="text-xs text-fg-muted">{t("evidence")}</dt>
                            <dd>
                              <ul className="flex flex-col gap-0.5">
                                {finding.evidence.map((item) => (
                                  <li key={item} className="break-all font-mono text-xs text-fg">
                                    {item}
                                  </li>
                                ))}
                              </ul>
                            </dd>
                          </div>
                          <div>
                            <dt className="text-xs text-fg-muted">{t("impact")}</dt>
                            <dd className="text-fg">{finding.impact}</dd>
                          </div>
                          <div>
                            <dt className="text-xs text-fg-muted">{t("recommendation")}</dt>
                            <dd className="text-fg">{finding.recommendation}</dd>
                          </div>
                        </dl>
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
            </div>
          )}
        </Section>

        {untested.length > 0 ? (
          <Section title={t("untested")}>
            <ul className="flex flex-col divide-y divide-line text-sm">
              {untested.map((module) => (
                <li key={module.path} className="flex flex-wrap items-baseline gap-x-3 gap-y-1 py-2">
                  <Badge tone={severityTone(module.risk)}>{t("risk", { risk: tSeverity(module.risk) })}</Badge>
                  <code className="break-all font-mono text-xs text-fg">{module.path}</code>
                  <span className="text-fg-muted">{module.reason}</span>
                </li>
              ))}
            </ul>
          </Section>
        ) : null}

        <div className="grid gap-5 md:grid-cols-2">
          <Section title={t("strengths")}>
            {audit.strengths.length === 0 ? (
              <p className="text-sm text-fg-muted">-</p>
            ) : (
              <ul className="list-disc space-y-1 pl-5 text-sm text-fg">
                {audit.strengths.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            )}
          </Section>
          <Section title={t("limitations")}>
            {audit.limitations.length === 0 ? (
              <p className="text-sm text-fg-muted">-</p>
            ) : (
              <ul className="list-disc space-y-1 pl-5 text-sm text-fg">
                {audit.limitations.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            )}
          </Section>
        </div>
      </div>
    </section>
  );
}
