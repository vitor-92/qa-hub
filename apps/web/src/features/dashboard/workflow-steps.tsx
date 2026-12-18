import type { Route } from "next";
import Link from "next/link";
import type { Messages } from "next-intl";
import { ArrowRight } from "lucide-react";
import { getTranslations } from "next-intl/server";

import { Card } from "@/components/ui/card";

type StepId = keyof Messages["dashboard"]["workflow"]["steps"];

const steps: readonly { id: StepId; href: Route }[] = [
  { id: "analyze", href: "/repo-quality" },
  { id: "generate", href: "/ai-studio" },
  { id: "execute", href: "/tests/cycles" },
];

/** The path through the product, from reading a repository to reporting on a test cycle. */
export async function WorkflowSteps() {
  const t = await getTranslations("dashboard.workflow");

  return (
    <Card title={t("title")}>
      <ol className="flex flex-col gap-2">
        {steps.map((step, index) => (
          <li key={step.id}>
            <Link
              href={step.href}
              className="group flex items-center gap-4 rounded-lg border border-line p-3 transition-colors hover:border-line-strong hover:bg-surface-raised"
            >
              <span
                aria-hidden
                className="grid size-8 shrink-0 place-items-center rounded-lg bg-accent-soft font-mono text-sm font-semibold text-accent"
              >
                {index + 1}
              </span>
              <span className="min-w-0 flex-1">
                <span className="block text-sm font-medium text-fg">{t(`steps.${step.id}.title`)}</span>
                <span className="mt-0.5 block text-sm text-fg-muted">{t(`steps.${step.id}.body`)}</span>
              </span>
              <ArrowRight
                aria-hidden
                className="size-4 shrink-0 text-fg-subtle transition-transform group-hover:translate-x-0.5 group-hover:text-fg"
              />
            </Link>
          </li>
        ))}
      </ol>
    </Card>
  );
}
