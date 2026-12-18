/**
 * Runs the eval suite against a real provider and prints a scorecard.
 *
 *   pnpm evals [--provider claude-code] [--case audit-tiny-shop] [--repeat 3]
 *
 * Evals call a real model and spend real usage, so they are not part of
 * `pnpm test`. Results are written to evals/results/ for comparison across
 * prompt, skill or model changes.
 */
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { parseArgs } from "node:util";

import { createProviders, type ProviderId } from "../src/providers/index.ts";
import { runTask } from "../src/runner.ts";
import { auditRepository, generateTestCases, writeTestDocumentation } from "../src/tasks/index.ts";
import { WriteTestDocumentationInput } from "../src/tasks/write-test-documentation.ts";
import { gradeTinyShopAudit } from "./graders/audit-repository.ts";
import { gradeTransferLimit } from "./graders/generate-test-cases.ts";
import { gradeCheckoutReleaseReport } from "./graders/write-test-documentation.ts";
import type { Grade } from "./graders/grader.ts";

const here = import.meta.dirname;
const fixture = (...parts: string[]) => path.join(here, "fixtures", ...parts);

interface EvalCase {
  id: string;
  run: (provider: ProviderId) => Promise<{ grade: Grade; costUsd?: number; durationMs: number; output: unknown }>;
}

const providers = createProviders();

const CASES: EvalCase[] = [
  {
    id: "test-cases-transfer-limit",
    run: async (providerId) => {
      const input: unknown = JSON.parse(await readFile(fixture("inputs", "transfer-limit.json"), "utf8"));
      const outcome = await runTask(generateTestCases, input, providerOrThrow(providerId));
      return { ...summarize(outcome), grade: gradeTransferLimit(outcome.output) };
    },
  },
  {
    id: "audit-tiny-shop",
    run: async (providerId) => {
      const input = { repository: { kind: "local", path: fixture("repos", "tiny-shop") } };
      const outcome = await runTask(auditRepository, input, providerOrThrow(providerId), {
        allowLocalRepositories: true,
        onEvent: (event) => {
          if (event.type === "denied") console.error(`   guard denied ${event.tool}: ${event.reason}`);
          if (event.type === "status" && event.message.startsWith("Static analysis")) console.error(`   ${event.message}`);
        },
      });
      return { ...summarize(outcome), grade: gradeTinyShopAudit(outcome.output) };
    },
  },
  {
    id: "release-report-checkout",
    run: async (providerId) => {
      const input = WriteTestDocumentationInput.parse(
        JSON.parse(await readFile(fixture("inputs", "release-report-checkout.json"), "utf8")),
      );
      const outcome = await runTask(writeTestDocumentation, input, providerOrThrow(providerId));
      return { ...summarize(outcome), grade: gradeCheckoutReleaseReport(outcome.output, input) };
    },
  },
];

function providerOrThrow(id: ProviderId) {
  const provider = providers.get(id);
  if (provider === undefined) throw new Error(`unknown provider ${id}`);
  return provider;
}

function summarize(outcome: { output: unknown; durationMs: number; usage: { costUsd?: number } }) {
  return {
    output: outcome.output,
    durationMs: outcome.durationMs,
    ...(outcome.usage.costUsd === undefined ? {} : { costUsd: outcome.usage.costUsd }),
  };
}

const { values } = parseArgs({
  options: {
    provider: { type: "string", default: "claude-code" },
    case: { type: "string" },
    repeat: { type: "string", default: "1" },
  },
});

const selected = CASES.filter((evalCase) => values.case === undefined || evalCase.id === values.case);
const repeat = Number(values.repeat);
const results = [];

for (const evalCase of selected) {
  for (let attempt = 1; attempt <= repeat; attempt++) {
    console.error(`> ${evalCase.id} (${attempt}/${repeat}) on ${values.provider}`);
    try {
      const result = await evalCase.run(values.provider as ProviderId);
      results.push({ case: evalCase.id, attempt, ...result });
      for (const c of result.grade.checks) {
        console.error(`   ${c.passed ? "PASS" : "FAIL"}  ${c.name}${c.detail === undefined ? "" : ` (${c.detail})`}`);
      }
      console.error(
        `   score ${(result.grade.score * 100).toFixed(0)}%  ` +
          `${(result.durationMs / 1000).toFixed(0)}s  ~$${result.costUsd?.toFixed(2) ?? "n/a"}`,
      );
    } catch (error) {
      console.error(`   ERROR ${error instanceof Error ? error.message : String(error)}`);
      results.push({ case: evalCase.id, attempt, error: String(error) });
    }
  }
}

await mkdir(path.join(here, "results"), { recursive: true });
const file = path.join(here, "results", `${new Date().toISOString().replaceAll(":", "-")}-${values.provider}.json`);
await writeFile(file, JSON.stringify(results, null, 2));
console.error(`\nresults: ${file}`);
