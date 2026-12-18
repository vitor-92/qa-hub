import { ClaudeCodeProvider } from "./claude-code.ts";
import { CodexProvider } from "./codex.ts";
import { OllamaProvider } from "./ollama.ts";
import { ReplayProvider } from "./replay.ts";
import type { AgentProvider, ProviderId } from "./types.ts";

export * from "./types.ts";
export { ClaudeCodeProvider, CodexProvider, OllamaProvider, ReplayProvider };

/** Builds the configured providers from the environment. */
export function createProviders(env: NodeJS.ProcessEnv = process.env): Map<ProviderId, AgentProvider> {
  const providers: AgentProvider[] = [
    new ClaudeCodeProvider(env.QA_HUB_CLAUDE_MODEL ? { model: env.QA_HUB_CLAUDE_MODEL } : {}),
    new CodexProvider(env.QA_HUB_CODEX_MODEL ? { model: env.QA_HUB_CODEX_MODEL } : {}),
    new OllamaProvider({
      ...(env.OLLAMA_URL ? { baseUrl: env.OLLAMA_URL } : {}),
      ...(env.OLLAMA_MODEL ? { model: env.OLLAMA_MODEL } : {}),
    }),
    new ReplayProvider(replayDelay(env)),
  ];
  return new Map(providers.map((provider) => [provider.id, provider]));
}

/** `QA_HUB_REPLAY=true` sends every run to the replay provider, whatever was asked for. */
export function replayForced(env: NodeJS.ProcessEnv = process.env): boolean {
  return env.QA_HUB_REPLAY === "true";
}

function replayDelay(env: NodeJS.ProcessEnv): { delayMs?: number } {
  const raw = env.QA_HUB_REPLAY_DELAY_MS;
  const delayMs = raw === undefined || raw === "" ? Number.NaN : Number(raw);
  return Number.isFinite(delayMs) && delayMs >= 0 ? { delayMs } : {};
}
