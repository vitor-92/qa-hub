import { randomUUID, timingSafeEqual } from "node:crypto";

import { Hono } from "hono";
import { streamSSE } from "hono/streaming";
import { z } from "zod";

import type { StaticAnalyzer } from "../analysis/static-analysis.ts";
import { PROVIDER_IDS, ProviderError, type AgentProvider, type ProviderId } from "../providers/types.ts";
import { TaskInputError, outputSchemaOf, runTask } from "../runner.ts";
import { TASKS, isTaskId } from "../tasks/index.ts";
import { RunStore, isFinished, type RunRecord } from "./run-store.ts";

export interface AppOptions {
  providers: ReadonlyMap<ProviderId, AgentProvider>;
  /** Shared secret the Rust API sends in `Authorization: Bearer`. */
  token: string;
  allowLocalRepositories?: boolean;
  store?: RunStore;
  /** Send every run to the replay provider (`QA_HUB_REPLAY=true`), for demos and end-to-end tests. */
  replayOnly?: boolean;
  staticAnalyzer?: StaticAnalyzer;
  /** With `replayOnly`, repository tasks read this directory instead of cloning (`QA_HUB_REPLAY_SKIP_CLONE=true`). */
  replayWorkspaceDir?: string;
}

const StartRun = z.object({
  taskId: z.string(),
  provider: z.enum(PROVIDER_IDS),
  input: z.unknown(),
});

/**
 * Internal HTTP API of the agent service. It is not exposed to browsers: the
 * Rust API authenticates users, checks the `RunAgents` permission, and calls
 * this service with a shared token.
 */
export function createApp({
  providers,
  token,
  allowLocalRepositories = false,
  store = new RunStore(),
  replayOnly = false,
  staticAnalyzer,
  replayWorkspaceDir,
}: AppOptions) {
  const app = new Hono();

  app.get("/health", (c) => c.json({ status: "ok" }));

  app.use("/v1/*", async (c, next) => {
    const presented = c.req.header("authorization")?.replace(/^Bearer /, "") ?? "";
    if (!safeEqual(presented, token)) {
      return c.json({ error: { code: "unauthorized", message: "missing or invalid service token" } }, 401);
    }
    await next();
  });

  app.get("/v1/providers", async (c) => {
    // In replay mode every run replays, so the replay provider is the only real choice.
    const offered = [...providers.values()].filter((provider) => !replayOnly || provider.id === "replay");
    const list = await Promise.all(
      offered.map(async (provider) => ({
        id: provider.id,
        label: provider.label,
        capabilities: provider.capabilities,
        status: await provider.detect(),
      })),
    );
    return c.json(list);
  });

  app.get("/v1/tasks", (c) =>
    c.json(
      [...TASKS.values()].map((task) => ({
        id: task.id,
        title: task.title,
        description: task.description,
        workspace: task.workspace,
        skills: task.skills,
        subagents: task.subagents,
        limits: task.limits,
        inputSchema: z.toJSONSchema(task.input, { io: "input" }),
        outputSchema: outputSchemaOf(task.output),
      })),
    ),
  );

  app.post("/v1/runs", async (c) => {
    const body = StartRun.safeParse(await c.req.json().catch(() => undefined));
    if (!body.success) {
      return c.json({ error: { code: "bad_request", message: z.prettifyError(body.error) } }, 400);
    }
    const { taskId, input } = body.data;
    const providerId = replayOnly ? "replay" : body.data.provider;
    if (!isTaskId(taskId)) {
      return c.json({ error: { code: "not_found", message: `unknown task ${taskId}` } }, 404);
    }
    const task = TASKS.get(taskId);
    const provider = providers.get(providerId);
    if (task === undefined || provider === undefined) {
      return c.json({ error: { code: "not_found", message: "unknown task or provider" } }, 404);
    }

    // Validate up front so bad input is a 422 now, not a failed run later.
    const parsed = task.input.safeParse(input);
    if (!parsed.success) {
      return c.json({ error: { code: "validation_failed", message: z.prettifyError(parsed.error) } }, 422);
    }

    const run = store.create({ id: randomUUID(), taskId, provider: providerId });
    const controller = new AbortController();
    store.controllers.set(run.id, controller);
    store.update(run.id, { status: "running" });

    void runTask(task, parsed.data, provider, {
      runId: run.id,
      signal: controller.signal,
      allowLocalRepositories,
      ...(staticAnalyzer === undefined ? {} : { staticAnalyzer }),
      ...(replayOnly && replayWorkspaceDir !== undefined ? { replayWorkspaceDir } : {}),
      onEvent: (event) => {
        store.addEvent(run.id, event);
      },
    })
      .then((outcome) => {
        store.update(run.id, { status: "succeeded", outcome, finishedAt: new Date().toISOString() });
      })
      .catch((error: unknown) => {
        store.update(run.id, {
          status: controller.signal.aborted ? "cancelled" : "failed",
          error: describeError(error),
          finishedAt: new Date().toISOString(),
        });
      })
      .finally(() => store.controllers.delete(run.id));

    return c.json(summary(run), 202);
  });

  app.get("/v1/runs/:id", (c) => {
    const run = store.get(c.req.param("id"));
    return run === undefined
      ? c.json({ error: { code: "not_found", message: "run not found" } }, 404)
      : c.json(run);
  });

  app.post("/v1/runs/:id/cancel", (c) => {
    const id = c.req.param("id");
    const controller = store.controllers.get(id);
    if (controller === undefined) {
      return c.json({ error: { code: "conflict", message: "run is not running" } }, 409);
    }
    controller.abort();
    return c.body(null, 202);
  });

  /** Server-sent events: past events first, then live ones, then the final state. */
  app.get("/v1/runs/:id/events", (c) => {
    const run = store.get(c.req.param("id"));
    if (run === undefined) {
      return c.json({ error: { code: "not_found", message: "run not found" } }, 404);
    }

    return streamSSE(c, async (stream) => {
      for (const event of run.events) {
        await stream.writeSSE({ event: "progress", data: JSON.stringify(event) });
      }
      if (isFinished(run.status)) {
        await stream.writeSSE({ event: "done", data: JSON.stringify(summary(run)) });
        return;
      }

      await new Promise<void>((resolve) => {
        const unsubscribe = store.subscribe(run.id, (current, event) => {
          if (event !== undefined) {
            void stream.writeSSE({ event: "progress", data: JSON.stringify(event) });
          }
          if (isFinished(current.status)) {
            void stream.writeSSE({ event: "done", data: JSON.stringify(summary(current)) }).then(resolve);
            unsubscribe();
          }
        });
        stream.onAbort(() => {
          unsubscribe();
          resolve();
        });
      });
    });
  });

  return app;
}

function summary(run: RunRecord) {
  return {
    id: run.id,
    taskId: run.taskId,
    provider: run.provider,
    status: run.status,
    createdAt: run.createdAt,
    finishedAt: run.finishedAt,
    error: run.error,
  };
}

function describeError(error: unknown): { code: string; message: string } {
  if (error instanceof ProviderError) {
    return { code: error.code, message: error.message };
  }
  if (error instanceof TaskInputError) {
    return { code: "validation_failed", message: error.message };
  }
  return { code: "internal_error", message: error instanceof Error ? error.message : "unknown error" };
}

function safeEqual(a: string, b: string): boolean {
  const left = Buffer.from(a);
  const right = Buffer.from(b);
  return left.length === right.length && timingSafeEqual(left, right);
}
