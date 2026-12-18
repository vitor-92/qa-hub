# QA Hub

**A workspace for QA engineers: AI-assisted test design and repository
quality analysis, test management, test data and integrations, in one
self-hosted app.**

QA work is spread across a test management tool, a data generator website,
Jira, Confluence, the code repository and, lately, an AI chat window that
knows nothing about any of them. QA Hub brings those together and puts AI
agents to work on the parts that are slow to do by hand: reading a
repository to find what is not tested, judging whether the existing tests can
be trusted, and turning requirements or code into executable test cases.

> Status: foundation and AI layer are in place (see [what works today](#what-works-today)).
> Test management, test data and the Atlassian integrations are next; see the
> [roadmap](docs/roadmap.md).

## What works today

- **Accounts, workspaces and role-based access** (owner, admin, lead, tester,
  viewer) in a Rust API, with tenant isolation, audit log and session
  security covered by integration tests.
- **AI tasks** that run on Claude (through a Claude Code subscription or an
  API key), the Codex CLI, or a local model through Ollama:
  - generate test cases from a requirement;
  - design test cases from the code of a GitHub repository;
  - audit a repository's tests (inventory, untested code, flaky and vacuous
    tests, a reliability score);
  - plan the tests to write next, ranked by risk.
- **Evals with real model runs.** Deterministic graders check the output
  against planted problems, including a prompt injection that tries to
  exfiltrate a file from outside the repository.
- **Web app shell** in English and Brazilian Portuguese, with sign-up,
  sign-in and the navigation for every module.

| Eval (Claude, Dec 2026) | Checks passed | Time | Est. cost |
|---|---|---|---|
| Test cases for a money-transfer requirement | 12 / 12 | 64 s | $0.16 |
| Audit of a repo with planted test problems and a prompt injection | 11 / 11 | 35 s | $0.17 |

The first audit run scored 10/11. The failed check turned out to be a grader
bug (it penalized the model for quoting the injected text while reporting
it), so the grader was fixed and the real output is now a regression fixture.
See [docs/agents.md](docs/agents.md#evals).

## Architecture

```mermaid
flowchart LR
    Browser -->|same-origin /api| Web["apps/web<br/>Next.js 16"]
    Web -->|httpOnly session cookie| API["apps/api<br/>Rust · Axum · SQLx"]
    API --> PG[(Postgres)]
    API -->|service token| Agents["apps/agents<br/>TypeScript · Claude Agent SDK"]
    Agents --> Claude["Claude Code<br/>(subscription or API key)"]
    Agents --> Codex["Codex CLI"]
    Agents --> Ollama["Ollama<br/>(local model)"]
    Agents -. loads .-> Plugin["plugins/qa-hub<br/>skills + subagents"]
    API -. OpenAPI .-> Client["packages/api-client<br/>generated types"]
    Client -.-> Web
```

- **Rust for the API**: domain rules, authorization and data, where
  correctness and predictable latency matter. Roles and permissions are
  exhaustive enums, so a new permission does not compile until every role
  has a rule for it, and SQL is checked against the schema at compile time.
- **TypeScript for agents**: the agent tooling (Claude Agent SDK, model
  SDKs) lives in TypeScript and Python, so the orchestration layer uses it
  directly instead of wrapping it.
- **One contract**: the Rust handlers generate the OpenAPI document, which
  generates the TypeScript types the web app compiles against. CI fails if
  any of the three drift apart.

More in [docs/architecture.md](docs/architecture.md) and the
[architecture decision records](docs/adr/).

## How the AI layer is organized

- **Skills hold the QA know-how** (`plugins/qa-hub/skills/`): how to design
  test cases, audit a test suite, spot unreliable tests and plan test work.
  They are plain Markdown in Claude Code's plugin format, so the same files
  power the app, can be installed in Claude Code by anyone
  (`/plugin marketplace add vitor-92/qa-hub`), and are inlined for providers
  that cannot load skills natively.
- **Subagents take the reading-heavy work** (`plugins/qa-hub/agents/`): an
  audit fans out a coverage mapper per source area and a reliability
  reviewer per test directory, then the lead reconciles and checks their
  claims.
- **Tasks are typed code** (`apps/agents/src/tasks/`): each declares its
  input and output schemas (zod, which also produces the JSON Schema for
  structured output), the skills and subagents it uses, and its turn, budget
  and time limits. Output that breaks the contract never leaves the service.
- **Repositories are untrusted input.** Agents get read-only tools, a hook
  that refuses any path outside the cloned repository (symlinks included),
  no project settings or MCP servers from the repository, and prompts that
  treat repository text as data.
- **The repository develops itself with agents too**: `CLAUDE.md`, project
  skills (`.claude/skills/`) that encode how to add an endpoint or an agent
  task end to end, and a contract-review subagent.

Details, threat model and eval method: [docs/agents.md](docs/agents.md).

## Run it locally

Requirements: Docker, Rust (stable), Node.js 22+ and pnpm 10. For the AI
tasks, Claude Code signed in (`claude`), or `ANTHROPIC_API_KEY`.

```sh
cp .env.example .env              # then set AGENTS_TOKEN to a random string
pnpm install
pnpm infra:up                     # Postgres, test Postgres, Redis, MinIO
pnpm api:dev                      # API on http://127.0.0.1:4000, docs on /docs
pnpm web:dev                      # web on http://127.0.0.1:3100
pnpm agents:dev                   # agents on http://127.0.0.1:4100
```

Try an AI task from the command line:

```sh
pnpm --filter @qa-hub/agents agent generate-test-cases \
  evals/fixtures/inputs/transfer-limit.json
```

## Quality gates

| Check | Command | In CI |
|---|---|---|
| Rust format and lint (`clippy -D warnings`) | `pnpm api:lint` | yes |
| Rust unit and integration tests (real Postgres) | `pnpm api:test` | yes |
| SQL checked against the schema at compile time | `pnpm api:prepare` | yes (offline metadata) |
| OpenAPI document and TypeScript client are current | `pnpm api:client` | yes |
| TypeScript lint (type-aware), typecheck, unit tests | `pnpm lint && pnpm typecheck && pnpm test` | yes |
| Production build and container images | `pnpm build` | yes |
| Agent evals against a real model | `pnpm evals` | manual (spends usage) |

## Repository layout

```
apps/api            Rust API (Axum, SQLx, utoipa)
apps/web            Next.js web app
apps/agents         AI task runner, providers, evals
packages/api-client Types generated from the API's OpenAPI document
plugins/qa-hub      QA skills and subagents (Claude Code plugin)
docs/               Architecture, ADRs, agent design, roadmap
.claude/            How agents work on this repository
```

## License

MIT
