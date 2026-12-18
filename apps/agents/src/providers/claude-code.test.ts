import type { SDKMessage } from "@anthropic-ai/claude-agent-sdk";
import { describe, expect, it } from "vitest";

import { toEvents, toResult } from "./claude-code.ts";

type Assistant = Extract<SDKMessage, { type: "assistant" }>;
type Result = Extract<SDKMessage, { type: "result" }>;

function assistant(content: unknown[], parent: string | null = null): SDKMessage {
  return { type: "assistant", parent_tool_use_id: parent, message: { content } } as unknown as Assistant;
}

function result(fields: Partial<Result>): Result {
  return {
    type: "result",
    subtype: "success",
    num_turns: 3,
    total_cost_usd: 0.12,
    usage: { input_tokens: 100, output_tokens: 50, cache_read_input_tokens: 900 },
    modelUsage: { "claude-opus-5-5": {} },
    ...fields,
  } as unknown as Result;
}

describe("toEvents", () => {
  it("reports text, tool calls and subagent launches", () => {
    const events = toEvents(
      assistant([
        { type: "text", text: "  Looking at the tests.  " },
        { type: "tool_use", name: "Grep", input: { pattern: "sleep\\(", path: "tests" } },
        { type: "tool_use", name: "Agent", input: { subagent_type: "qa-hub:reliability-reviewer", description: "Review tests/e2e" } },
      ]),
    );

    expect(events).toEqual([
      { type: "text", text: "Looking at the tests." },
      { type: "tool", tool: "Grep", summary: "sleep\\( tests" },
      { type: "subagent", name: "qa-hub:reliability-reviewer", task: "Review tests/e2e" },
    ]);
  });

  it("marks activity that happens inside a subagent", () => {
    const [event] = toEvents(assistant([{ type: "tool_use", name: "Read", input: { file_path: "a.ts" } }], "toolu_1"));
    expect(event).toMatchObject({ type: "tool", agent: "subagent" });
  });

  it("hides the internal structured-output tool and blank text", () => {
    const events = toEvents(
      assistant([
        { type: "text", text: "   " },
        { type: "tool_use", name: "StructuredOutput", input: {} },
      ]),
    );
    expect(events).toEqual([]);
  });

  it("ignores non-assistant messages", () => {
    expect(toEvents({ type: "system" } as unknown as SDKMessage)).toEqual([]);
  });
});

describe("toResult", () => {
  it("returns the structured output with usage including cache reads", () => {
    const run = toResult(result({ structured_output: { ok: true } }));
    expect(run).toEqual({
      output: { ok: true },
      usage: { inputTokens: 1000, outputTokens: 50, costUsd: 0.12 },
      turns: 3,
      model: "claude-opus-5-5",
    });
  });

  it("fails when a successful run has no structured output", () => {
    expect(() => toResult(result({}))).toThrow(expect.objectContaining({ code: "invalid_output" }) as Error);
  });

  it.each([
    ["error_max_turns", "max_turns"],
    ["error_max_budget_usd", "max_budget"],
    ["error_max_structured_output_retries", "invalid_output"],
    ["error_during_execution", "execution_failed"],
  ])("maps %s to a %s provider error", (subtype, code) => {
    expect(() => toResult(result({ subtype } as Partial<Result>))).toThrow(expect.objectContaining({ code }) as Error);
  });
});
