import { z } from "zod";

import { AutomationLevel, Priority } from "./test-case.ts";

const Evidence = z
  .array(z.string().min(1))
  .min(1)
  .describe("File paths with line numbers, config keys or reproducible counts. No evidence, no finding.");

export const Severity = z.enum(["high", "medium", "low"]);

export const AuditFinding = z.object({
  title: z.string().min(1),
  category: z.enum([
    "untested_code",
    "flaky_test",
    "vacuous_test",
    "test_shape",
    "pipeline",
    "tooling",
    "suspicious_content",
  ]),
  severity: Severity,
  evidence: Evidence,
  impact: z.string().min(1).describe("Why this matters for this codebase specifically."),
  recommendation: z.string().min(1).describe("The smallest change that fixes it."),
});
export type AuditFinding = z.infer<typeof AuditFinding>;

export const RepoAudit = z.object({
  verdict: z
    .string()
    .min(1)
    .describe("Two or three sentences a manager could read: would these tests catch a regression?"),
  stack: z.object({
    languages: z.array(z.string()),
    testFrameworks: z.array(z.string()),
    testCommands: z.array(z.string()).describe("Commands that run the tests, from scripts or CI."),
  }),
  inventory: z
    .array(
      z.object({
        level: AutomationLevel.exclude(["manual_only"]),
        testFiles: z.number().int().nonnegative(),
        testCases: z.number().int().nonnegative().describe("Individual test functions or blocks."),
      }),
    )
    .describe("Counts per level, classified by what each test exercises, not its folder."),
  untestedModules: z.array(
    z.object({
      path: z.string().min(1),
      risk: Severity,
      reason: z.string().min(1),
    }),
  ),
  findings: z.array(AuditFinding),
  strengths: z.array(z.string()).describe("What already works and should be kept."),
  reliabilityScore: z
    .number()
    .int()
    .min(0)
    .max(100)
    .describe("0-100 judgement of how far a green build can be trusted. Explain it in the verdict."),
  limitations: z.array(z.string()).describe("What could not be verified and why."),
});
export type RepoAudit = z.infer<typeof RepoAudit>;

export const TestPlan = z.object({
  currentRisk: z.string().min(1).describe("What could reach production unnoticed today."),
  milestones: z
    .array(
      z.object({
        goal: z.string().min(1).describe("A risk removed, e.g. 'a broken refund calculation fails CI'."),
        size: z.enum(["S", "M", "L"]),
        items: z
          .array(
            z.object({
              target: z.string().min(1).describe("File, function or flow, as specific as possible."),
              level: AutomationLevel,
              priority: Priority,
              cases: z.array(z.string().min(1)).min(1).describe("Test case titles to write."),
            }),
          )
          .min(1),
      }),
    )
    .min(1),
  acceptedRisks: z.array(z.object({ area: z.string(), reason: z.string() })),
  guardrails: z.array(z.string()).describe("CI gates and team rules that keep the gains."),
});
export type TestPlan = z.infer<typeof TestPlan>;
