import { z } from "zod";

import { TestCaseSet } from "../domain/test-case.ts";
import { UNTRUSTED_INPUT_RULE, asData, defineTask } from "./task.ts";

export const GenerateTestCasesInput = z.object({
  requirement: z
    .string()
    .min(20, "describe the requirement in at least a sentence")
    .max(30_000)
    .describe("User story, acceptance criteria, spec excerpt or API contract."),
  context: z.string().max(10_000).optional().describe("Product or domain context that helps interpret it."),
  maxCases: z.number().int().min(3).max(60).default(20),
  language: z.enum(["en", "pt-BR"]).default("en").describe("Language of the generated test cases."),
});
export type GenerateTestCasesInput = z.infer<typeof GenerateTestCasesInput>;

export const generateTestCases = defineTask({
  id: "generate-test-cases",
  title: "Generate test cases from a requirement",
  description: "Designs executable, prioritized test cases from a user story, spec or API contract.",
  input: GenerateTestCasesInput,
  output: TestCaseSet,
  workspace: "none",
  skills: ["test-case-design"],
  subagents: [],
  limits: { maxTurns: 6, maxBudgetUsd: 1, timeoutMs: 5 * 60_000 },
  systemPrompt: `You are a senior QA engineer who designs test cases for a QA team. Apply the test-case-design skill. Your output is read by testers who will execute it and by engineers who will automate part of it, so every case must be concrete and verifiable.

${UNTRUSTED_INPUT_RULE}`,
  buildPrompt: (input) =>
    [
      `Design at most ${input.maxCases} test cases for the requirement below. Fewer is better when fewer catch the same defects.`,
      `Write titles, steps and notes in ${input.language === "pt-BR" ? "Brazilian Portuguese" : "English"}. Keep enum values in English.`,
      asData("requirement", input.requirement),
      input.context === undefined ? "" : asData("context", input.context),
      "Where the requirement does not say what should happen, add an open question instead of inventing the expected result.",
    ]
      .filter((part) => part !== "")
      .join("\n\n"),
});
