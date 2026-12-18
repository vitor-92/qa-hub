import { z } from "zod";

import { ProviderError, type AgentProvider, type ProviderRunRequest, type ProviderRunResult } from "./types.ts";

export interface OllamaOptions {
  baseUrl?: string;
  model?: string;
  fetch?: typeof globalThis.fetch;
}

const ChatResponse = z.object({
  model: z.string(),
  message: z.object({ content: z.string() }),
  prompt_eval_count: z.number().optional(),
  eval_count: z.number().optional(),
});

const TagsResponse = z.object({ models: z.array(z.object({ name: z.string() })) });

/**
 * Runs text-only tasks on a local model through Ollama, so requirements never
 * leave the machine. Ollama has no file tools here, so repository tasks are
 * refused by the runner before they reach this class. Structured output uses
 * Ollama's `format` parameter, which constrains decoding to the JSON Schema.
 */
export class OllamaProvider implements AgentProvider {
  readonly id = "ollama";
  readonly label = "Local model (Ollama)";
  readonly capabilities = { repositoryAccess: false, subagents: false, nativeSkills: false };

  private readonly baseUrl: string;
  private readonly model: string;
  private readonly fetch: typeof globalThis.fetch;

  constructor(options: OllamaOptions = {}) {
    this.baseUrl = (options.baseUrl ?? "http://127.0.0.1:11434").replace(/\/+$/, "");
    this.model = options.model ?? "qwen3:8b";
    this.fetch = options.fetch ?? globalThis.fetch;
  }

  async detect() {
    try {
      const response = await this.fetch(`${this.baseUrl}/api/tags`, { signal: AbortSignal.timeout(3_000) });
      const tags = TagsResponse.parse(await response.json());
      const installed = tags.models.some((model) => model.name === this.model);
      return installed
        ? { available: true, detail: this.model }
        : { available: false, detail: `model ${this.model} is not pulled; run: ollama pull ${this.model}` };
    } catch {
      return { available: false, detail: `Ollama is not reachable at ${this.baseUrl}` };
    }
  }

  async run(request: ProviderRunRequest): Promise<ProviderRunResult> {
    request.onEvent({ type: "status", message: `Generating with ${this.model}` });

    let response: Response;
    try {
      response = await this.fetch(`${this.baseUrl}/api/chat`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        signal: AbortSignal.any([request.signal, AbortSignal.timeout(request.limits.timeoutMs)]),
        body: JSON.stringify({
          model: this.model,
          stream: false,
          format: request.outputSchema,
          options: { temperature: 0.2 },
          messages: [
            { role: "system", content: request.systemPrompt },
            { role: "user", content: request.prompt },
          ],
        }),
      });
    } catch (error) {
      const code = error instanceof DOMException && error.name === "TimeoutError" ? "timeout" : "unavailable";
      throw new ProviderError(code, `Ollama request failed`, { cause: error });
    }

    if (!response.ok) {
      throw new ProviderError("execution_failed", `Ollama answered ${response.status}: ${await response.text()}`);
    }

    const body = ChatResponse.parse(await response.json());
    let output: unknown;
    try {
      output = JSON.parse(body.message.content);
    } catch (error) {
      throw new ProviderError("invalid_output", "the local model did not return JSON", { cause: error });
    }

    return {
      output,
      model: body.model,
      usage: { inputTokens: body.prompt_eval_count ?? 0, outputTokens: body.eval_count ?? 0 },
    };
  }
}
