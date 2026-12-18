import { z } from "zod";

import {
  DocumentKind,
  Locale,
  TestDocument,
  renderTestDocument,
  requiredHeadings,
  type RenderedTestDocument,
} from "../domain/test-documentation.ts";
import { UNTRUSTED_INPUT_RULE, asData, defineTask } from "./task.ts";

/** Largest structured data accepted, in characters of JSON. */
export const MAX_DOCUMENT_DATA = 200_000;

export const WriteTestDocumentationInput = z.object({
  kind: DocumentKind,
  title: z.string().min(3).max(200),
  context: z
    .string()
    .min(20, "describe the product, release or scope in at least a sentence")
    .max(30_000)
    .describe("Free text: product, release, scope, constraints, team, dates, decisions already made."),
  data: z
    .record(z.string(), z.unknown())
    .refine((data) => JSON.stringify(data).length <= MAX_DOCUMENT_DATA, `at most ${MAX_DOCUMENT_DATA} characters of JSON`)
    .optional()
    .describe(
      "Structured facts as JSON, e.g. testCases, cycleResults, defects, auditFindings. Numbers in the document come from here or from the context.",
    ),
  locale: Locale.default("en").describe("Language of the document."),
  audience: z.string().max(200).optional().describe("Who reads it, e.g. 'engineering and product managers'."),
});
export type WriteTestDocumentationInput = z.infer<typeof WriteTestDocumentationInput>;

const KIND_BRIEF: Record<DocumentKind, string> = {
  test_plan:
    "a test plan: what will be tested for this release or feature, how, by whom, when, and how the team decides it is done",
  test_strategy:
    "a test strategy: the lasting approach to testing this product, across releases, that individual test plans follow",
  release_test_report:
    "a release test report (test completion report): what was tested, the results, the open defects, deviations from the plan, and a go / go with conditions / no-go recommendation tied to the exit criteria and open defects",
};

export const writeTestDocumentation = defineTask({
  id: "write-test-documentation",
  title: "Write test documentation",
  description: "Writes a test plan, a test strategy or a release test report from context and test results.",
  input: WriteTestDocumentationInput,
  output: TestDocument,
  workspace: "none",
  skills: ["test-documentation"],
  subagents: [],
  limits: { maxTurns: 6, maxBudgetUsd: 1, timeoutMs: 5 * 60_000 },
  systemPrompt: `You are a QA lead who writes test documentation that people read and act on. Follow the test-documentation skill. Be specific to the product and the data you are given; a sentence that fits any project adds nothing.

Facts come only from the input. Do not invent counts, percentages, dates, names or defect ids.

${UNTRUSTED_INPUT_RULE}`,
  buildPrompt: (input) =>
    [
      `Write ${KIND_BRIEF[input.kind]}.`,
      `Title: ${asData("title", input.title)}`,
      `Write everything in ${input.locale === "pt-BR" ? "Brazilian Portuguese" : "English"}; enum values stay in English.`,
      input.audience === undefined ? "" : `Readers: ${asData("audience", input.audience)}`,
      `Start \`sections\` with these headings, in this order, written exactly like this:\n${requiredHeadings(input.kind, input.locale)
        .map((heading) => `- ${heading}`)
        .join("\n")}\nAdd other sections after them only when the input gives you something worth saying. Risks and open questions have their own fields; do not repeat them as sections.`,
      asData("context", input.context),
      input.data === undefined
        ? "No structured data was provided. Do not state results, counts or percentages that are not written in the context."
        : `Structured data:\n${asData("data", JSON.stringify(input.data, null, 2))}`,
      "Every number in the document must appear in the context or the data, or be computed from them. Give a percentage only with the counts it comes from, e.g. '19 of 24 (79.2%)', rounded to one decimal. When the document needs a number the input does not give, write that it is not available and add an open question.",
    ]
      .filter((part) => part !== "")
      .join("\n\n"),
  finalize: (output, input): RenderedTestDocument => ({
    ...output,
    markdown: renderTestDocument(output, input.locale),
  }),
});
