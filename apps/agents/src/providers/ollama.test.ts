import { describe, expect, it, vi } from "vitest";

import { OllamaProvider } from "./ollama.ts";
import type { ProviderRunRequest } from "./types.ts";

function request(overrides: Partial<ProviderRunRequest> = {}): ProviderRunRequest {
  return {
    runId: "run-1",
    taskId: "generate-test-cases",
    systemPrompt: "system",
    prompt: "prompt",
    outputSchema: { type: "object" },
    skills: [],
    subagents: [],
    limits: { maxTurns: 1, maxBudgetUsd: 0, timeoutMs: 5_000 },
    signal: new AbortController().signal,
    onEvent: () => {},
    ...overrides,
  };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

describe("OllamaProvider", () => {
  it("sends the schema as the format constraint and parses the JSON answer", async () => {
    const fetch = vi.fn<typeof globalThis.fetch>().mockResolvedValue(
      jsonResponse({ model: "qwen3:8b", message: { content: '{"answer":42}' }, prompt_eval_count: 7, eval_count: 3 }),
    );
    const provider = new OllamaProvider({ fetch, baseUrl: "http://ollama.test/" });

    const result = await provider.run(request({ outputSchema: { type: "object", required: ["answer"] } }));

    expect(result).toEqual({ output: { answer: 42 }, model: "qwen3:8b", usage: { inputTokens: 7, outputTokens: 3 } });
    const [url, init] = fetch.mock.calls[0] ?? [];
    expect(url).toBe("http://ollama.test/api/chat");
    const body = JSON.parse(init?.body as string) as { format: unknown; stream: boolean; messages: unknown[] };
    expect(body.format).toEqual({ type: "object", required: ["answer"] });
    expect(body.stream).toBe(false);
    expect(body.messages).toHaveLength(2);
  });

  it("reports a non-JSON answer as invalid output", async () => {
    const fetch = vi.fn<typeof globalThis.fetch>().mockResolvedValue(
      jsonResponse({ model: "m", message: { content: "Sure! Here are your tests:" } }),
    );
    await expect(new OllamaProvider({ fetch }).run(request())).rejects.toMatchObject({ code: "invalid_output" });
  });

  it("reports an unreachable server as unavailable", async () => {
    const fetch = vi.fn<typeof globalThis.fetch>().mockRejectedValue(new TypeError("fetch failed"));
    await expect(new OllamaProvider({ fetch }).run(request())).rejects.toMatchObject({ code: "unavailable" });
  });

  it("detects whether the configured model is pulled", async () => {
    const fetch = vi.fn<typeof globalThis.fetch>().mockResolvedValue(jsonResponse({ models: [{ name: "llama3:8b" }] }));
    const status = await new OllamaProvider({ fetch, model: "qwen3:8b" }).detect();
    expect(status.available).toBe(false);
    expect(status.detail).toContain("ollama pull qwen3:8b");
  });
});
