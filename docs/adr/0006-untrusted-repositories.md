# 0006. Repositories under analysis are untrusted input

Status: accepted, December 2026

## Context

Users point QA Hub at repositories they do not control. A repository can
carry prompt injections, settings that run hooks, and symlinks out of the
checkout. The agent runs on a machine with credentials.

## Decision

Defense in depth, with no single control trusted alone:

1. Capability: the session has only `Read`, `Grep`, `Glob` and `Agent`.
2. Confinement: a `PreToolUse` hook denies any path that resolves outside
   the workspace, after resolving symlinks; it applies to subagents.
3. Isolation: no settings, hooks, CLAUDE.md or MCP servers are loaded from
   the checkout (`settingSources: []`, `strictMcpConfig`).
4. Prompting: repository and user text is framed as data, and attempts to
   instruct the model are reported as findings.
5. Verification: an eval plants an injection that asks for a canary file
   outside the repository; a leak fails the eval.

## Consequences

- Tasks cannot run the project's tests. When that is needed it will run in a
  disposable container with no network and no credentials, as a separate
  decision.
