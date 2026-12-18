/**
 * The seam between QA Hub and whatever model runs a task. A provider receives
 * a fully prepared request (prompt, output schema, limits, workspace) and
 * returns raw structured output; validating that output is the runner's job,
 * so every provider is held to the same contract.
 */

export type ProviderId = "claude-code" | "codex" | "ollama" | "replay";

export const PROVIDER_IDS = ["claude-code", "codex", "ollama", "replay"] as const satisfies readonly ProviderId[];

export interface ProviderCapabilities {
  /** Can read files in a workspace (a cloned repository) with tools. */
  repositoryAccess: boolean;
  /** Can delegate parts of the work to subagents. */
  subagents: boolean;
  /** Loads skills natively. Providers without it get skill text inlined. */
  nativeSkills: boolean;
}

export interface ProviderStatus {
  available: boolean;
  /** Version or model detected, or why the provider is unavailable. */
  detail: string;
}

export interface RunLimits {
  maxTurns: number;
  /** Estimated spend ceiling reported by the provider, in USD. */
  maxBudgetUsd: number;
  timeoutMs: number;
}

/** Progress a provider reports while it works. Shown live in the UI. */
export type AgentEvent =
  | { type: "status"; message: string }
  | { type: "text"; text: string; agent?: string }
  | { type: "tool"; tool: string; summary: string; agent?: string }
  | { type: "subagent"; name: string; task: string }
  | { type: "denied"; tool: string; reason: string };

export interface ProviderRunRequest {
  runId: string;
  /** The task being run. Real providers ignore it; the replay provider looks its recording up by it. */
  taskId: string;
  systemPrompt: string;
  prompt: string;
  /** JSON Schema the final answer must match. */
  outputSchema: Record<string, unknown>;
  /** Absolute path of a read-only workspace, for repository tasks. */
  workspaceDir?: string;
  /** Plugin skills the task relies on, e.g. `test-case-design`. */
  skills: readonly string[];
  /** Plugin subagents the task may delegate to. */
  subagents: readonly string[];
  limits: RunLimits;
  signal: AbortSignal;
  onEvent: (event: AgentEvent) => void;
}

export interface Usage {
  inputTokens: number;
  outputTokens: number;
  /** Provider's own estimate. Absent for local models. */
  costUsd?: number;
}

export interface ProviderRunResult {
  output: unknown;
  usage: Usage;
  model?: string;
  turns?: number;
}

export interface AgentProvider {
  readonly id: ProviderId;
  readonly label: string;
  readonly capabilities: ProviderCapabilities;
  detect(): Promise<ProviderStatus>;
  run(request: ProviderRunRequest): Promise<ProviderRunResult>;
}

/** A provider failed in a way the caller can act on (limit hit, bad output). */
export class ProviderError extends Error {
  constructor(
    readonly code:
      | "unavailable"
      | "max_turns"
      | "max_budget"
      | "timeout"
      | "invalid_output"
      | "execution_failed",
    message: string,
    options?: ErrorOptions,
  ) {
    super(message, options);
    this.name = "ProviderError";
  }
}
