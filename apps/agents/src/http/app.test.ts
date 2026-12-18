import { describe, expect, it } from "vitest";

import path from "node:path";

import { ReplayProvider } from "../providers/replay.ts";
import type { AgentProvider, ProviderId } from "../providers/types.ts";
import { TestCaseSet } from "../domain/test-case.ts";
import { FakeAnalyzer } from "../testing/fake-analyzer.ts";
import { FakeProvider, VALID_TEST_CASE_SET } from "../testing/fake-provider.ts";
import { createApp, type AppOptions } from "./app.ts";

const TOKEN = "test-token-0123456789";
const auth = { Authorization: `Bearer ${TOKEN}`, "Content-Type": "application/json" };

function appWith(provider: AgentProvider) {
  return createApp({ providers: new Map<ProviderId, AgentProvider>([["ollama", provider]]), token: TOKEN });
}

function replayApp(options: Partial<AppOptions> = {}) {
  return createApp({
    providers: new Map<ProviderId, AgentProvider>([
      ["ollama", new FakeProvider(() => ({ not: "used" }))],
      ["replay", new ReplayProvider({ delayMs: 0 })],
    ]),
    token: TOKEN,
    staticAnalyzer: new FakeAnalyzer(),
    ...options,
  });
}

/** Parses an SSE body into its events. */
function sseEvents(body: string): { event: string; data: unknown }[] {
  return body
    .split(/\r?\n\r?\n/)
    .map((block) => ({
      event: /^event: (.*)$/m.exec(block)?.[1] ?? "",
      data: /^data: (.*)$/m.exec(block)?.[1],
    }))
    .filter((entry) => entry.event !== "" && entry.data !== undefined)
    .map((entry) => ({ event: entry.event, data: JSON.parse(entry.data ?? "null") as unknown }));
}

async function waitForStatus(app: ReturnType<typeof appWith>, id: string) {
  for (let attempt = 0; attempt < 50; attempt++) {
    const run = (await (await app.request(`/v1/runs/${id}`, { headers: auth })).json()) as { status: string };
    if (run.status !== "running") return run;
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  throw new Error("run did not finish");
}

const startBody = (input: unknown) =>
  JSON.stringify({ taskId: "generate-test-cases", provider: "ollama", input });

describe("agents HTTP API", () => {
  it("serves health without a token but nothing else", async () => {
    const app = appWith(new FakeProvider(() => VALID_TEST_CASE_SET));
    expect((await app.request("/health")).status).toBe(200);
    expect((await app.request("/v1/tasks")).status).toBe(401);
    expect((await app.request("/v1/tasks", { headers: { Authorization: "Bearer wrong" } })).status).toBe(401);
  });

  it("lists tasks with their input and output schemas", async () => {
    const app = appWith(new FakeProvider(() => VALID_TEST_CASE_SET));
    const tasks = (await (await app.request("/v1/tasks", { headers: auth })).json()) as { id: string; outputSchema: object }[];
    expect(tasks.map((task) => task.id)).toContain("audit-repository");
    expect(tasks.every((task) => typeof task.outputSchema === "object")).toBe(true);
  });

  it("rejects invalid input with 422 before starting a run", async () => {
    const app = appWith(new FakeProvider(() => VALID_TEST_CASE_SET));
    const response = await app.request("/v1/runs", { method: "POST", headers: auth, body: startBody({ requirement: "x" }) });
    expect(response.status).toBe(422);
  });

  it("runs a task in the background and exposes its outcome and events", async () => {
    const app = appWith(new FakeProvider(() => VALID_TEST_CASE_SET));
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: startBody({ requirement: "Customers can transfer at most 5,000.00 per day." }),
    });
    expect(started.status).toBe(202);
    const { id } = (await started.json()) as { id: string };

    const run = (await waitForStatus(app, id)) as { status: string; outcome: { output: unknown }; events: unknown[] };
    expect(run.status).toBe("succeeded");
    expect(run.outcome.output).toEqual(VALID_TEST_CASE_SET);
    expect(run.events.length).toBeGreaterThan(0);

    const stream = await app.request(`/v1/runs/${id}/events`, { headers: auth });
    const text = await stream.text();
    expect(text).toContain("event: progress");
    expect(text).toContain("event: done");
  });

  it("records a provider failure on the run instead of crashing", async () => {
    const app = appWith(new FakeProvider(() => ({ not: "a test case set" })));
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: startBody({ requirement: "Customers can transfer at most 5,000.00 per day." }),
    });
    const { id } = (await started.json()) as { id: string };

    const run = (await waitForStatus(app, id)) as { status: string; error: { code: string } };
    expect(run.status).toBe("failed");
    expect(run.error.code).toBe("invalid_output");
  });

  it("refuses local repositories by default", async () => {
    const app = appWith(new FakeProvider(() => ({}), { repositoryAccess: true, subagents: true, nativeSkills: true }));
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: JSON.stringify({ taskId: "audit-repository", provider: "ollama", input: { repository: { kind: "local", path: "/" } } }),
    });
    const { id } = (await started.json()) as { id: string };
    const run = (await waitForStatus(app, id)) as { status: string; error: { code: string } };
    expect(run.status).toBe("failed");
    expect(run.error.code).toBe("validation_failed");
  });
});

