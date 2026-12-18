import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";

import { afterAll, describe, expect, it } from "vitest";

import { runTask } from "../runner.ts";
import { TASKS, type TaskId } from "../tasks/index.ts";
import { FakeAnalyzer } from "../testing/fake-analyzer.ts";
import { ReplayProvider } from "./replay.ts";
import { ProviderError, type AgentEvent, type ProviderRunRequest } from "./types.ts";

const INPUTS = path.resolve(import.meta.dirname, "../../evals/fixtures/inputs");
const TINY_SHOP = path.resolve(import.meta.dirname, "../../evals/fixtures/repos/tiny-shop");

/** The CLI input file for each task, as used in the README and docs. */
const INPUT_FILES: Record<TaskId, string> = {
  "generate-test-cases": "transfer-limit.json",
  "audit-repository": "audit-tiny-shop.json",
  "design-tests-from-repository": "design-tests-tiny-shop.json",
  "plan-test-gaps": "plan-test-gaps-tiny-shop.json",
  "write-test-documentation": "release-report-checkout.json",
};

async function inputFor(taskId: TaskId): Promise<unknown> {
  const input = JSON.parse(await readFile(path.join(INPUTS, INPUT_FILES[taskId]), "utf8")) as Record<string, unknown>;
  return "repository" in input ? { ...input, repository: { kind: "local", path: TINY_SHOP } } : input;
}

function request(taskId: string, overrides: Partial<ProviderRunRequest> = {}): ProviderRunRequest {
  return {
    runId: "run-1",
    taskId,
    systemPrompt: "",
    prompt: "",
    outputSchema: {},
    skills: [],
    subagents: [],
    limits: { maxTurns: 1, maxBudgetUsd: 0, timeoutMs: 1_000 },
    signal: new AbortController().signal,
    onEvent: () => {},
    ...overrides,
  };
}

const scratch: string[] = [];
afterAll(async () => {
  await Promise.all(scratch.map((dir) => rm(dir, { recursive: true, force: true })));
});

describe("ReplayProvider", () => {
  const replay = new ReplayProvider({ delayMs: 0 });

  it("has a recording for every task", async () => {
    expect(await replay.recordedTasks()).toEqual([...TASKS.keys()].sort());
    expect(await replay.detect()).toMatchObject({ available: true });
  });

  it.each([...TASKS.keys()])("replays a contract-valid output for %s through the runner", async (taskId) => {
    const task = TASKS.get(taskId);
    if (task === undefined) throw new Error("task missing");
    const events: AgentEvent[] = [];

    const outcome = await runTask(task, await inputFor(taskId), replay, {
      allowLocalRepositories: true,
      staticAnalyzer: new FakeAnalyzer(),
      onEvent: (event) => events.push(event),
    });

    expect(outcome.provider).toBe("replay");
    expect(outcome.model).toBe("replay");
    expect(outcome.usage).toEqual({ inputTokens: 0, outputTokens: 0, costUsd: 0 });
    expect(events.some((event) => event.type === "status" && event.message.includes("no model is called"))).toBe(true);
    expect(events.length).toBeGreaterThan(3);
  });

  it("paces events with the configured delay", async () => {
    const events: AgentEvent[] = [];
    const started = performance.now();
    await new ReplayProvider({ delayMs: 20 }).run(request("generate-test-cases", { onEvent: (event) => events.push(event) }));
    const recorded = events.length - 1; // the first status is the replay notice
    expect(performance.now() - started).toBeGreaterThanOrEqual(recorded * 20 - 5);
  });

  it("stops when the run is cancelled", async () => {
    const controller = new AbortController();
    const run = new ReplayProvider({ delayMs: 50 }).run(request("audit-repository", { signal: controller.signal }));
    setTimeout(() => {
      controller.abort();
    }, 60);
    await expect(run).rejects.toThrow();
  });

  it("is unavailable for a task without a recording", async () => {
    const run = replay.run(request("no-such-task"));
    await expect(run).rejects.toBeInstanceOf(ProviderError);
    await expect(run).rejects.toMatchObject({ code: "unavailable" });
    await expect(replay.run(request("../recorded/x"))).rejects.toMatchObject({ code: "unavailable" });
  });

  it("refuses a recording whose outputFile points outside the fixtures", async () => {
    const root = await mkdtemp(path.join(tmpdir(), "qa-hub-replay-"));
    scratch.push(root);
    const dir = path.join(root, "fixtures", "replay");
    await mkdir(dir, { recursive: true });
    await writeFile(path.join(root, "secret.json"), "{}");
    await writeFile(
      path.join(dir, "generate-test-cases.json"),
      JSON.stringify({ taskId: "generate-test-cases", source: "test", events: [], outputFile: "../../secret.json" }),
    );

    await expect(new ReplayProvider({ dir, delayMs: 0 }).run(request("generate-test-cases"))).rejects.toMatchObject({
      code: "unavailable",
    });
  });

  it("reports itself unavailable when there are no recordings", async () => {
    const dir = await mkdtemp(path.join(tmpdir(), "qa-hub-replay-empty-"));
    scratch.push(dir);
    expect(await new ReplayProvider({ dir }).detect()).toMatchObject({ available: false });
  });
});
