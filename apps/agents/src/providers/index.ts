import { ClaudeCodeProvider } from "./claude-code.ts";
import { CodexProvider } from "./codex.ts";
import { OllamaProvider } from "./ollama.ts";
import type { AgentProvider, ProviderId } from "./types.ts";

export * from "./types.ts";
export { ClaudeCodeProvider, CodexProvider, OllamaProvider };

/** Builds the configured providers from the environment. */
export function createProviders(env: NodeJS.ProcessEnv = process.env): Map<ProviderId, AgentProvider> {
  const providers: AgentProvider[] = [
    new ClaudeCodeProvider(env.QA_HUB_CLAUDE_MODEL ? { model: env.QA_HUB_CLAUDE_MODEL } : {}),
    new CodexProvider(env.QA_HUB_CODEX_MODEL ? { model: env.QA_HUB_CODEX_MODEL } : {}),
    new OllamaProvider({
      ...(env.OLLAMA_URL ? { baseUrl: env.OLLAMA_URL } : {}),
      ...(env.OLLAMA_MODEL ? { model: env.OLLAMA_MODEL } : {}),
    }),
  ];
  return new Map(providers.map((provider) => [provider.id, provider]));
}
