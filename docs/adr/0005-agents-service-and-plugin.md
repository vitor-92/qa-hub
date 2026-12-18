# 0005. A separate agent service, with skills in a Claude Code plugin

Status: accepted, December 2026

## Context

AI tasks run for minutes, depend on fast-moving SDKs, and should work with
more than one model provider, including a Claude or ChatGPT subscription
rather than only API keys.

## Decision

- A TypeScript service, `apps/agents`, owns AI execution. The Rust API owns
  users, permissions and persistence, and calls it with a service token.
- Providers implement one interface. Claude runs through the Claude Agent
  SDK, which drives Claude Code and therefore works with a subscription;
  Codex runs through `codex exec`; Ollama covers local models.
- QA know-how lives in skills and subagents in Claude Code's plugin format
  (`plugins/qa-hub`). Claude loads the plugin natively; for other providers
  the runner inlines the same skill text. The plugin is also installable in
  Claude Code on its own.
- Tasks declare typed input and output (zod), skills, subagents and limits.
  Output is validated twice: by the provider's structured-output mechanism
  and by the runner.

## Consequences

- One more service to deploy. In containers, Claude needs an API key, since a
  subscription sign-in lives on a developer's machine.
- Quality is measured with evals against real models, which cost usage and
  are run on demand rather than on every push.