describe("agents HTTP API with the replay provider", () => {
  const requirementInput = { requirement: "Customers can transfer at most 5,000.00 per day between their own accounts." };

  it("lists the replay provider with its availability", async () => {
    const list = (await (await replayApp().request("/v1/providers", { headers: auth })).json()) as {
      id: string;
      status: { available: boolean };
    }[];
    expect(list.find((provider) => provider.id === "replay")?.status.available).toBe(true);
  });

  it("creates a run, streams its recorded events and returns a contract-valid result", async () => {
    const app = replayApp();
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: JSON.stringify({ taskId: "generate-test-cases", provider: "replay", input: requirementInput }),
    });
    expect(started.status).toBe(202);
    const { id } = (await started.json()) as { id: string };

    const stream = sseEvents(await (await app.request(`/v1/runs/${id}/events`, { headers: auth })).text());
    const progress = stream.filter((entry) => entry.event === "progress").map((entry) => entry.data as { type: string; message?: string });
    expect(progress.some((event) => event.message?.includes("no model is called"))).toBe(true);
    expect(progress.length).toBeGreaterThan(3);
    expect(stream.at(-1)).toMatchObject({ event: "done", data: { status: "succeeded", provider: "replay" } });

    const run = (await (await app.request(`/v1/runs/${id}`, { headers: auth })).json()) as {
      outcome: { output: unknown; provider: string; usage: { costUsd: number } };
    };
    expect(TestCaseSet.safeParse(run.outcome.output).success).toBe(true);
    expect(run.outcome.usage.costUsd).toBe(0);
  });

  it("returns the static analysis facts with a repository run", async () => {
    const app = replayApp({ allowLocalRepositories: true });
    const tinyShop = path.resolve(import.meta.dirname, "../../evals/fixtures/repos/tiny-shop");
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: JSON.stringify({
        taskId: "audit-repository",
        provider: "replay",
        input: { repository: { kind: "local", path: tinyShop } },
      }),
    });
    const { id } = (await started.json()) as { id: string };

    const run = (await waitForStatus(app, id)) as {
      status: string;
      outcome: { staticAnalysis: { status: string; facts: { summary: { testFiles: number } } } };
    };
    expect(run.status).toBe("succeeded");
    expect(run.outcome.staticAnalysis).toMatchObject({ status: "ok", facts: { summary: { testFiles: 2 } } });
  });

  it("sends every run to replay when replay is forced", async () => {
    const app = replayApp({ replayOnly: true });
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: JSON.stringify({ taskId: "generate-test-cases", provider: "ollama", input: requirementInput }),
    });
    const { id, provider } = (await started.json()) as { id: string; provider: string };
    expect(provider).toBe("replay");
    expect(((await waitForStatus(app, id))).status).toBe("succeeded");
  });

  it("offers only the replay provider when replay is forced", async () => {
    const list = (await (await replayApp({ replayOnly: true }).request("/v1/providers", { headers: auth })).json()) as {
      id: string;
    }[];
    expect(list.map((provider) => provider.id)).toEqual(["replay"]);
  });

  it("reads the fixture repository instead of cloning a GitHub URL when told to skip the clone", async () => {
    const analyzer = new FakeAnalyzer();
    const tinyShop = path.resolve(import.meta.dirname, "../../evals/fixtures/repos/tiny-shop");
    const app = replayApp({ replayOnly: true, replayWorkspaceDir: tinyShop, staticAnalyzer: analyzer });
    const started = await app.request("/v1/runs", {
      method: "POST",
      headers: auth,
      body: JSON.stringify({
        taskId: "audit-repository",
        provider: "claude-code",
        // Does not exist: a clone would fail.
        input: { repository: { kind: "github", url: "https://github.com/qa-hub-e2e/does-not-exist" } },
      }),
    });
    const { id } = (await started.json()) as { id: string };

    const run = (await waitForStatus(app, id)) as { status: string; events: { message?: string }[] };
    expect(run.status).toBe("succeeded");
    expect(analyzer.requests[0]?.workspaceDir).toBe(tinyShop);
    expect(run.events.some((event) => event.message?.includes("instead of cloning"))).toBe(true);
  });
});
