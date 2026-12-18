"use client";

import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import type { TestPlan } from "@/features/agents/outputs";

import { TEST_LEVELS, bySeverity, severityTone } from "./labels";

/** A prioritized plan to close the audit's gaps, milestone by milestone. */
export function PlanView({ plan }: { plan: TestPlan }) {
  const t = useTranslations("agents.repoQuality.plan");
  const tLevel = useTranslations("agents.repoQuality.levels");
  const tPriority = useTranslations("agents.repoQuality.priority");
  const level = (value: string) =>
    (TEST_LEVELS as readonly string[]).includes(value) ? tLevel(value as (typeof TEST_LEVELS)[number]) : value;

  return (
    <div className="flex flex-col gap-5" data-testid="test-plan">
      <div>
        <h3 className="text-sm font-semibold text-fg">{t("currentRisk")}</h3>
        <p className="mt-1 text-sm text-fg">{plan.currentRisk}</p>
      </div>
      <ol className="flex flex-col gap-4">
        {plan.milestones.map((milestone, index) => (
          <li key={`${milestone.goal}-${index}`} className="rounded-lg border border-line bg-canvas p-4">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-mono text-xs text-fg-subtle">{t("milestone", { number: index + 1 })}</span>
              <Badge tone="neutral">{t("size", { size: milestone.size })}</Badge>
            </div>
            <p className="mt-1 text-sm font-medium text-fg">{milestone.goal}</p>
            <ul className="mt-3 flex flex-col gap-3">
              {[...milestone.items].sort(bySeverity((item) => item.priority)).map((item, itemIndex) => (
                <li key={`${item.target}-${itemIndex}`} className="text-sm">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge tone={severityTone(item.priority)}>{tPriority(item.priority)}</Badge>
                    <Badge tone="muted">{level(item.level)}</Badge>
                    <code className="break-all font-mono text-xs text-fg">{item.target}</code>
                  </div>
                  <ul className="mt-1 list-disc pl-5 text-fg-muted">
                    {item.cases.map((title) => (
                      <li key={title}>{title}</li>
                    ))}
                  </ul>
                </li>
              ))}
            </ul>
          </li>
        ))}
      </ol>
      {plan.acceptedRisks.length > 0 ? (
        <div>
          <h3 className="text-sm font-semibold text-fg">{t("acceptedRisks")}</h3>
          <dl className="mt-1 flex flex-col gap-1 text-sm">
            {plan.acceptedRisks.map((risk) => (
              <div key={risk.area}>
                <dt className="inline font-medium text-fg">{risk.area}: </dt>
                <dd className="inline text-fg-muted">{risk.reason}</dd>
              </div>
            ))}
          </dl>
        </div>
      ) : null}
      {plan.guardrails.length > 0 ? (
        <div>
          <h3 className="text-sm font-semibold text-fg">{t("guardrails")}</h3>
          <ul className="mt-1 list-disc space-y-1 pl-5 text-sm text-fg">
            {plan.guardrails.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}
