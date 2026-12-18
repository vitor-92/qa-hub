import { describe, expect, it } from "vitest";

import type { AgentProvider, ProviderId } from "../providers/types.ts";
import { FakeProvider, VALID_TEST_CASE_SET } from "../testing/fake-provider.ts";
import { createApp } from "./app.ts";

const TOKEN = "test-token-0123456789";
const auth = { Authorization: `Bearer ${TOKEN}`, "Content-Type": "application/json" };

function appWith(provider: AgentProvider) {
  return createApp({ providers: new Map<ProviderId, AgentProvider>([["ollama", provider]]), token: TOKEN });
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
