import { z } from "zod";

import { Severity } from "./repo-audit.ts";
import { OpenQuestion } from "./test-case.ts";

/**
 * Test documentation in the IEEE 829 / ISO/IEC/IEEE 29119-3 tradition, cut
 * down to what a team reads: a plan for one release or feature, a strategy
 * for a product, and a completion report for a release.
 */
export const DocumentKind = z.enum(["test_plan", "test_strategy", "release_test_report"]);
export type DocumentKind = z.infer<typeof DocumentKind>;

export const Locale = z.enum(["en", "pt-BR"]);
export type Locale = z.infer<typeof Locale>;

/**
 * Sections every document of a kind must have, in order, with the heading to
 * use per locale. The prompt asks for these headings verbatim and the eval
 * grader checks them, so a document is comparable across runs and Confluence
 * pages keep the same outline.
 */
export const REQUIRED_SECTIONS: Record<DocumentKind, readonly { en: string; "pt-BR": string }[]> = {
  test_plan: [
    { en: "Scope", "pt-BR": "Escopo" },
    { en: "Approach", "pt-BR": "Abordagem" },
    { en: "Entry and exit criteria", "pt-BR": "Critérios de entrada e saída" },
    { en: "Environments and test data", "pt-BR": "Ambientes e dados de teste" },
    { en: "Schedule and responsibilities", "pt-BR": "Cronograma e responsabilidades" },
    { en: "Deliverables", "pt-BR": "Entregáveis" },
  ],
  test_strategy: [
    { en: "Objectives", "pt-BR": "Objetivos" },
    { en: "Test levels", "pt-BR": "Níveis de teste" },
    { en: "Test types", "pt-BR": "Tipos de teste" },
    { en: "Automation approach", "pt-BR": "Abordagem de automação" },
    { en: "Environments and data", "pt-BR": "Ambientes e dados" },
    { en: "Quality gates and metrics", "pt-BR": "Critérios de qualidade e métricas" },
  ],
  release_test_report: [
    { en: "Scope tested", "pt-BR": "Escopo testado" },
    { en: "Results", "pt-BR": "Resultados" },
    { en: "Defects", "pt-BR": "Defeitos" },
    { en: "Deviations from the plan", "pt-BR": "Desvios do plano" },
    { en: "Release recommendation", "pt-BR": "Recomendação de liberação" },
  ],
};

export function requiredHeadings(kind: DocumentKind, locale: Locale): string[] {
  return REQUIRED_SECTIONS[kind].map((section) => section[locale]);
}

export const DocumentSection = z.object({
  heading: z.string().min(1).max(120).describe("Section heading, without '#'. Required sections use the exact heading given."),
  markdown: z
    .string()
    .min(1)
    .describe("Section body in Markdown: paragraphs, lists, tables. No top-level headings; '###' subheadings are fine."),
});

export const DocumentRisk = z.object({
  risk: z.string().min(1).describe("What could go wrong, specific to this product or release."),
  likelihood: Severity,
  impact: Severity,
  mitigation: z.string().min(1).describe("What the team does about it, or 'accepted' with the reason."),
});

export const TestDocument = z.object({
  title: z.string().min(1).max(200),
  summary: z
    .string()
    .min(1)
    .describe("Three to five sentences a manager can act on. For a report: the verdict and the numbers behind it."),
  sections: z.array(DocumentSection).min(1),
  risks: z.array(DocumentRisk).describe("Quality and schedule risks, most serious first."),
  openQuestions: z
    .array(OpenQuestion)
    .describe("Facts the document needs but the input did not give. Never fill these gaps with invented numbers."),
});
export type TestDocument = z.infer<typeof TestDocument>;

/** The task's result: the structured document and the same content rendered as Markdown. */
export const RenderedTestDocument = TestDocument.extend({
  markdown: z.string().min(1).describe("The whole document as Markdown, ready to publish."),
});
export type RenderedTestDocument = z.infer<typeof RenderedTestDocument>;

const LABELS = {
  en: {
    summary: "Summary",
    risks: "Risks",
    risk: "Risk",
    likelihood: "Likelihood",
    impact: "Impact",
    mitigation: "Mitigation",
    openQuestions: "Open questions",
    severity: { high: "high", medium: "medium", low: "low" },
  },
  "pt-BR": {
    summary: "Resumo",
    risks: "Riscos",
    risk: "Risco",
    likelihood: "Probabilidade",
    impact: "Impacto",
    mitigation: "Mitigação",
    openQuestions: "Questões em aberto",
    severity: { high: "alta", medium: "média", low: "baixa" },
  },
} as const;

/** Renders a document as Markdown, deterministically. The model never writes this. */
export function renderTestDocument(document: TestDocument, locale: Locale): string {
  const labels = LABELS[locale];
  const cell = (text: string) => text.replaceAll("|", "\\|").replaceAll(/\r?\n/g, " ");
  const parts = [`# ${document.title}`, `## ${labels.summary}`, document.summary];

  for (const section of document.sections) {
    parts.push(`## ${section.heading}`, section.markdown.trim());
  }

  if (document.risks.length > 0) {
    parts.push(
      `## ${labels.risks}`,
      [
        `| ${labels.risk} | ${labels.likelihood} | ${labels.impact} | ${labels.mitigation} |`,
        "|---|---|---|---|",
        ...document.risks.map(
          (risk) =>
            `| ${cell(risk.risk)} | ${labels.severity[risk.likelihood]} | ${labels.severity[risk.impact]} | ${cell(risk.mitigation)} |`,
        ),
      ].join("\n"),
    );
  }

  if (document.openQuestions.length > 0) {
    parts.push(
      `## ${labels.openQuestions}`,
      document.openQuestions.map((question) => `- **${question.question}** ${question.whyItMatters}`).join("\n"),
    );
  }

  return `${parts.join("\n\n")}\n`;
}
