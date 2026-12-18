import { readFile, readdir } from "node:fs/promises";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

import { z } from "zod";

import { ProviderError, type AgentProvider, type ProviderRunRequest, type ProviderRunResult } from "./types.ts";
import { isInside } from "./workspace-guard.ts";

/** Recordings shipped with the service: one file per task id. */
export const REPLAY_DIR = path.resolve(import.meta.dirname, "../../evals/fixtures/replay");

const AgentEventSchema = z.discriminatedUnion("type", [
  z.object({ type: z.literal("status"), message: z.string() }),
  z.object({ type: z.literal("text"), text: z.string(), agent: z.string().exactOptional() }),
  z.object({ type: z.literal("tool"), tool: z.string(), summary: z.string(), agent: z.string().exactOptional() }),
  z.object({ type: z.literal("subagent"), name: z.string(), task: z.string() }),
  z.object({ type: z.literal("denied"), tool: z.string(), reason: z.string() }),
]);

/**
 * A recorded run. `output` is the model's answer, or `outputFile` points at a
 * real answer kept in `evals/fixtures/recorded/`, so a recording made from a
 * real model run is stored once.
 */
export const Recording = z
  .object({
    taskId: z.string(),
    /** Where the output came from: a real run (model, date) or written by hand. */
    source: z.string(),
    events: z.array(AgentEventSchema),
    output: z.unknown().optional(),
    outputFile: z.string().optional(),
  })
  .refine((recording) => (recording.output === undefined) !== (recording.outputFile === undefined), {
    error: "a recording needs exactly one of output and outputFile",
  });
export type Recording = z.infer<typeof Recording>;

export interface ReplayOptions {
  dir?: string;
  /** Pause before each recorded event, so a demo shows progress. 0 in tests. */
  delayMs?: number;
}

/**
 * Plays back recorded runs instead of calling a model: the same progress
 * events, then the same output, for any input. For demos and end-to-end
 * tests that need a deterministic, free, offline agent. The runner still
 * validates the output against the task's contract and still runs the static
 * analyzer on a repository, so everything around the model is exercised.
 */
export class ReplayProvider implements AgentProvider {
  readonly id = "replay";
  readonly label = "Replay (recorded runs, no model)";
  readonly capabilities = { repositoryAccess: true, subagents: true, nativeSkills: true };

  private readonly dir: string;
  private readonly delayMs: number;

  constructor(options: ReplayOptions = {}) {
    this.dir = options.dir ?? REPLAY_DIR;
    this.delayMs = Math.max(0, options.delayMs ?? 250);
  }

  async detect() {
    const tasks = await this.recordedTasks().catch(() => []);
    return tasks.length === 0
      ? { available: false, detail: `no recordings in ${this.dir}` }
      : { available: true, detail: `recorded runs for ${tasks.join(", ")}` };
  }

  /** Task ids with a recording, sorted. */
  async recordedTasks(): Promise<string[]> {
    const files = await readdir(this.dir);
    return files
      .filter((file) => file.endsWith(".json"))
      .map((file) => file.replace(/\.json$/, ""))
      .sort();
  }

  /** Loads and checks the recording for a task, resolving `outputFile`. */
  async load(taskId: string): Promise<{ recording: Recording; output: unknown }> {
    if (!/^[a-z0-9-]+$/.test(taskId)) {
      throw new ProviderError("unavailable", `no recording for ${taskId}`);
    }
    const file = path.join(this.dir, `${taskId}.json`);
    let raw: string;
    try {
      raw = await readFile(file, "utf8");
    } catch (error) {
      throw new ProviderError("unavailable", `no recording for ${taskId}`, { cause: error });
    }
    const recording = Recording.parse(JSON.parse(raw));
    if (recording.outputFile === undefined) {
      return { recording, output: recording.output };
    }
    const outputPath = path.resolve(this.dir, recording.outputFile);
    if (!isInside(path.dirname(this.dir), outputPath)) {
      throw new ProviderError("unavailable", `recording for ${taskId} points outside the fixtures`);
    }
    return { recording, output: JSON.parse(await readFile(outputPath, "utf8")) as unknown };
  }

  async run(request: ProviderRunRequest): Promise<ProviderRunResult> {
    const { recording, output } = await this.load(request.taskId);
    request.onEvent({ type: "status", message: `Replaying a recorded run (${recording.source}); no model is called` });

    for (const event of recording.events) {
      if (this.delayMs > 0) {
        await sleep(this.delayMs, undefined, { signal: request.signal });
      }
      request.signal.throwIfAborted();
      request.onEvent(event);
    }

    return {
      output,
      model: "replay",
      turns: recording.events.length,
      usage: { inputTokens: 0, outputTokens: 0, costUsd: 0 },
    };
  }
}
