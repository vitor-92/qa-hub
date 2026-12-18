import { randomUUID } from "node:crypto";

import { z } from "zod";

import {
  ProviderError,
  type AgentEvent,
  type AgentProvider,
  type ProviderRunResult,
  type Usage,
} from "./providers/types.ts";
import { loadSkills } from "./skills.ts";
import type { TaskDefinition } from "./tasks/task.ts";
import { RepositorySource, openWorkspace } from "./workspace/repository.ts";

export interface RunOptions {
  runId?: string;
  signal?: AbortSignal;
  onEvent?: (event: AgentEvent) => void;
  /** Allow `{ kind: "local" }` repositories. Only the CLI and evals do. */
  allowLocalRepositories?: boolean;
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
export async function runTask<I extends z.ZodType, O extends z.ZodType>(
  task: TaskDefinition<I, O>,
  rawInput: unknown,
  provider: AgentProvider,
  options: RunOptions = {},
): Promise<RunOutcome<z.infer<O>>> {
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

  onEvent({ type: "status", message: repository === undefined ? "Preparing" : "Fetching the repository" });
  const workspace = repository === undefined ? undefined : await openWorkspace(repository, options.signal);

  try {
    const skillText = provider.capabilities.nativeSkills ? "" : await loadSkills(task.skills);
    const systemPrompt = skillText === "" ? task.systemPrompt : `${task.systemPrompt}\n\n${skillText}`;

    onEvent({ type: "status", message: `Running on ${provider.label}` });
    const result: ProviderRunResult = await provider.run({
      runId,
      systemPrompt,
      prompt: task.buildPrompt(input),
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

    return {
      runId,
      taskId: task.id,
      provider: provider.id,
      output: output.data,
      usage: result.usage,
      durationMs: Math.round(performance.now() - started),
      ...(result.model === undefined ? {} : { model: result.model }),
      ...(result.turns === undefined ? {} : { turns: result.turns }),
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

function repositoryOf(input: unknown): RepositorySource {
  return RepositorySource.parse((input as { repository?: unknown }).repository);
}
