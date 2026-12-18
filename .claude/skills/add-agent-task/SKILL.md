---
name: add-agent-task
description: Add or change an AI task in the QA Hub agent service (apps/agents) or a skill or subagent in plugins/qa-hub. Use when asked to create a new AI capability, change a task's prompt or output, or tune a QA skill.
---

# Add an agent task

A task is code: it has typed contracts, declared permissions and limits,
unit tests and an eval. Changing a prompt without an eval is guessing.

1. Output contract first. Define the zod schema in `apps/agents/src/domain/`.
   Field descriptions are part of the prompt (they reach the model through the
   JSON Schema), so describe what a good value looks like.
2. Know-how goes in the plugin, not in the task. Reusable QA judgement (how to
   design cases, what makes a test flaky) belongs in a skill under
   `plugins/qa-hub/skills/<name>/SKILL.md`, with a `name` matching the folder
   and a description that says "Use when ...". Long reference material goes
   in `references/`. Reading-heavy delegated work belongs in a subagent under
   `plugins/qa-hub/agents/` with read-only tools.
3. Task definition in `apps/agents/src/tasks/<id>.ts` with `defineTask`:
   input schema, output schema, `workspace`, `skills`, `subagents`, `limits`
   (turns, budget, timeout) and a short system prompt that states the role and
   includes `UNTRUSTED_INPUT_RULE`. Wrap every user- or repository-supplied
   string with `asData(tag, text)`. Register it in `tasks/index.ts` and add
   its id to `TaskId`.
4. Safety. Repository tasks get only Read, Grep and Glob, confined to the
   workspace by the PreToolUse guard. Do not add tools that write, execute or
   reach the network without a design review in `docs/agents.md`.
5. Tests. `pnpm --filter @qa-hub/agents test` must pass; `plugin.test.ts`
   checks the task's skills and subagents exist. Add runner tests with
   `FakeProvider` for anything task-specific.
6. Eval. Add a fixture under `apps/agents/evals/fixtures/`, a deterministic
   grader under `evals/graders/` with unit tests, and a case in
   `evals/run.ts`. Plant at least one known problem and, for repository tasks,
   one prompt injection. Run `pnpm --filter @qa-hub/agents evals --case <id>`
   and record a passing real output in `evals/fixtures/recorded/`.
