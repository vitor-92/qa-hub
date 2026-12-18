import { execFile } from "node:child_process";
import { promisify } from "node:util";

import {
  query,
  type HookCallback,
  type Options,
  type SDKMessage,
} from "@anthropic-ai/claude-agent-sdk";

import { PLUGIN_DIR, qualified } from "../skills.ts";
import {
  ProviderError,
  type AgentEvent,
  type AgentProvider,
  type ProviderRunRequest,
  type ProviderRunResult,
} from "./types.ts";
import { checkToolPath } from "./workspace-guard.ts";

const execFileAsync = promisify(execFile);

/** Tools a task may use. Nothing here can write, execute or reach the network. */
const READ_ONLY_TOOLS = ["Read", "Grep", "Glob"] as const;
const SUBAGENT_TOOL = "Agent";

export interface ClaudeCodeOptions {
  /** Model alias or id. Omit to use the signed-in account's default. */
  model?: string;
}

/**
 * Runs tasks on Claude through the Claude Agent SDK, which drives a local
 * Claude Code process. Authentication is whatever that process has: a
 * signed-in Claude subscription, or ANTHROPIC_API_KEY when set.
 *
 * Every run is isolated from the machine it runs on:
 * - `settingSources: []` ignores user and project settings, so hooks or
 *   CLAUDE.md files inside an analyzed repository never load or run;
 * - only read-only tools exist, and a PreToolUse hook confines them to the
 *   workspace;
 * - no MCP servers except none (`strictMcpConfig`);
 * - turn, budget and wall-clock limits are enforced.
 */
export class ClaudeCodeProvider implements AgentProvider {
  readonly id = "claude-code";
  readonly label = "Claude (Claude Code)";
  readonly capabilities = { repositoryAccess: true, subagents: true, nativeSkills: true };

  constructor(private readonly options: ClaudeCodeOptions = {}) {}

  async detect() {
    try {
      const { stdout } = await execFileAsync("claude", ["--version"], { timeout: 10_000, shell: process.platform === "win32" });
      return { available: true, detail: stdout.trim() };
    } catch {
      // The SDK ships its own Claude Code binary, so a missing global CLI is
      // not fatal; it only means we cannot report a version.
      return { available: true, detail: "bundled Claude Code (no global CLI found)" };
    }
  }

  async run(request: ProviderRunRequest): Promise<ProviderRunResult> {
    const abort = new AbortController();
    const timer = setTimeout(() => {
      abort.abort(new ProviderError("timeout", `run exceeded ${request.limits.timeoutMs} ms`));
    }, request.limits.timeoutMs);
    const onCallerAbort = () => {
      abort.abort(request.signal.reason);
    };
    request.signal.addEventListener("abort", onCallerAbort, { once: true });

    try {
      const stream = query({ prompt: request.prompt, options: this.buildOptions(request, abort) });
      for await (const message of stream) {
        for (const event of toEvents(message)) {
          request.onEvent(event);
        }
        if (message.type === "result") {
          return toResult(message);
        }
      }
      throw new ProviderError("execution_failed", "Claude Code ended without a result");
    } catch (error) {
      if (abort.signal.aborted && abort.signal.reason instanceof ProviderError) {
        throw abort.signal.reason;
      }
      throw error instanceof ProviderError
        ? error
        : new ProviderError("execution_failed", "Claude Code run failed", { cause: error });
    } finally {
      clearTimeout(timer);
      request.signal.removeEventListener("abort", onCallerAbort);
    }
  }

  private buildOptions(request: ProviderRunRequest, abort: AbortController): Options {
    const tools: string[] = [...READ_ONLY_TOOLS];
    if (request.subagents.length > 0) {
      tools.push(SUBAGENT_TOOL);
    }

    const options: Options = {
      abortController: abort,
      systemPrompt: request.systemPrompt,
      tools,
      allowedTools: tools,
      permissionMode: "dontAsk",
      settingSources: [],
      strictMcpConfig: true,
      mcpServers: {},
      plugins: [{ type: "local", path: PLUGIN_DIR, skipMcpDiscovery: true }],
      skills: request.skills.map(qualified),
      outputFormat: { type: "json_schema", schema: request.outputSchema },
      maxTurns: request.limits.maxTurns,
      maxBudgetUsd: request.limits.maxBudgetUsd,
      persistSession: false,
      env: { ...process.env, CLAUDE_AGENT_SDK_CLIENT_APP: "qa-hub-agents/0.1.0" },
    };

    if (this.options.model !== undefined) {
      options.model = this.options.model;
    }

    if (request.workspaceDir !== undefined) {
      const workspaceDir = request.workspaceDir;
      options.cwd = workspaceDir;
      options.hooks = {
        PreToolUse: [{ matcher: READ_ONLY_TOOLS.join("|"), hooks: [confineTo(workspaceDir, request.onEvent)] }],
      };
    } else {
      // Tasks without a workspace get no file access at all.
      options.tools = request.subagents.length > 0 ? [SUBAGENT_TOOL] : [];
      options.allowedTools = options.tools;
    }

    return options;
  }
}

