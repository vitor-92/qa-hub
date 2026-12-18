import { randomUUID } from "node:crypto";

import { z } from "zod";

import {
  createStaticAnalyzer,
  type StaticAnalysisOutcome,
  type StaticAnalyzer,
} from "./analysis/static-analysis.ts";
import {
  ProviderError,
  type AgentEvent,
  type AgentProvider,
  type ProviderRunResult,
  type Usage,
} from "./providers/types.ts";
import { loadSkills } from "./skills.ts";
import type { PromptContext, TaskDefinition } from "./tasks/task.ts";
import { RepositorySource, openWorkspace } from "./workspace/repository.ts";

export interface RunOptions {
  runId?: string;
  signal?: AbortSignal;
  onEvent?: (event: AgentEvent) => void;
  /** Allow `{ kind: "local" }` repositories. Only the CLI and evals do. */
  allowLocalRepositories?: boolean;
  /** Runs `qa-analyze` for tasks that want static facts. Defaults to the binary found on disk. */
  staticAnalyzer?: StaticAnalyzer;
  /**
   * With the replay provider, read this directory instead of cloning the
   * requested repository (`QA_HUB_REPLAY_SKIP_CLONE=true`). Recordings return
   * the same output for any input, so demos and end-to-end tests need no
   * network; static analysis still runs for real on this directory.
   */
  replayWorkspaceDir?: string;
}

export interface RunOutcome<T> {
  runId: string;
  taskId: string;
  provider: string;
  output: T;
  usage: Usage;
  model?: string;
  turns?: number;
  durationMs: number;
  /**
   * The analyzer's facts, for repository tasks that use them. Deterministic
   * numbers the UI can show without trusting the model for them.
   */
  staticAnalysis?: StaticAnalysisOutcome;
}

export class TaskInputError extends Error {
  constructor(readonly issues: z.core.$ZodIssue[]) {
    super(`invalid task input: ${z.prettifyError(new z.ZodError(issues))}`);
    this.name = "TaskInputError";
  }
}

/**
 * Runs one task on one provider: validates the input, prepares the
 * workspace, hands the provider a schema-constrained request, then validates
 * the output again. A provider can never return data that breaks the
 * contract, and every run cleans up its clone even when it fails.
 */
export async function runTask<I extends z.ZodType, O extends z.ZodType, R = z.infer<O>>(
  task: TaskDefinition<I, O, R>,
  rawInput: unknown,
  provider: AgentProvider,
  options: RunOptions = {},
): Promise<RunOutcome<R>> {
  const runId = options.runId ?? randomUUID();
  const onEvent = options.onEvent ?? (() => {});
  const started = performance.now();

  const parsed = task.input.safeParse(rawInput);
  if (!parsed.success) {
    throw new TaskInputError(parsed.error.issues);
  }
  const input = parsed.data;

  if (task.workspace === "repository" && !provider.capabilities.repositoryAccess) {
    throw new ProviderError("unavailable", `${provider.label} cannot read repositories; choose another provider`);
  }

  const repository = task.workspace === "repository" ? repositoryOf(input) : undefined;
  if (repository?.kind === "local" && options.allowLocalRepositories !== true) {
    throw new TaskInputError([
      { code: "custom", path: ["repository", "kind"], message: "local repositories are disabled here", input: "local" },
    ]);
  }

  const skipClone = repository !== undefined && provider.id === "replay" && options.replayWorkspaceDir !== undefined;
  onEvent({
    type: "status",
    message:
      repository === undefined
        ? "Preparing"
        : skipClone
          ? "Replay: reading the bundled fixture repository instead of cloning"
          : "Fetching the repository",
  });
  const workspace =
    repository === undefined
      ? undefined
      : skipClone
        ? await openWorkspace({ kind: "local", path: options.replayWorkspaceDir ?? "" }, options.signal)
        : await openWorkspace(repository, options.signal);

  try {
    const context: PromptContext = {};
    if (workspace !== undefined && task.staticAnalysis === true) {
      context.staticAnalysis = await analyze(workspace.dir, input, options, onEvent);
    }

    const skillText = provider.capabilities.nativeSkills ? "" : await loadSkills(task.skills);
    const systemPrompt = skillText === "" ? task.systemPrompt : `${task.systemPrompt}\n\n${skillText}`;

    onEvent({ type: "status", message: `Running on ${provider.label}` });
    const result: ProviderRunResult = await provider.run({
      runId,
      taskId: task.id,
      systemPrompt,
      prompt: task.buildPrompt(input, context),
      outputSchema: outputSchemaOf(task.output),
      skills: task.skills,
      subagents: provider.capabilities.subagents ? task.subagents : [],
      limits: task.limits,
      signal: options.signal ?? new AbortController().signal,
      onEvent,
      ...(workspace === undefined ? {} : { workspaceDir: workspace.dir }),
    });

    const output = task.output.safeParse(result.output);
    if (!output.success) {
      throw new ProviderError(
        "invalid_output",
        `${provider.label} returned output that breaks the ${task.id} contract: ${z.prettifyError(output.error)}`,
      );
    }

    const final = task.finalize === undefined ? (output.data as R) : task.finalize(output.data, input);

    return {
      runId,
      taskId: task.id,
      provider: provider.id,
      output: final,
      usage: result.usage,
      durationMs: Math.round(performance.now() - started),
      ...(result.model === undefined ? {} : { model: result.model }),
      ...(result.turns === undefined ? {} : { turns: result.turns }),
      ...(context.staticAnalysis === undefined ? {} : { staticAnalysis: context.staticAnalysis }),
    };
  } finally {
    await workspace?.dispose();
  }
}

/** JSON Schema for structured output, generated from the zod contract. */
export function outputSchemaOf(schema: z.ZodType): Record<string, unknown> {
  // The provider is asked for exactly what the output contract accepts.
  const jsonSchema = z.toJSONSchema(schema, { io: "output" }) as Record<string, unknown>;
  delete jsonSchema.$schema;
  return jsonSchema;
}

async function analyze(
  workspaceDir: string,
  input: unknown,
  options: RunOptions,
  onEvent: (event: AgentEvent) => void,
): Promise<StaticAnalysisOutcome> {
  onEvent({ type: "status", message: "Running static analysis (qa-analyze)" });
  const analyzer = options.staticAnalyzer ?? createStaticAnalyzer();
  const coverageReport = (input as { coverageReport?: unknown }).coverageReport;
  const outcome = await analyzer.analyze({
    workspaceDir,
    ...(typeof coverageReport === "string" ? { coverageReport } : {}),
    ...(options.signal === undefined ? {} : { signal: options.signal }),
  });
  options.signal?.throwIfAborted();

  if (outcome.status === "ok") {
    const { summary, analyzer: meta, coverage } = outcome.facts;
    const lines = coverage[0]?.totals.linePercent;
    onEvent({
      type: "status",
      message:
        `Static analysis: ${summary.testFiles} test files, ${summary.testCases} cases, ${summary.smells} smells, ` +
        `${summary.untestedModules} likely untested modules` +
        (lines === undefined || lines === null ? "" : `, ${lines}% lines covered`) +
        ` (${meta.elapsedMs} ms)`,
    });
  } else {
    onEvent({
      type: "status",
      message: `Static analysis ${outcome.status}: ${outcome.reason}. The model will build the inventory itself.`,
    });
  }
  return outcome;
}

function repositoryOf(input: unknown): RepositorySource {
  return RepositorySource.parse((input as { repository?: unknown }).repository);
}
