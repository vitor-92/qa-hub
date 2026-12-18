import type { AgentProvider, ProviderCapabilities, ProviderRunRequest, ProviderRunResult } from "../providers/types.ts";

/** A provider that returns a fixed answer and records what it was asked. */
export class FakeProvider implements AgentProvider {
  readonly id = "ollama";
  readonly label = "Fake";
  readonly requests: ProviderRunRequest[] = [];

  constructor(
    private readonly answer: (request: ProviderRunRequest) => unknown,
    readonly capabilities: ProviderCapabilities = { repositoryAccess: true, subagents: true, nativeSkills: true },
  ) {}

  detect() {
    return Promise.resolve({ available: true, detail: "fake" });
  }

  async run(request: ProviderRunRequest): Promise<ProviderRunResult> {
    this.requests.push(request);
    request.onEvent({ type: "status", message: "fake is thinking" });
    return { output: await this.answer(request), usage: { inputTokens: 10, outputTokens: 20 } };
  }
}

export const VALID_TEST_CASE_SET = {
  summary: "Covers the daily transfer limit.",
  testCases: [
    {
      title: "Transfer above the daily limit is rejected",
      objective: "Daily limit of 5,000.00 is enforced",
      technique: "boundary_values",
      priority: "critical",
      preconditions: ["Account with balance 10,000.00 and no transfers today"],
      steps: [{ action: "Transfer 5,000.01", expected: "Transfer is rejected and the remaining limit 5,000.00 is shown" }],
      testData: [{ name: "amount", value: "5000.01", reason: "just above the limit" }],
      automation: { level: "api", rationale: "Pure rule, stable at the API level" },
      tags: ["limits"],
    },
  ],
  openQuestions: [],
  coverageNotes: [],
};