function confineTo(workspaceDir: string, onEvent: (event: AgentEvent) => void): HookCallback {
  return (input) => {
    if (input.hook_event_name !== "PreToolUse") {
      return Promise.resolve({});
    }
    const decision = checkToolPath(input.tool_name, input.tool_input, workspaceDir);
    if (decision.allowed) {
      return Promise.resolve({});
    }
    onEvent({ type: "denied", tool: input.tool_name, reason: decision.reason });
    return Promise.resolve({
      hookSpecificOutput: {
        hookEventName: "PreToolUse",
        permissionDecision: "deny",
        permissionDecisionReason: decision.reason,
      },
    });
  };
}

/** Maps an SDK message to the progress events QA Hub shows. Pure, so it is unit tested. */
export function toEvents(message: SDKMessage): AgentEvent[] {
  if (message.type !== "assistant") {
    return [];
  }
  const agent = message.parent_tool_use_id === null ? undefined : "subagent";
  const events: AgentEvent[] = [];

  for (const block of message.message.content) {
    if (block.type === "text" && block.text.trim() !== "") {
      events.push(withAgent({ type: "text", text: block.text.trim() }, agent));
    } else if (block.type === "tool_use") {
      const input = (block.input ?? {}) as Record<string, unknown>;
      if (block.name === SUBAGENT_TOOL) {
        events.push({
          type: "subagent",
          name: stringField(input, "subagent_type") ?? "general-purpose",
          task: stringField(input, "description") ?? "",
        });
      } else if (block.name !== "StructuredOutput") {
        events.push(withAgent({ type: "tool", tool: block.name, summary: summarizeToolInput(input) }, agent));
      }
    }
  }
  return events;
}

function withAgent<T extends AgentEvent & { agent?: string }>(event: T, agent: string | undefined): T {
  return agent === undefined ? event : { ...event, agent };
}

function summarizeToolInput(input: Record<string, unknown>): string {
  const parts = ["file_path", "pattern", "path", "glob"]
    .map((key) => stringField(input, key))
    .filter((value): value is string => value !== undefined);
  return parts.join(" ").slice(0, 200);
}

function stringField(input: Record<string, unknown>, key: string): string | undefined {
  const value = input[key];
  return typeof value === "string" && value !== "" ? value : undefined;
}

type ResultMessage = Extract<SDKMessage, { type: "result" }>;

export function toResult(message: ResultMessage): ProviderRunResult {
  const usage = {
    inputTokens: message.usage.input_tokens + message.usage.cache_read_input_tokens,
    outputTokens: message.usage.output_tokens,
    costUsd: message.total_cost_usd,
  };

  if (message.subtype === "success") {
    if (message.structured_output === undefined) {
      throw new ProviderError("invalid_output", "Claude finished without structured output");
    }
    const model = Object.keys(message.modelUsage)[0];
    return {
      output: message.structured_output,
      usage,
      turns: message.num_turns,
      ...(model === undefined ? {} : { model }),
    };
  }

  switch (message.subtype) {
    case "error_max_turns":
      throw new ProviderError("max_turns", `stopped after ${message.num_turns} turns`);
    case "error_max_budget_usd":
      throw new ProviderError("max_budget", `stopped at an estimated $${message.total_cost_usd.toFixed(2)}`);
    case "error_max_structured_output_retries":
      throw new ProviderError("invalid_output", "Claude could not produce output matching the schema");
    case "error_during_execution":
      throw new ProviderError("execution_failed", "Claude Code reported an execution error");
  }
}
