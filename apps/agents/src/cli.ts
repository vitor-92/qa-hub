/**
 * Runs one task from the command line and prints the validated result.
 *
 *   pnpm agent <task-id> <input.json> [--provider claude-code|codex|ollama|replay] [--out result.json]
 *
 * `--provider replay` (or QA_HUB_REPLAY=true) plays back a recorded run and
 * calls no model.
 *
 * Example:
 *   pnpm agent generate-test-cases evals/fixtures/inputs/transfer-limit.json
 */
import { readFile, writeFile } from "node:fs/promises";
import { parseArgs } from "node:util";

import { createProviders, replayForced, type ProviderId } from "./providers/index.ts";
import { runTask } from "./runner.ts";
import { TASKS, isTaskId } from "./tasks/index.ts";

const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: {
    provider: { type: "string", default: "claude-code" },
    out: { type: "string" },
  },
});

const [taskId, inputFile] = positionals;
if (taskId === undefined || inputFile === undefined || !isTaskId(taskId)) {
  console.error(`usage: pnpm agent <task> <input.json> [--provider id] [--out file]\ntasks: ${[...TASKS.keys()].join(", ")}`);
  process.exit(2);
}

const task = TASKS.get(taskId);
const provider = createProviders().get(replayForced() ? "replay" : (values.provider as ProviderId));
if (task === undefined || provider === undefined) {
  console.error(`unknown provider ${values.provider}`);
  process.exit(2);
}

const input: unknown = JSON.parse(await readFile(inputFile, "utf8"));
const outcome = await runTask(task, input, provider, {
  allowLocalRepositories: true,
  onEvent: (event) => {
    const prefix = event.type === "tool" && event.agent !== undefined ? `  [${event.agent}] ` : "";
    switch (event.type) {
      case "status":
        console.error(`> ${event.message}`);
        break;
      case "tool":
        console.error(`${prefix}  ${event.tool} ${event.summary}`);
        break;
      case "subagent":
        console.error(`  -> subagent ${event.name}: ${event.task}`);
        break;
      case "denied":
        console.error(`  !! denied ${event.tool}: ${event.reason}`);
        break;
      case "text":
        break;
    }
  },
});

const json = JSON.stringify(outcome, null, 2);
if (values.out === undefined) {
  console.log(json);
} else {
  await writeFile(values.out, json);
  console.error(`result written to ${values.out}`);
}
console.error(
  `done in ${(outcome.durationMs / 1000).toFixed(1)}s, ${outcome.turns ?? "?"} turns, ` +
    `~$${outcome.usage.costUsd?.toFixed(3) ?? "n/a"} estimated`,
);
