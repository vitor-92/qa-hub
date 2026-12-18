import { z } from "zod";

/**
 * Output contracts of the agent tasks. They are the single source of truth:
 * the JSON Schema handed to the model for structured output is generated from
 * them, and every result is parsed with them before it leaves this service.
 *
 * Descriptions matter here. They are part of the schema the model reads, so
 * they say what a good value looks like, not just what the field is.
 */

export const Priority = z.enum(["critical", "high", "medium", "low"]);
export type Priority = z.infer<typeof Priority>;

export const DesignTechnique = z.enum([
  "equivalence_partitioning",
  "boundary_values",
  "decision_table",
  "state_transition",
  "pairwise",
  "flow",
  "error_guessing",
  "permissions",
]);

export const AutomationLevel = z.enum(["unit", "integration", "api", "ui", "manual_only"]);

export const TestStep = z.object({
  action: z.string().min(1).describe("One action the tester performs."),
  expected: z
    .string()
    .min(1)
    .describe("The observable result of this action. Never 'works correctly'."),
});

export const TestCase = z.object({
  title: z
    .string()
    .min(8)
    .max(160)
    .describe("Condition and expected outcome, e.g. 'Transfer above daily limit is rejected'."),
  objective: z.string().min(1).describe("Which requirement rule this case protects."),
  technique: DesignTechnique,
  priority: Priority,
  preconditions: z.array(z.string().min(1)).describe("Concrete state and data, never 'a valid user'."),
  steps: z.array(TestStep).min(1),
  testData: z
    .array(z.object({ name: z.string().min(1), value: z.string(), reason: z.string().min(1) }))
    .describe("Each value and why it was chosen."),
  automation: z.object({
    level: AutomationLevel,
    rationale: z.string().min(1),
  }),
  tags: z.array(z.string().min(1)),
});
export type TestCase = z.infer<typeof TestCase>;

export const OpenQuestion = z.object({
  question: z.string().min(1),
  whyItMatters: z.string().min(1).describe("What could go wrong if it is answered by guessing."),
});

export const TestCaseSet = z.object({
  summary: z.string().min(1).describe("Two or three sentences on scope and risk."),
  testCases: z.array(TestCase).min(1),
  openQuestions: z
    .array(OpenQuestion)
    .describe("Ambiguities in the source. Expected results that depend on them are not invented."),
  coverageNotes: z
    .array(z.string())
    .describe("What was deliberately left out and why."),
});
export type TestCaseSet = z.infer<typeof TestCaseSet>;
